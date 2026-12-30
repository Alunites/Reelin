//! Pilotage › Trésorerie (T6) : ce qui doit entrer et sortir du compte, sur six mois. Le solde du
//! compte et les charges fixes se saisissent sur place, par un administrateur seulement ; sans
//! eux, la page montre les mouvements.

use super::pilotage::{carte, cellule, eur, rangee, signe};
use crate::app::ReelinApp;
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, Hsla, SharedString, Subscription, Window, div, px,
};
use reelin_core::couts::CoutInterne;
use reelin_core::facturation::QuoteStatus;
use reelin_core::jours::ymd;
use reelin_core::pilotage::nom_mois;
use reelin_core::tresorerie::*;
use reelin_socle::app::Session;
use reelin_socle::billing::{self as b, VersCleis, VersReelin};
use reelin_socle::screens::billing::{View, jour_fr};
use reelin_socle::screens::commun::today;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, W_MEDIUM, W_STRONG};

/// La case ouverte : le solde du compte, ou les charges d'un mois.
pub struct Saisie {
    charges: bool,
    champ: Entity<InputState>,
    _abonnement: Subscription,
}

impl Saisie {
    pub fn champ(&self) -> Entity<InputState> {
        self.champ.clone()
    }
}

#[derive(Default)]
pub struct TresorerieUi {
    /// Le mois dont le détail est montré.
    mois: usize,
    pub saisie: Option<Saisie>,
}

/// Tout ce que la facturation attend : factures à encaisser, devis signés à facturer, achats à
/// payer, commandes passées.
pub fn attendus(s: &Session) -> Vec<Attendu> {
    let jour = today();
    let mut v = vec![];
    let avoirs = b::avoirs(s);
    for i in b::invoices(s) {
        let reste = i.eur(avoirs.reste(i));
        if avoirs.compte(i) && reste > 0 {
            v.push(Attendu {
                nature: Nature::Facture(i.id),
                titre: i.number.clone(),
                qui: i.client.shown_name().to_owned(),
                jour: i.due,
                cents: reste,
            });
        }
    }
    let delai = b::settings(s).delai();
    let signes: Vec<_> = b::quotes(s)
        .into_iter()
        .filter(|q| q.status == QuoteStatus::Signed)
        .collect();
    for p in b::projects(s) {
        let f = b::figures_of(s, p.page);
        if f.quote_status != Some(QuoteStatus::Signed) || f.to_invoice <= 0 {
            continue;
        }
        // Le reste à facturer est hors taxes ; le compte reçoit le TTC du devis.
        let (ht, ttc) = signes
            .iter()
            .filter(|q| q.project == Some(p.page.r()))
            .map(|q| q.totaux_eur())
            .fold((0, 0), |(a, b), x| (a + x.excl, b + x.incl));
        let cents = if ht > 0 {
            (i128::from(f.to_invoice) * i128::from(ttc) / i128::from(ht)) as i64
        } else {
            f.to_invoice
        };
        v.push(Attendu {
            nature: Nature::AFacturer(p.page.r()),
            titre: p.name,
            qui: b::contact_name(s, p.client),
            jour: b::conditions(s, p.client)
                .delai
                .unwrap_or(delai)
                .echeance(p.due.unwrap_or(jour).max(jour)),
            cents,
        });
    }
    for p in b::purchases(s).into_iter().filter(|p| p.due()) {
        v.push(Attendu {
            nature: Nature::Achat(p.id),
            titre: p.number.clone(),
            qui: p.supplier_name.clone(),
            jour: p.echeance.unwrap_or(p.date + DELAI),
            cents: -(p.excl + p.vat),
        });
    }
    for c in b::commandes(s) {
        if c.statut.engagee() && c.achat.is_none() {
            v.push(Attendu {
                nature: Nature::Commande,
                titre: c.numero.clone(),
                qui: c.fournisseur_nom.clone(),
                jour: c.livraison.unwrap_or(c.date).max(jour) + DELAI,
                cents: -(c.ht + c.ht * i64::from(c.tva) / 10_000),
            });
        }
    }
    v
}

fn nom(m: &Mois) -> String {
    let (a, n, _) = ymd(m.debut);
    format!("{} {a}", nom_mois(n))
}

