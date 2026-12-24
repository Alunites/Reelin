//! « Aller à… » (S5, Cmd+K) : une personne, une société, un dossier, un devis, une facture ou un
//! écran, trouvé en tapant quelques lettres. Rien de ce qui est verrouillé n'y paraît.

use crate::app::{FiltrePistes, Onglet, ReelinApp};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, SharedString, Subscription, Window, div, px};
use reelin_core::texte::fold;
use reelin_socle::billing as b;
use reelin_socle::reelin::Demande;
use reelin_socle::screens::billing::View;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, W_MEDIUM};

const MONTRES: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub enum Cible {
    Onglet(Onglet),
    Pistes(FiltrePistes),
    Liste(View),
    Contact(cleis_core::ContactId),
    Faire(Demande),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trouve {
    pub genre: &'static str,
    pub titre: String,
    pub sous: String,
    pub cible: Cible,
}

pub struct Palette {
    pub champ: Entity<InputState>,
    pub choix: usize,
    _sub: Subscription,
}

impl ReelinApp {
    pub fn ouvrir_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialogue.is_some() || !Onglet::TOUS.iter().any(|o| self.ouvert(*o, cx)) {
            return;
        }
        if self.palette.take().is_some() {
            return;
        }
        self.garder_message(cx);
        let champ = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Personne, société, dossier, devis, facture…")
        });
        let sub = cx.subscribe_in(
            &champ,
            window,
            |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    if let Some(p) = &mut this.palette {
                        p.choix = 0;
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let Some(p) = &this.palette else { return };
                    let q = p.champ.read(cx).value().to_string();
                    if let Some(x) = this.chercher_partout(&q, cx).into_iter().nth(p.choix) {
                        this.aller_a(x.cible, window, cx);
                    }
                }
                _ => {}
            },
        );
        champ.update(cx, |s, cx| s.focus(window, cx));
        self.palette = Some(Palette {
            champ,
            choix: 0,
            _sub: sub,
        });
    }

    /// Ce que ces lettres désignent, le plus proche d'abord. Vide : les écrans.
    pub fn chercher_partout(&self, q: &str, cx: &gpui_kit::App) -> Vec<Trouve> {
        let q = fold(q);
        let mots: Vec<&str> = q.split_whitespace().collect();
        let mut v: Vec<(u8, Trouve)> = vec![];
        let mut voir = |genre, titre: String, sous: String, cible| {
            let t = fold(&titre);
            let tout = format!("{t} {}", fold(&sous));
            if !mots.iter().all(|m| tout.contains(m)) {
                return;
            }
            let rang = if t.starts_with(&q) {
                0
            } else if mots
                .iter()
                .all(|m| t.split_whitespace().any(|x| x.starts_with(m)))
            {
                1
            } else {
                2
            };
            v.push((
                rang,
                Trouve {
                    genre,
                    titre,
                    sous,
                    cible,
                },
            ));
        };
        let ouvert = |o| self.ouvert(o, cx);
        for o in Onglet::TOUS {
            if ouvert(o) {
                voir("Écran", o.libelle().into(), String::new(), Cible::Onglet(o));
            }
        }
        if ouvert(Onglet::Prospection) {
            for (nom, f) in [
                ("Trouver des prospects", FiltrePistes::Trouver),
                ("Mes pistes", FiltrePistes::Miennes),
                ("Clients dormants", FiltrePistes::Dormants),
            ] {
                voir("Écran", nom.into(), "Prospection".into(), Cible::Pistes(f));
            }
        }
        if ouvert(Onglet::Dossiers) {
            use reelin_core::droits::Droit::{
                Achats, Devis, Facturer, VoirCatalogue, VoirFactures,
            };
            for (nom, l, droits) in [
                ("Devis", View::Quotes, [Devis, VoirFactures]),
                ("Factures", View::Invoices, [Facturer, VoirFactures]),
                ("Achats", View::Purchases, [Achats, VoirFactures]),
                ("Commandes", View::Orders, [Achats, VoirFactures]),
                ("Catalogue", View::Rates, [VoirCatalogue; 2]),
            ] {
                if !droits.iter().any(|d| self.droit(*d, cx)) {
                    continue;
                }
                voir("Écran", nom.into(), "Dossiers".into(), Cible::Liste(l));
            }
        }
        if mots.is_empty() {
            return v.into_iter().map(|(_, x)| x).collect();
        }
        let base = &self.base;
        if ouvert(Onglet::Prospection) || ouvert(Onglet::Contacts) {
            let pistes = ouvert(Onglet::Prospection);
            for p in base.personnes.values() {
                let piste = base
                    .piste_ouverte(&p.id)
                    .filter(|l| pistes && self.piste_permise(l, cx));
                let cible = match (piste, crate::contacts::id_contact(&p.id)) {
                    (Some(l), _) => Cible::Faire(Demande::Piste(l.id.clone())),
                    (None, Some(c)) => Cible::Contact(c),
                    _ => continue,
                };
                let sous = [p.poste.clone(), base.nom_societe(p.societe.as_deref())]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                voir("Personne", p.nom_complet(), sous, cible);
            }
            for s in base.societes.values() {
                if let Some(c) = crate::contacts::id_contact(&s.id) {
                    voir("Société", s.nom.clone(), s.ville.clone(), Cible::Contact(c));
                }
            }
        }
        if ouvert(Onglet::Dossiers)
            && let Some(s) = self.session(cx)
        {
            for p in b::projects(s) {
                voir(
                    "Dossier",
                    format!("{} {}", p.no, p.name).trim().to_owned(),
                    b::contact_name(s, p.client),
                    Cible::Faire(Demande::Dossier(p.page)),
                );
            }
            for x in b::quotes(s) {
                voir(
                    "Devis",
                    format!("{} {}", x.number, x.title),
                    x.client.shown_name().to_owned(),
                    Cible::Faire(Demande::Devis(x.id)),
                );
            }
            for x in b::invoices(s) {
                voir(
                    "Facture",
                    format!("{} {}", x.number, x.title),
                    x.client.shown_name().to_owned(),
                    Cible::Faire(Demande::Facture(x.id)),
                );
            }
        }
        v.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.titre.cmp(&b.1.titre)));
        v.into_iter().take(MONTRES).map(|(_, x)| x).collect()
    }

    pub fn aller_a(&mut self, cible: Cible, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.reglages = None;
        match cible {
            Cible::Onglet(o) => {
                self.onglet = o;
                self.vue_facturation(cx);
            }
            Cible::Pistes(f) => {
                self.montrer(f, cx);
                self.onglet = Onglet::Prospection;
            }
            Cible::Liste(v) => self.voir_liste(v, cx),
            Cible::Contact(id) => self.voir_contact(id, window, cx),
            Cible::Faire(d) => self.faire(d, window, cx),
        }
        cx.notify();
    }

    /// La fiche d'un contact, dans l'onglet Contacts, sur son historique.
    pub fn voir_contact(
        &mut self,
        id: cleis_core::ContactId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.garder_message(cx);
        self.onglet = Onglet::Contacts;
        if let Some(c) = self.cleis.clone() {
            c.update(cx, |a, cx| {
                a.show_contact(id, window, cx);
                if let Some(s) = a.session() {
                    s.contacts_ui.tab = 2;
                }
            });
        }
    }

    fn descendre(&mut self, pas: isize, cx: &mut Context<Self>) {
        let Some(p) = &self.palette else { return };
        let q = p.champ.read(cx).value().to_string();
        let n = self.chercher_partout(&q, cx).len();
        if let Some(p) = &mut self.palette
            && n > 0
        {
            p.choix = (p.choix as isize + pas).rem_euclid(n as isize) as usize;
        }
        cx.notify();
    }
}

