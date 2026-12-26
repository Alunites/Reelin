//! Les relations, clients et prospects ensemble (L-46) : la liste dans Prospection, la page d'une
//! société, et « Relations à reprendre » dans Ma journée. Les états, les raisons et l'ordre
//! viennent de `reelin_core::relations`.

use super::dialogues::{erreur_txt, pied};
use crate::app::{Dialogue, FiltrePistes, Onglet, ReelinApp, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Entity, SharedString, Window, div, px};
use reelin_core::droits::Droit;
use reelin_core::relations::{self as rel, Etat, Pieces, Rappel, Ressenti, Vue};
use reelin_core::rules::{self, date_courte, jours};
use reelin_socle::billing as b;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM, W_STRONG};

/// Lignes montrées d'un coup dans la liste.
const LIGNES: usize = 100;

/// Ce que la page montre, et le menu « Plus tard » ouvert.
#[derive(Default)]
pub struct Choix {
    clients: Option<bool>,
    etat: Option<Etat>,
    suite: usize,
    pub menu: Option<String>,
}

/// « Choisir une date… » du menu « Plus tard ».
pub struct PlusTardUi {
    societe: String,
    date: Entity<InputState>,
    erreur: Option<String>,
}

/// Un rappel annuel à ajouter.
pub struct RappelUi {
    societe: String,
    titre: Entity<InputState>,
    mois: u32,
    avant: u32,
    erreur: Option<String>,
}

impl ReelinApp {
    /// Les relations que la personne peut voir, les plus utiles d'abord.
    pub fn relations(&self, cx: &gpui_kit::App) -> Vec<Vue> {
        let pieces = match self.session(cx) {
            Some(s) => Pieces {
                devis: b::quotes(s),
                factures: b::invoices(s),
                visibles: self.ouvert(Onglet::Dossiers, cx) && self.droit(Droit::VoirFactures, cx),
            },
            None => Pieces::default(),
        };
        rel::toutes(&self.base, &self.aujourdhui, &pieces, |l| {
            self.piste_permise(l, cx)
        })
    }

    pub fn ouvrir_relation(&mut self, societe: &str, cx: &mut Context<Self>) {
        self.montrer(FiltrePistes::Relation(societe.to_owned()), cx);
        self.onglet = Onglet::Prospection;
    }

    /// Écrit à une personne : sur sa piste ouverte, ou sur une piste neuve qui n'entrera qu'avec
    /// l'envoi noté.
    fn ecrire_a(&mut self, personne: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.base.piste_pour_ecrire(personne) {
            Ok(l) if !self.piste_permise(&l, cx) => {
                self.toast = Some(format!("{} suit déjà cette personne", l.responsable));
            }
            Ok(l) => self.courriel_pour(l, window, cx),
            Err(e) => self.toast = Some(e.to_string()),
        }
    }

    fn regler_relation(
        &mut self,
        societe: &str,
        f: impl FnOnce(&mut rel::Relation),
        cx: &mut Context<Self>,
    ) {
        let r = self.base.regler_relation(societe, f, maintenant());
        self.apres(r, cx);
    }

    fn reporter_relation(&mut self, societe: &str, jour: String, cx: &mut Context<Self>) {
        self.toast = Some(format!(
            "{} reviendra le {}",
            self.base.nom_societe(Some(societe)),
            date_courte(&jour, self.annee)
        ));
        self.regler_relation(societe, |r| r.pas_avant = Some(jour), cx);
    }