pub fn centre(app: &mut ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let Some(s) = app.session(cx) else {
        return div().flex_1();
    };
    let admin = b::is_admin(s);
    let c = b::cout_interne(s).unwrap_or_default();
    let p = prevoir(
        attendus(s),
        Depart {
            solde: c.solde,
            charges: c.charges,
        },
        today(),
    );
    let mut corps = div()
        .id("tresorerie")
        .flex_1()
        .min_w_0()
        .overflow_y_scroll()
        .p(px(20.))
        .px(px(24.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(kit::heading(t, "Trésorerie prévisionnelle".to_owned()))
                .child(kit::faint(t, "TTC, en euros"))
                .child(div().flex_1())
                .when_some(p.creux().map(nom), |d, m| {
                    d.child(ui::chip(
                        t,
                        ui::Tone::Warn,
                        format!("Compte à découvert en {m}"),
                        false,
                    ))
                }),
        );
    if admin {
        corps = corps.child(depart(app, &c, t, cx));
    }
    corps =
        corps
            .child(tableau(app, &p, t, cx))
            .child(detail(&p, app.pilotage.tresorerie.mois, t, cx));
    div().flex_1().min_w_0().h_full().flex().child(corps)
}

/// Le solde relevé et les charges fixes, saisis d'un clic.
fn depart(app: &ReelinApp, c: &CoutInterne, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let mut case = |charges: bool, titre: &'static str, valeur: String, aide: &'static str| {
        let ouverte = app
            .pilotage
            .tresorerie
            .saisie
            .as_ref()
            .filter(|x| x.charges == charges);
        let boite: AnyElement = match ouverte {
            Some(x) => div()
                .w(px(150.))
                .child(Input::new(&x.champ))
                .into_any_element(),
            None => clic(
                div()
                    .id(if charges { "tr-charges" } else { "tr-solde" })
                    .h(px(28.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded(RADIUS_SM)
                    .border_1()
                    .border_color(t.line)
                    .hover(|d| d.bg(t.surface_hover))
                    .tooltip(ui::tip(aide))
                    .child(valeur),
                cx,
                move |this, window, cx| this.saisir_depart(charges, window, cx),
            )
            .into_any_element(),
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().text_color(t.text_muted).child(titre))
            .child(boite)
    };
    let solde = c.solde.map_or("À saisir".to_owned(), |x| {
        format!("{} au {}", eur(x), jour_fr(c.solde_jour))
    });
    let charges = if c.charges > 0 {
        eur(c.charges)
    } else {
        "À saisir".to_owned()
    };
    div()
        .flex()
        .flex_wrap()
        .gap(px(24.))
        .child(case(
            false,
            "Solde du compte",
            solde,
            "Le solde relevé à la banque, visible des administrateurs seulement",
        ))
        .child(case(
            true,
            "Charges fixes par mois",
            charges,
            "Un total : salaires, loyer, abonnements, TVA à reverser. Visible des administrateurs seulement",
        ))
}

fn tableau(app: &ReelinApp, p: &Prevision, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let l = Some(110.);
    let choisi = app.pilotage.tresorerie.mois;
    let mut tete = rangee(t, true).child(cellule(None, ""));
    for (i, m) in p.mois.iter().enumerate() {
        tete = tete.child(clic(
            cellule(l, nom(m))
                .id(SharedString::from(format!("tr-mois-{i}")))
                .when(i == choisi, |d| d.text_color(t.accent_text))
                .hover(|d| d.text_color(t.text))
                .tooltip(ui::tip("Voir le détail du mois")),
            cx,
            move |this, _, _| this.pilotage.tresorerie.mois = i,
        ));
    }
    let ligne = |nom: &'static str, fort: bool, f: &dyn Fn(&Mois) -> Option<i64>| {
        let mut r = rangee(t, false).child(cellule(
            None,
            div().when(fort, |d| d.font_weight(W_STRONG)).child(nom),
        ));
        for m in &p.mois {
            let v = f(m).filter(|x| fort || *x != 0);
            let couleur: Hsla = match v {
                Some(x) if x < 0 && fort => t.warning_text,
                None => t.text_faint,
                _ => t.text,
            };
            r = r.child(cellule(
                l,
                div()
                    .text_color(couleur)
                    .when(fort, |d| d.font_weight(W_STRONG))
                    .child(v.map_or("—".to_owned(), eur)),
            ));
        }
        r
    };
    let mut d = carte(t)
        .gap(px(0.))
        .child(tete)
        .child(ligne("Factures à encaisser", false, &|m| Some(m.factures)))
        .child(ligne("Devis signés à facturer", false, &|m| {
            Some(m.a_facturer)
        }))
        .child(ligne("Factures fournisseurs et frais", false, &|m| {
            Some(m.achats)
        }))
        .child(ligne("Commandes passées", false, &|m| Some(m.commandes)));
    if p.mois.iter().any(|m| m.charges != 0) {
        d = d.child(ligne("Charges fixes", false, &|m| Some(m.charges)));
    }
    d = d.child(ligne("Variation du mois", true, &|m| Some(m.net())));
    if p.mois.iter().any(|m| m.solde.is_some()) {
        d = d.child(ligne("Compte en fin de mois", true, &|m| m.solde));
    }
    d.when(p.plus_tard != 0, |d| {
        d.child(div().pt(px(10.)).child(kit::faint(
            t,
            format!("Au-delà de ces mois : {}", signe(p.plus_tard)),
        )))
    })
}

fn detail(p: &Prevision, i: usize, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let Some(m) = p.mois.get(i) else {
        return div();
    };
    let jour = today();
    let mut d = carte(t).gap(px(0.)).child(
        div()
            .pb(px(8.))
            .text_size(TEXT_LG)
            .font_weight(W_MEDIUM)
            .child(format!("Attendu en {}", nom(m))),
    );
    if m.attendus.is_empty() {
        return d.child(kit::faint(t, "Rien d'attendu ce mois-là"));
    }
    for (n, x) in m.attendus.iter().enumerate() {
        let nature = x.nature;
        let quand = match nature {
            Nature::Facture(_) | Nature::Achat(_) if x.jour < jour => {
                format!("échue le {}", jour_fr(x.jour))
            }
            Nature::Facture(_) | Nature::Achat(_) => format!("le {}", jour_fr(x.jour)),
            Nature::AFacturer(_) => "à facturer".to_owned(),
            Nature::Commande => "facture à recevoir".to_owned(),
        };
        let retard = quand.starts_with("échue");
        let ligne = rangee(t, false)
            .id(SharedString::from(format!("tr-l-{n}")))
            .hover(|d| d.bg(t.surface_hover))
            .child(cellule(
                None,
                div().font_weight(W_MEDIUM).child(x.qui.clone()),
            ))
            .child(cellule(
                None,
                div().text_color(t.text_muted).child(x.titre.clone()),
            ))
            .child(cellule(
                Some(170.),
                div()
                    .text_color(if retard { t.warning_text } else { t.text_muted })
                    .child(quand),
            ))
            .child(cellule(Some(110.), signe(x.cents)));
        d = d.child(clic(ligne, cx, move |this, _, cx| match nature {
            Nature::Facture(id) => {
                this.voir_liste(View::Invoices, cx);
                if let Some(c) = &this.cleis {
                    c.update(cx, |a, _| {
                        if let Some(s) = a.session() {
                            s.billing.ui.invoice = Some(id);
                        }
                    });
                }
            }
            Nature::AFacturer(p) => this.voir_liste(View::Project(p.c()), cx),
            Nature::Achat(id) => this.voir_achat(id, cx),
            Nature::Commande => this.voir_liste(View::Orders, cx),
        }));
    }
    d
}

impl ReelinApp {
    fn saisir_depart(&mut self, charges: bool, window: &mut Window, cx: &mut Context<Self>) {
        let c = self
            .session(cx)
            .and_then(b::cout_interne)
            .unwrap_or_default();
        let v = if charges {
            Some(c.charges).filter(|x| *x > 0)
        } else {
            c.solde
        };
        let champ = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("€")
                .default_value(v.map(|x| b::exact(x, "EUR")).unwrap_or_default())
        });
        let abonnement = cx.subscribe(&champ, |this, _, ev: &InputEvent, cx| match ev {
            InputEvent::PressEnter { .. } => this.fixer_depart(cx),
            // Quitter la case n'enregistre rien.
            InputEvent::Blur => {
                this.pilotage.tresorerie.saisie = None;
                cx.notify();
            }
            _ => {}
        });
        champ.update(cx, |s, cx| s.focus(window, cx));
        self.pilotage.tresorerie.saisie = Some(Saisie {
            charges,
            champ,
            _abonnement: abonnement,
        });
    }

    fn fixer_depart(&mut self, cx: &mut Context<Self>) {
        let Some(x) = self.pilotage.tresorerie.saisie.take() else {
            return;
        };
        let texte = x.champ.read(cx).value().trim().to_owned();
        let v = if texte.is_empty() {
            None
        } else {
            match b::parse_cents(&texte) {
                Some(v) if !x.charges || v >= 0 => Some(v),
                _ => {
                    self.toast = Some(format!("Montant illisible : {texte}"));
                    return cx.notify();
                }
            }
        };
        let Some(c) = self.cleis.clone() else { return };
        c.update(cx, |a, cx| {
            // L'espace des administrateurs est fait au premier usage.
            a.assurer_espace_admin(cx);
            a.billing_do(cx, |s| {
                reelin_socle::couts::changer(s, |c| {
                    if x.charges {
                        c.charges = v.unwrap_or(0);
                    } else {
                        c.solde = v;
                        c.solde_jour = v.map_or(0, |_| today());
                    }
                })
            });
        });
        cx.notify();
    }
}