pub fn render(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<AnyElement> {
    let p = app.palette.as_ref()?;
    let q = p.champ.read(cx).value().to_string();
    let trouves = app.chercher_partout(&q, cx);
    let mut liste = div().flex().flex_col();
    if trouves.is_empty() {
        liste = liste.child(div().p(px(12.)).child(kit::faint(t, "Rien de ce nom.")));
    }
    for (i, x) in trouves.into_iter().enumerate() {
        let cible = x.cible.clone();
        let ligne = div()
            .id(SharedString::from(format!("pal-{i}")))
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(34.))
            .px(px(12.))
            .rounded(RADIUS_MD)
            .when(i == p.choix, |d| d.bg(t.selection))
            .hover(|d| d.bg(t.surface_hover))
            .child(
                div()
                    .flex_none()
                    .w(px(64.))
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(x.genre),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(W_MEDIUM)
                    .child(x.titre),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(x.sous),
            );
        liste = liste.child(clic(ligne, cx, move |this, window, cx| {
            this.aller_a(cible.clone(), window, cx)
        }));
    }
    let voile = ui::scrim(t).id("pal-voile");
    Some(
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(90.))
            .child(voile.on_click(cx.listener(|this, _, _, cx| {
                this.palette = None;
                cx.notify();
            })))
            .child(
                ui::dialog_box(t)
                    .id("palette")
                    .capture_key_down(cx.listener(|this, e: &gpui_kit::KeyDownEvent, _, cx| {
                        match e.keystroke.key.as_str() {
                            "down" => {
                                cx.stop_propagation();
                                this.descendre(1, cx)
                            }
                            "up" => {
                                cx.stop_propagation();
                                this.descendre(-1, cx)
                            }
                            _ => {}
                        }
                    }))
                    .relative()
                    .w(px(560.))
                    .p(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Input::new(&p.champ))
                    .child(liste),
            )
            .into_any_element(),
    )
}