    pub fn dialogue_rappel(&mut self, societe: &str, window: &mut Window, cx: &mut Context<Self>) {
        let titre = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Convention, portes ouvertes, salon…")
        });
        titre.update(cx, |s, cx| s.focus(window, cx));
        self.dialogue = Some(Dialogue::Rappel(Box::new(RappelUi {
            societe: societe.to_owned(),
            titre,
            mois: 0,
            avant: 3,
            erreur: None,
        })));
    }

    fn enregistrer_rappel(&mut self, cx: &mut Context<Self>) {
        let Some(Dialogue::Rappel(ui)) = &mut self.dialogue else {
            return;
        };
        let x = Rappel {
            titre: ui.titre.read(cx).value().trim().to_owned(),
            mois: ui.mois,
            avant: ui.avant,
        };
        match self.base.ajouter_rappel(&ui.societe, x, maintenant()) {
            Ok(()) => self.dialogue = None,
            Err(e) => ui.erreur = Some(e.to_string()),
        }
    }

    fn enregistrer_plus_tard(&mut self, cx: &mut Context<Self>) {
        let Some(Dialogue::PlusTard(ui)) = &mut self.dialogue else {
            return;
        };
        let lu = crate::dates::lire(&ui.date.read(cx).value(), &self.aujourdhui);
        let Some(jour) = lu.filter(|d| *d > self.aujourdhui) else {
            ui.erreur = Some("Une date à venir : JJ/MM ou JJ/MM/AAAA".into());
            return;
        };
        let societe = ui.societe.clone();
        self.dialogue = None;
        self.reporter_relation(&societe, jour, cx);
    }
}

pub fn chip_etat(t: &Tokens, e: Etat) -> Div {
    let ton = match e {
        Etat::Chaud => Tone::Warn,
        Etat::AEntretenir => Tone::Ok,
        Etat::Refroidit => Tone::Auto,
        Etat::Oublie => Tone::Neutral,
    };
    ui::chip(t, ton, e.libelle(), true)
}

fn genre(client: bool) -> &'static str {
    if client { "Client" } else { "Prospect" }
}

/// « 3 projets en 2 ans · 42 600 € ».
fn deja_fait(v: &Vue) -> String {
    let projets = match (v.projets, v.annees) {
        (0, _) => String::new(),
        (1, _) => "1 projet".into(),
        (n, Some(a)) => format!("{n} projets en {a} ans"),
        (n, None) => format!("{n} projets"),
    };
    [
        projets,
        v.facture.map(|f| b::whole(f, "EUR")).unwrap_or_default(),
    ]
    .into_iter()
    .filter(|x| !x.is_empty())
    .collect::<Vec<_>>()
    .join(" · ")
}

fn noms(app: &ReelinApp, v: &Vue) -> String {
    let moi = app.base.qui();
    let mut n: Vec<&str> = v
        .connue_de
        .iter()
        .map(|c| {
            if moi.est(&c.nom, c.id.as_deref()) {
                "Vous"
            } else {
                c.nom.as_str()
            }
        })
        .collect();
    // « Vous » d'abord : c'est ce qu'on cherche.
    n.sort_by_key(|x| *x != "Vous");
    n.join(", ")
}

/// « Écrire », ou de quoi le pouvoir quand personne n'est connu dans la société.
fn ecrire(
    v: &Vue,
    app: &ReelinApp,
    t: &Tokens,
    kind: BtnKind,
    texte: &str,
    cx: &mut Context<ReelinApp>,
) -> Option<AnyElement> {
    if let Some(p) = v.contact.clone() {
        return Some(
            clic(
                crate::app::bouton(&format!("rel-ecrire-{}", v.societe), t, kind, texte),
                cx,
                move |this, window, cx| this.ecrire_a(&p, window, cx),
            )
            .tooltip(ui::tip(format!(
                "À {}",
                app.base
                    .nom_personne(v.contact.as_deref().unwrap_or_default())
            )))
            .into_any_element(),
        );
    }
    let refus = app
        .base
        .personnes
        .values()
        .any(|p| p.societe.as_deref() == Some(v.societe.as_str()));
    if refus {
        return None;
    }
    let nom = v.nom.clone();
    Some(
        clic(
            crate::app::bouton(
                &format!("rel-personne-{}", v.societe),
                t,
                kind,
                "Ajouter une personne",
            ),
            cx,
            move |this, window, cx| this.ajouter_personne_chez(&nom, window, cx),
        )
        .tooltip(ui::tip(
            "Reelin ne connaît encore personne dans cette société",
        ))
        .into_any_element(),
    )
}

/// « Plus tard », et ce qu'il propose.
fn plus_tard(app: &ReelinApp, v: &Vue, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let id = v.societe.clone();
    let ouvert = app.choix_relations.menu.as_ref() == Some(&id);
    let bouton = ui::button(
        SharedString::from(format!("rel-tard-{id}")),
        t,
        BtnKind::Ghost,
        false,
    )
    .child("Plus tard")
    .child(ui::icon("chevron", 12., t.text_muted));
    let mut d = div().relative().child(clic(bouton, cx, move |this, _, _| {
        let vient_de_fermer = this
            .menu_ferme
            .take()
            .is_some_and(|i| i.elapsed().as_millis() < 300);
        this.choix_relations.menu = (!vient_de_fermer).then(|| id.clone());
    }));
    if ouvert {
        let choix = [
            ("mois", "Dans un mois"),
            ("trois", "Dans trois mois"),
            ("date", "Choisir une date…"),
            ("fait", "J'ai déjà repris contact"),
            ("taire", "Ne plus proposer"),
        ]
        .map(|(quoi, texte)| {
            let (id, contact) = (v.societe.clone(), v.contact.clone());
            let el = ui::menu_item(
                SharedString::from(format!("rel-{quoi}-{id}")),
                t,
                None,
                texte,
                false,
            );
            clic(el, cx, move |this, window, cx| {
                this.choix_relations.menu = None;
                let dans = |n| rules::dans(&this.aujourdhui, n);
                match quoi {
                    "mois" => this.reporter_relation(&id, dans(30), cx),
                    "trois" => this.reporter_relation(&id, dans(91), cx),
                    "date" => {
                        let date =
                            cx.new(|cx| InputState::new(window, cx).placeholder("JJ/MM/AAAA"));
                        this.dialogue = Some(Dialogue::PlusTard(Box::new(PlusTardUi {
                            societe: id.clone(),
                            date,
                            erreur: None,
                        })));
                    }
                    "fait" => {
                        let jour = this.aujourdhui.clone();
                        let r =
                            this.base
                                .contact_repris(&id, contact.as_deref(), &jour, maintenant());
                        if r.is_ok() {
                            this.toast = Some("Contact noté aujourd'hui".into());
                        }
                        this.apres(r, cx);
                    }
                    _ => {
                        this.toast =
                            Some("Ne sera plus proposée ; sa page permet d'y revenir".into());
                        this.regler_relation(&id, |r| r.taire = true, cx);
                    }
                }
            })
        });
        let boite = ui::menu_box(t)
            .relative()
            .children(choix)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.choix_relations.menu = None;
                this.menu_ferme = Some(std::time::Instant::now());
                cx.notify();
            }));
        d = d.child(ui::popup_below(boite, CONTROL_MD));
    }
    d
}

/// Une relation à reprendre, dans Ma journée.
pub fn ligne_journee(
    app: &ReelinApp,
    v: &Vue,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> impl IntoElement + use<> {
    let id = v.societe.clone();
    let qui = [
        genre(v.client).to_owned(),
        v.contact
            .as_deref()
            .map(|p| app.base.nom_personne(p))
            .unwrap_or_default(),
    ]
    .into_iter()
    .filter(|x| !x.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let texte = div()
        .id(SharedString::from(format!("rel-{id}")))
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .w(px(220.))
                .flex_none()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().font_weight(W_MEDIUM).truncate().child(v.nom.clone()))
                .child(kit::faint(t, qui).truncate()),
        )
        .child(
            div()
                .w(px(112.))
                .flex_none()
                .flex()
                .children(v.etat.map(|e| chip_etat(t, e))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().child(v.raison.clone()))
                .child(kit::faint(t, deja_fait(v)).truncate()),
        );
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(60.))
        .px(px(14.))
        .border_b_1()
        .border_color(t.line)
        .hover(|d| d.bg(t.surface_hover))
        .child(clic(texte, cx, move |this, _, cx| {
            this.ouvrir_relation(&id, cx)
        }))
        .children(ecrire(v, app, t, BtnKind::Default, "Écrire", cx))
        .child(plus_tard(app, v, t, cx))
}

// ------------------------------------------------------------------ la liste

pub fn liste(app: &ReelinApp, v: &[Vue], t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let c = &app.choix_relations;
    let q = reelin_core::texte::fold(app.recherche.read(cx).value().trim());
    let q = q.trim();
    let nom_ok = |r: &&Vue| q.is_empty() || reelin_core::texte::fold(&r.nom).contains(q);
    let vus: Vec<&Vue> = v.iter().filter(nom_ok).collect();
    let genre_ok = |r: &Vue| c.clients.is_none_or(|x| r.client == x);
    let etat_ok = |r: &Vue| c.etat.is_none_or(|e| r.etat == Some(e));

    let mut genres = div().flex().gap(px(4.));
    for (id, nom, x) in [
        ("rl-tout", "Tout", None),
        ("rl-clients", "Clients", Some(true)),
        ("rl-prospects", "Prospects", Some(false)),
    ] {
        let n = vus
            .iter()
            .filter(|r| etat_ok(r) && x.is_none_or(|x| r.client == x))
            .count();
        genres = genres.child(clic(
            kit::pastille(id.into(), t, c.clients == x, format!("{nom}  {n}")),
            cx,
            move |this, _, _| {
                this.choix_relations.clients = x;
                this.choix_relations.suite = 0;
            },
        ));
    }
    let mut etats = div().flex().flex_wrap().gap(px(4.)).px(px(20.)).pb(px(12.));
    for (i, e) in Etat::TOUS.into_iter().enumerate() {
        let n = vus
            .iter()
            .filter(|r| genre_ok(r) && r.etat == Some(e))
            .count();
        let on = c.etat == Some(e);
        etats = etats.child(clic(
            kit::pastille(format!("rl-e-{i}"), t, on, format!("{}  {n}", e.libelle())),
            cx,
            move |this, _, _| {
                this.choix_relations.etat = (!on).then_some(e);
                this.choix_relations.suite = 0;
            },
        ));
    }
    let lignes: Vec<&Vue> = vus
        .into_iter()
        .filter(|r| genre_ok(r) && etat_ok(r))
        .collect();

    let entete = kit::entete(t, "Relations")
        .child(genres)
        .child(div().w(px(170.)).child(Input::new(&app.recherche)))
        .child(div().flex_1())
        .child(
            clic(
                crate::app::bouton("rl-raconter", t, BtnKind::Default, "Racontez vos relations"),
                cx,
                |this, window, cx| this.dialogue_raconter(window, cx),
            )
            .tooltip(ui::tip(
                "Écrivez ce que vous savez en vrac : Claude en fait un tableau, vous le relisez",
            )),
        );
    let titres = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .h(px(32.))
        .px(px(14.))
        .bg(t.surface_active)
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_muted)
        .child(div().w(px(190.)).flex_none().child("Société"))
        .child(div().w(px(64.)).flex_none())
        .child(div().w(px(112.)).flex_none().child("Relation"))
        .child(
            div()
                .id("rl-ordre")
                .flex_1()
                .child("Pourquoi")
                .tooltip(ui::tip("Les plus utiles à reprendre d'abord")),
        )
        .child(div().w(px(104.)).flex_none().child("Dernier échange"))
        .child(div().w(px(170.)).flex_none().child("Déjà fait ensemble"))
        .child(div().w(px(120.)).flex_none().child("Qui la connaît"));
    let mut tableau = div()
        .flex()
        .flex_col()
        .mx(px(20.))
        .mb(px(20.))
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .overflow_hidden()
        .child(titres);
    let max = LIGNES + c.suite;
    for r in lignes.iter().take(max) {
        let id = r.societe.clone();
        let gris = |w: f32, x: String| {
            div()
                .w(px(w))
                .flex_none()
                .truncate()
                .text_color(t.text_muted)
                .child(x)
        };
        let row = div()
            .id(SharedString::from(format!("rl-{id}")))
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(44.))
            .px(px(14.))
            .border_t_1()
            .border_color(t.line)
            .hover(|d| d.bg(t.surface_hover))
            .child(
                div()
                    .w(px(190.))
                    .flex_none()
                    .truncate()
                    .font_weight(W_MEDIUM)
                    .child(r.nom.clone()),
            )
            .child(gris(64., genre(r.client).into()))
            .child(
                div()
                    .w(px(112.))
                    .flex_none()
                    .flex()
                    .children(r.etat.map(|e| chip_etat(t, e))),
            )
            .child(div().flex_1().min_w_0().truncate().child(r.raison.clone()))
            .child(gris(
                104.,
                r.dernier.as_ref().map(|d| d.1.clone()).unwrap_or_default(),
            ))
            .child(gris(170., deja_fait(r)))
            .child(gris(120., noms(app, r)));
        tableau = tableau.child(clic(row, cx, move |this, _, cx| {
            this.montrer(FiltrePistes::Relation(id.clone()), cx)
        }));
    }
    let reste = lignes.len().saturating_sub(max);
    if reste > 0 {
        let suite = div()
            .id("rl-suite")
            .px(px(14.))
            .py(px(10.))
            .border_t_1()
            .border_color(t.line)
            .text_color(t.text_muted)
            .hover(|d| d.bg(t.surface_hover))
            .child(format!("Montrer la suite ({reste})"));
        tableau = tableau.child(clic(suite, cx, |this, _, _| {
            this.choix_relations.suite += LIGNES
        }));
    }
    if lignes.is_empty() {
        tableau = tableau.child(
            div()
                .p(px(32.))
                .flex()
                .justify_center()
                .text_color(t.text_muted)
                .child(if v.is_empty() {
                    "Aucune relation connue. Racontez les vôtres pour commencer."
                } else {
                    "Aucune relation ici."
                }),
        );
    }
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(entete)
        .child(etats)
        .child(
            div()
                .id("rl-defile")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(tableau),
        )
}

// ------------------------------------------------------------------ la page d'une société

pub fn page(
    app: &ReelinApp,
    v: Option<&Vue>,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> AnyElement {
    let retour = div().flex().px(px(12.)).pt(px(12.)).child(clic(
        crate::app::bouton("rel-retour", t, BtnKind::Ghost, "‹ Relations"),
        cx,
        |this, _, cx| this.montrer(FiltrePistes::Relations, cx),
    ));
    let Some(v) = v else {
        return div()
            .flex_1()
            .flex()
            .flex_col()
            .child(retour)
            .child(
                div()
                    .p(px(32.))
                    .child(kit::faint(t, "Cette relation n'est plus suivie.")),
            )
            .into_any_element();
    };
    let s = app
        .base
        .societes
        .get(&v.societe)
        .cloned()
        .unwrap_or_default();
    let r = s.relation.clone().unwrap_or_default();
    let sous = [s.secteur.clone(), s.ville.clone()]
        .into_iter()
        .filter(|x| !x.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let prenom = v
        .contact
        .as_ref()
        .and_then(|p| app.base.personnes.get(p))
        .map(|p| p.nom_complet())
        .unwrap_or_default();
    let nom = div()
        .id("rel-nom")
        .text_size(TEXT_XL)
        .line_height(px(28.))
        .font_weight(W_STRONG)
        .child(v.nom.clone());
    let nom = match crate::contacts::id_contact(&v.societe) {
        Some(id) => clic(nom, cx, move |this, window, cx| {
            this.voir_contact(id, window, cx)
        })
        .tooltip(ui::tip("Sa fiche dans Contacts"))
        .into_any_element(),
        None => nom.into_any_element(),
    };
    let entete = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(24.))
        .pb(px(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(nom)
                        .children(v.etat.map(|e| chip_etat(t, e)))
                        .child(ui::chip(t, Tone::Neutral, genre(v.client), false)),
                )
                .when(!sous.is_empty(), |d| d.child(kit::faint(t, sous))),
        )
        .child(plus_tard(app, v, t, cx))
        .children(ecrire(
            v,
            app,
            t,
            BtnKind::Primary,
            &format!("Écrire à {prenom}"),
            cx,
        ));

    let chiffre = |nom: &str, x: String| {
        div()
            .flex()
            .flex_col()
            .child(kit::faint(t, nom.to_owned()))
            .child(div().text_size(TEXT_LG).font_weight(W_MEDIUM).child(x))
    };
    let etat = kit::bloc(t)
        .child(
            div()
                .text_size(TEXT_LG)
                .font_weight(W_MEDIUM)
                .child(v.raison.clone()),
        )
        .child(
            div()
                .flex()
                .gap(px(36.))
                .child(chiffre("Projets", v.projets.to_string()))
                .children(v.facture.map(|f| chiffre("Facturé HT", b::whole(f, "EUR"))))
                .child(chiffre(
                    "Dernier échange",
                    v.dernier.as_ref().map_or("Inconnu".into(), |d| d.1.clone()),
                )),
        );

    let mut fait = kit::bloc(t)
        .gap(px(0.))
        .child(kit::label(t, "Ce qui s'est passé").pb(px(6.)));
    let lignes = app.lignes_suivi(&v.societe, 60, cx);
    if lignes.is_empty() {
        fait = fait.child(kit::faint(t, "Rien de noté dans Reelin"));
    }
    for (i, l) in lignes.into_iter().enumerate() {
        let mut texte = l.texte.lines();
        let row = div()
            .id(SharedString::from(format!("rel-f-{i}")))
            .flex()
            .gap(px(12.))
            .py(px(8.))
            .px(px(6.))
            .mx(px(-6.))
            .rounded(RADIUS_MD)
            .border_t_1()
            .border_color(t.line)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .child(texte.next().unwrap_or("").to_owned()),
                    )
                    .when(!l.detail.is_empty(), |d| {
                        d.child(kit::faint(t, l.detail.clone()).truncate())
                    }),
            )
            .when(!l.montant.is_empty(), |d| {
                d.child(kit::amount(t, l.montant.clone()))
            })
            .child(kit::faint(t, l.date.clone()).flex_none());
        fait = fait.child(match l.lien {
            Some(d) => clic(
                row.hover(|d| d.bg(t.surface_hover)),
                cx,
                move |this, w, cx| this.faire(d.clone(), w, cx),
            )
            .into_any_element(),
            None => row.into_any_element(),
        });
    }

    let moi = app.base.qui();
    let mut connait = kit::bloc(t).child(kit::label(t, "Qui la connaît"));
    if v.connue_de.is_empty() {
        connait = connait.child(kit::faint(t, "Personne pour l'instant"));
    }
    for c in &v.connue_de {
        let nom = if moi.est(&c.nom, c.id.as_deref()) {
            "Vous".to_owned()
        } else {
            c.nom.clone()
        };
        let quand = c.dernier.map(|j| {
            let jour = rules::jour_de(j * 86_400_000);
            format!("Dernier échange : {}", date_courte(&jour, app.annee))
        });
        connait = connait.child(
            div()
                .flex()
                .justify_between()
                .gap(px(8.))
                .child(nom)
                .children(quand.map(|q| kit::faint(t, q))),
        );
    }

    let mut dit = kit::bloc(t).child(
        div()
            .id("rel-ressenti")
            .child(kit::label(t, "Relation"))
            .tooltip(ui::tip(
                "Comment vous la sentez. À part de l'état, qui ne dépend que des dates",
            )),
    );
    let mut choix = div().flex().gap(px(4.));
    for (i, x) in Ressenti::TOUS.into_iter().enumerate() {
        let (on, id) = (r.ressenti == Some(x), v.societe.clone());
        choix = choix.child(clic(
            kit::pastille(format!("rel-r-{i}"), t, on, x.libelle()),
            cx,
            move |this, _, cx| this.regler_relation(&id, |r| r.ressenti = (!on).then_some(x), cx),
        ));
    }
    dit = dit.child(choix);
    if !r.note.is_empty() {
        dit = dit.child(r.note.clone());
    }
    if r.declaree() && !r.par.is_empty() {
        dit = dit.child(kit::faint(
            t,
            format!(
                "Raconté par {}, {}",
                r.par,
                date_courte(&rules::jour_de(r.quand), app.annee)
            ),
        ));
    }

    let mut rappels = kit::bloc(t).child(kit::label(t, "Rappels"));
    for (i, x) in r.rappels.iter().enumerate() {
        let id = v.societe.clone();
        rappels = rappels.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(ui::icon("calendar", 14., t.text_muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(x.titre.clone())
                        .child(kit::faint(t, x.dire())),
                )
                .child(
                    clic(
                        ui::icon_button(
                            SharedString::from(format!("rel-rappel-x-{i}")),
                            t,
                            "x",
                            true,
                        ),
                        cx,
                        move |this, _, cx| {
                            this.regler_relation(
                                &id,
                                |r| {
                                    if i < r.rappels.len() {
                                        r.rappels.remove(i);
                                    }
                                },
                                cx,
                            )
                        },
                    )
                    .tooltip(ui::tip("Retirer ce rappel")),
                ),
        );
    }
    let id = v.societe.clone();
    rappels = rappels.child(div().flex().child(clic(
        crate::app::bouton("rel-rappel", t, BtnKind::Default, "Ajouter un rappel"),
        cx,
        move |this, window, cx| this.dialogue_rappel(&id, window, cx),
    )));

    let mut proposer = kit::bloc(t).child(kit::label(t, "Proposer cette relation"));
    let mut oui_non = div().flex().gap(px(4.));
    for (quoi, texte, taire) in [("oui", "Oui", false), ("non", "Non", true)] {
        let id = v.societe.clone();
        oui_non = oui_non.child(clic(
            kit::pastille(format!("rel-prop-{quoi}"), t, r.taire == taire, texte),
            cx,
            move |this, _, cx| {
                this.regler_relation(
                    &id,
                    |r| {
                        r.taire = taire;
                        r.pas_avant = None;
                    },
                    cx,
                )
            },
        ));
    }
    proposer = proposer.child(oui_non);
    let aujourdhui = jours(&app.aujourdhui);
    if let Some(d) = r.pas_avant.filter(|d| !r.taire && jours(d) > aujourdhui) {
        proposer = proposer.child(kit::faint(
            t,
            format!("Pas avant le {}", date_courte(&d, app.annee)),
        ));
    }

    let col = || div().flex().flex_col().gap(px(16.));
    div()
        .id("rel-page")
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(retour)
        .child(entete)
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(16.))
                .px(px(24.))
                .pb(px(24.))
                .child(col().flex_1().min_w_0().child(etat).child(fait))
                .child(
                    col()
                        .w(px(330.))
                        .flex_none()
                        .child(connait)
                        .child(dit)
                        .child(rappels)
                        .child(proposer),
                ),
        )
        .into_any_element()
}

// ------------------------------------------------------------------ fenêtres

pub fn plus_tard_corps(
    app: &ReelinApp,
    ui: &PlusTardUi,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> (&'static str, Div, f32) {
    let c = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(kit::faint(t, app.base.nom_societe(Some(&ui.societe))))
        .child(kit::champ(
            t,
            "Pas avant le",
            crate::dates::case(app, "rel-tard", &ui.date, t, cx),
        ))
        .children(ui.erreur.clone().map(|e| erreur_txt(t, e)))
        .child(pied(t, cx, "Reporter", |this, _, cx| {
            this.enregistrer_plus_tard(cx)
        }));
    ("Plus tard", c, 420.)
}

pub fn rappel_corps(
    app: &ReelinApp,
    ui: &RappelUi,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> (&'static str, Div, f32) {
    let change = |this: &mut ReelinApp, f: &dyn Fn(&mut RappelUi)| {
        if let Some(Dialogue::Rappel(ui)) = &mut this.dialogue {
            f(ui);
            ui.erreur = None;
        }
    };
    let mut mois = div().flex().flex_wrap().gap(px(4.));
    for m in 1..=12 {
        mois = mois.child(clic(
            kit::pastille(format!("ra-m-{m}"), t, ui.mois == m, rel::nom_du_mois(m)),
            cx,
            move |this, _, _| change(this, &|ui| ui.mois = m),
        ));
    }
    let mut avant = div().flex().gap(px(4.));
    for n in [1, 2, 3, 4, 6] {
        avant = avant.child(clic(
            kit::pastille(format!("ra-a-{n}"), t, ui.avant == n, format!("{n} mois")),
            cx,
            move |this, _, _| change(this, &|ui| ui.avant = n),
        ));
    }
    let c = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(kit::faint(t, app.base.nom_societe(Some(&ui.societe))))
        .child(kit::champ(t, "Chaque année", Input::new(&ui.titre)))
        .child(kit::champ(t, "En", mois))
        .child(kit::champ(t, "Me le dire avant", avant))
        .children(ui.erreur.clone().map(|e| erreur_txt(t, e)))
        .child(pied(t, cx, "Ajouter", |this, _, cx| {
            this.enregistrer_rappel(cx)
        }));
    ("Ajouter un rappel", c, 520.)
}
