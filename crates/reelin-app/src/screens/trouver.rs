//! Trouver des sociétés et des contacts avec une IA (L-17). Elle propose, avec ses sources ; la
//! personne garde ou écarte. Le prix est annoncé sur chaque bouton qui en a un.

use crate::app::{ReelinApp, maintenant};
use crate::ia::Suite;
use crate::kit::{self, clic};
use crate::screens::connexions::Service;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Entity, SharedString, Window, div, px};
use reelin_core::ia::{ContactTrouve, Criteres, Demande, Proposition, Recherche, Sort};
use reelin_core::rules::{date_courte, jour_de};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM};

/// Sociétés demandées à chaque recherche.
const PAR_RECHERCHE: u32 = 8;

#[derive(Default)]
pub struct Etat {
    recherche: Option<String>,
    choix: usize,
    preciser: Option<Entity<InputState>>,
}

impl Etat {
    pub fn ouvrir(&mut self, id: &str) {
        self.recherche = Some(id.to_owned());
        self.choix = 0;
        self.preciser = None;
    }
}

fn societes(criteres: Criteres, eviter: Vec<String>) -> Demande {
    Demande::Societes {
        criteres,
        nombre: PAR_RECHERCHE,
        eviter,
    }
}

impl ReelinApp {
    pub fn prix_societes(&self) -> Option<String> {
        self.prix(&societes(Criteres::default(), vec![]))
    }

    /// Le bouton qui lance une recherche de sociétés, avec son prix ; absent sans IA ou sans droit.
    pub fn bouton_chercher(
        &self,
        id: String,
        t: &Tokens,
        cx: &mut Context<Self>,
        f: impl Fn(&mut ReelinApp, &mut Context<ReelinApp>) + 'static,
    ) -> Option<AnyElement> {
        let prix = self.prix_societes()?;
        if !self.base.droits.chercher(self.base.qui()) {
            return None;
        }
        Some(
            clic(
                ui::button(SharedString::from(id), t, BtnKind::Default, true)
                    .child(format!("Chercher des sociétés · environ {prix}")),
                cx,
                move |this, _, cx| f(this, cx),
            )
            .into_any_element(),
        )
    }

    pub fn chercher_societes(&mut self, id: &str, precision: &str, cx: &mut Context<Self>) {
        let Some(r) = self.base.recherches.get(id) else {
            return;
        };
        let mut criteres = r.criteres.clone();
        if !precision.trim().is_empty() {
            criteres.mot = format!("{} {}", criteres.mot, precision.trim())
                .trim()
                .to_owned();
        }
        let eviter = r
            .propositions
            .iter()
            .map(|p| p.societe.nom.clone())
            .collect();
        self.demander(
            &societes(criteres, eviter),
            Suite::Societes(id.to_owned()),
            cx,
        );
    }
}

fn contacts(r: &Recherche, p: &Proposition) -> Demande {
    Demande::Contacts {
        criteres: r.criteres.clone(),
        societe: Box::new(p.societe.clone()),
        grande: p.societe.grande,
    }
}

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let ouverte = app
        .trouver
        .recherche
        .as_ref()
        .and_then(|id| app.base.recherches.get(id))
        .cloned();
    match ouverte {
        Some(r) => recherche(app, &r, t, window, cx),
        None => accueil(app, t, cx),
    }
}

/// Ce qui empêche de chercher avec l'IA, et si la personne peut y remédier elle-même.
pub fn empeche(
    app: &ReelinApp,
    cx: &mut Context<ReelinApp>,
) -> Option<(&'static str, Option<&'static str>)> {
    let reliee = app.prix_societes().is_some();
    if reliee && app.base.droits.chercher(app.base.qui()) {
        return None;
    }
    let admin = app.facturation_admin(cx);
    let texte = match (reliee, admin) {
        (false, true) => {
            "Aucune IA n'est reliée. Il faut une clé Claude, posée une fois pour toute l'organisation."
        }
        (false, false) => {
            "Aucune IA n'est reliée pour l'instant : un administrateur s'en occupe, dans Réglages › Connexions."
        }
        _ => {
            "Chercher avec l'IA est payant : un administrateur donne ce droit, dans Réglages › Profils et droits."
        }
    };
    let remede = if reliee {
        "Régler les droits"
    } else {
        "Relier une IA"
    };
    Some((texte, admin.then_some(remede)))
}

/// Le même avis, dans un cadre, avec le bouton qui y remédie.
pub fn avis_ia(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let (texte, remede) = empeche(app, cx)?;
    let reliee = app.prix_societes().is_some();
    Some(
        kit::bloc(t).child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().flex_1().child(kit::faint(t, texte)))
                .when(app.lieu == crate::entreprise::Lieu::Essai && !reliee, |d| {
                    d.child(clic(
                        crate::app::bouton(
                            "tr-simuler",
                            t,
                            BtnKind::Default,
                            "Essayer avec une IA simulée",
                        ),
                        cx,
                        |this, _, cx| this.relier_simulation(cx),
                    ))
                })
                .when_some(remede, |d, r| {
                    d.child(clic(
                        crate::app::bouton("tr-relier", t, BtnKind::Primary, r),
                        cx,
                        move |this, window, cx| {
                            this.dialogue = None;
                            if reliee {
                                this.ouvrir_page_reglages(super::reglages::DROITS, window, cx)
                            } else {
                                this.ouvrir_connexion(Service::Ia, window, cx)
                            }
                        },
                    ))
                }),
        ),
    )
}

/// Les recherches faites, et de quoi en lancer une.
fn accueil(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let q = app.base.qui();
    let reliee = app.prix_societes().is_some();
    let droit = app.base.droits.chercher(q);
    let entete = kit::entete(t, "Trouver")
        .child(div().flex_1())
        .when(reliee && droit, |d| {
            d.child(clic(
                crate::app::bouton("tr-libre", t, BtnKind::Primary, "Nouvelle recherche"),
                cx,
                |this, window, cx| this.ajouter_prospects(super::ajouter::Moyen::Ia, window, cx),
            ))
        });
    let mut c = div().flex().flex_col().gap(px(12.));
    c = c.children(avis_ia(app, t, cx));
    let mut v: Vec<&Recherche> = app
        .base
        .recherches
        .values()
        .filter(|r| !r.close && q.est(&r.par, r.par_id.as_deref()))
        .collect();
    v.sort_by_key(|r| std::cmp::Reverse(r.cree));
    if v.is_empty() && reliee && droit {
        c = c.child(kit::bloc(t).child(kit::faint(
            t,
            "Pas encore de recherche. Vous pouvez aussi partir d'un objectif, dans « Mon tableau ».",
        )));
    }
    for r in v {
        let gardees = r
            .propositions
            .iter()
            .filter(|p| p.sort == Sort::Garde)
            .count();
        let (id, x) = (r.id.clone(), r.id.clone());
        let attend = app.ia.attend(&Suite::Societes(r.id.clone()));
        let el = div()
            .id(SharedString::from(format!("tr-{id}")))
            .flex()
            .items_center()
            .gap(px(10.))
            .p(px(12.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(t.line)
            .hover(|d| d.bg(t.surface_hover))
            .child(div().font_weight(W_MEDIUM).child(r.titre.clone()))
            .children(
                app.base
                    .marques
                    .get(&r.criteres.marque)
                    .map(|m| kit::brand_chip(t, &m.nom, &m.couleur)),
            )
            .child(div().flex_1())
            .child(kit::faint(
                t,
                if attend {
                    "recherche en cours…".into()
                } else {
                    format!(
                        "{} propositions · {gardees} gardées · {}",
                        r.propositions.len(),
                        date_courte(&jour_de(r.cree), app.annee)
                    )
                },
            ))
            .child(
                clic(
                    ui::icon_button(SharedString::from(format!("tr-x-{x}")), t, "archive", true),
                    cx,
                    move |this, _, cx| {
                        cx.stop_propagation();
                        let r = this.base.clore_recherche(&x, maintenant());
                        this.apres(r, cx);
                    },
                )
                .tooltip(ui::tip(
                    "Ranger cette recherche ; les pistes gardées restent",
                )),
            );
        c = c.child(clic(el, cx, move |this, _, _| this.trouver.ouvrir(&id)));
    }
    super::objectifs::page("trouver", entete, c)
}

fn etiquette(app: &ReelinApp, t: &Tokens, p: &Proposition) -> Option<Div> {
    let connue = app.base.societe_connue(&p.societe.nom);
    Some(match (p.sort, connue) {
        (Sort::Garde, _) => ui::chip(t, Tone::Ok, "Gardée", false),
        (Sort::Ecarte, _) => ui::chip(t, Tone::Neutral, "Écartée", false),
        (_, c) if c.suivie_par.is_some() => ui::chip(
            t,
            Tone::Warn,
            format!("Suivie par {}", c.suivie_par.unwrap_or_default()),
            false,
        ),
        (_, c) if c.ancien_client => ui::chip(t, Tone::Auto, "Ancien client", false),
        _ => return None,
    })
}

fn recherche(
    app: &mut ReelinApp,
    r: &Recherche,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let preciser = app
        .trouver
        .preciser
        .get_or_insert_with(|| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Préciser : plutôt un réseau de magasins, en Bretagne…")
            })
        })
        .clone();
    let app = &*app;
    let attend = app.ia.attend(&Suite::Societes(r.id.clone()));
    let gardees = r
        .propositions
        .iter()
        .filter(|p| p.sort == Sort::Garde)
        .count();
    let entete = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(20.))
        .pt(px(16.))
        .pb(px(12.))
        .child(clic(
            crate::app::bouton("tr-retour", t, BtnKind::Ghost, "‹ Retour"),
            cx,
            |this, _, _| this.trouver = Etat::default(),
        ))
        .child(kit::heading(t, r.titre.clone()))
        .children(
            app.base
                .marques
                .get(&r.criteres.marque)
                .map(|m| kit::brand_chip(t, &m.nom, &m.couleur)),
        )
        .child(kit::faint(
            t,
            format!("{} propositions · {gardees} gardées", r.propositions.len()),
        ));

    let mut liste = div()
        .id("tr-societes")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(6.));
    for (i, p) in r.propositions.iter().enumerate() {
        let actif = i == app.trouver.choix;
        let s = &p.societe;
        let el = div()
            .id(SharedString::from(format!("tr-s-{i}")))
            .flex_none()
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(if actif { t.focus } else { t.line })
            .when(actif, |d| d.bg(t.surface_raised))
            .when(p.sort == Sort::Ecarte, |d| d.opacity(0.55))
            .hover(|d| d.border_color(t.line_strong))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(W_MEDIUM)
                            .child(s.nom.clone()),
                    )
                    .children(etiquette(app, t, p)),
            )
            .child(kit::faint(t, joindre(&[&s.activite, &s.lieu, &s.taille])))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .line_clamp(2)
                    .child(s.pourquoi.clone()),
            );
        liste = liste.child(clic(el, cx, move |this, _, _| this.trouver.choix = i));
    }
    if attend {
        liste = liste.child(attente(
            t,
            "L'IA cherche et vérifie ses sources : une à trois minutes. Vous pouvez continuer ailleurs.",
        ));
    } else if r.propositions.is_empty() {
        liste = liste.child(kit::faint(t, "Aucune société pour l'instant."));
    }
    let id = r.id.clone();
    let encore = app.prix_societes().filter(|_| !attend).map(|prix| {
        let champ = preciser.clone();
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.))
            .pt(px(10.))
            .child(Input::new(&preciser))
            .child(div().flex().justify_end().child(clic(
                crate::app::bouton(
                    "tr-encore",
                    t,
                    BtnKind::Default,
                    &format!("Chercher encore · environ {prix}"),
                ),
                cx,
                move |this, _, cx| {
                    let mot = champ.read(cx).value().to_string();
                    this.chercher_societes(&id, &mot, cx);
                },
            )))
    });
    let detail = r
        .propositions
        .get(app.trouver.choix)
        .map(|p| detail(app, r, app.trouver.choix, p, t, cx));
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(entete)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap(px(16.))
                .px(px(20.))
                .pb(px(20.))
                .child(
                    div()
                        .w(px(360.))
                        .flex_none()
                        .h_full()
                        .flex()
                        .flex_col()
                        .child(liste)
                        .children(encore),
                )
                .child(
                    div()
                        .id("tr-detail")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_y_scroll()
                        .children(detail),
                ),
        )
}

fn attente(t: &Tokens, texte: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .p(px(10.))
        .child(ui::icon("hourglass", 14., t.text_muted))
        .child(div().flex_1().child(kit::faint(t, texte)))
}

fn joindre(v: &[&str]) -> String {
    v.iter()
        .filter(|x| !x.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

fn detail(
    app: &ReelinApp,
    r: &Recherche,
    i: usize,
    p: &Proposition,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let s = &p.societe;
    let connue = app.base.societe_connue(&s.nom);
    let ailleurs = connue
        .suivie_par
        .clone()
        .filter(|n| *n != app.base.moi && p.sort != Sort::Garde);
    let partie = |titre: &str, texte: &str| {
        div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(kit::label(t, titre.to_owned()))
            .child(div().child(texte.to_owned()))
    };
    let mut c = kit::bloc(t).gap(px(14.)).child(
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(kit::heading(t, s.nom.clone()))
                    .child(kit::faint(t, joindre(&[&s.activite, &s.lieu, &s.taille]))),
            )
            .children(kit::lien("tr-site", t, &s.site, "", cx))
            .children(etiquette(app, t, p)),
    );
    if !s.pourquoi.is_empty() {
        c = c.child(partie("Pourquoi maintenant", &s.pourquoi).child(
            match kit::lien("tr-source", t, &s.source, &s.source_date, cx) {
                Some(l) => div().flex().child(l),
                None => div().flex().child(ui::chip(
                    t,
                    Tone::Warn,
                    "sans source : à vérifier",
                    false,
                )),
            },
        ));
    }
    for (titre, texte) in [
        ("Angle possible", &s.angle),
        ("Prestataires visibles", &s.prestataires),
        ("Signal contraire", &s.contre),
    ] {
        if !texte.trim().is_empty() {
            c = c.child(partie(titre, texte));
        }
    }
    let mut chez_nous = vec![];
    if let Some(n) = &connue.suivie_par {
        chez_nous.push(format!("Déjà suivie par {n}."));
    }
    if connue.ancien_client {
        chez_nous.push("Ancien client.".into());
    }
    if connue.refus > 0 {
        chez_nous.push(format!("{} personne(s) à ne plus contacter.", connue.refus));
    }
    if chez_nous.is_empty() {
        chez_nous.push("Aucune piste, aucun ancien projet connu.".into());
    }
    c = c.child(partie("Chez nous", &chez_nous.join(" ")));

    let nom = s.nom.clone();
    let demande = contacts(r, p);
    let dossier = Demande::Dossier {
        criteres: r.criteres.clone(),
        nom: nom.clone(),
    };
    let cherche = Suite::Contacts(r.id.clone(), nom);
    let attend = app.ia.attend(&cherche);
    let complete = app.ia.attend(&Suite::Societes(r.id.clone()));
    let mut boutons = div().flex().flex_wrap().items_center().gap(px(8.));
    if p.sort != Sort::Garde {
        let id = r.id.clone();
        let (sort, texte) = if p.sort == Sort::Ecarte {
            (Sort::Attente, "Remettre")
        } else {
            (Sort::Ecarte, "Écarter")
        };
        boutons = boutons.child(clic(
            crate::app::bouton("tr-ecarter", t, BtnKind::Ghost, texte),
            cx,
            move |this, _, cx| {
                let r = this.base.trancher_societe(&id, i, sort, maintenant());
                this.apres(r, cx);
            },
        ));
    }
    if let Some(prix) = app.prix(&dossier).filter(|_| !complete) {
        let suite = Suite::Societes(r.id.clone());
        boutons = boutons.child(
            clic(
                crate::app::bouton(
                    "tr-dossier",
                    t,
                    BtnKind::Default,
                    &format!("Dossier complet · environ {prix}"),
                ),
                cx,
                move |this, _, cx| this.demander(&dossier, suite.clone(), cx),
            )
            .tooltip(ui::tip(
                "Une recherche plus longue sur cette société : actualité, prestataires, ce qui plaide contre",
            )),
        );
    }
    boutons = boutons.child(div().flex_1());
    if !attend
        && ailleurs.is_none()
        && let Some(prix) = app.prix(&demande)
    {
        let id = r.id.clone();
        let texte = if p.cherchee {
            format!("Chercher d'autres contacts · environ {prix}")
        } else {
            format!("Garder et chercher les contacts · environ {prix}")
        };
        let genre = if p.cherchee {
            BtnKind::Default
        } else {
            BtnKind::Primary
        };
        boutons = boutons.child(clic(
            crate::app::bouton("tr-garder", t, genre, &texte),
            cx,
            move |this, _, cx| {
                let r = this
                    .base
                    .trancher_societe(&id, i, Sort::Garde, maintenant());
                this.apres(r, cx);
                this.demander(&demande, cherche.clone(), cx);
            },
        ));
    }
    c = c.child(boutons);

    let mut tout = div().flex().flex_col().gap(px(12.)).child(c);
    if attend {
        tout = tout.child(kit::bloc(t).child(attente(
            t,
            "L'IA cherche les bonnes personnes, et vérifie leur poste.",
        )));
    }
    if !p.contacts.is_empty() {
        tout = tout.child(personnes(r, i, p, t, cx));
    } else if p.cherchee && !attend {
        tout = tout.child(kit::bloc(t).child(kit::faint(
            t,
            "Aucune personne trouvée avec une source sûre. Une piste s'ajoute aussi à la main.",
        )));
    }
    tout
}

fn personnes(
    r: &Recherche,
    i: usize,
    p: &Proposition,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let attente: Vec<usize> = p
        .contacts
        .iter()
        .enumerate()
        .filter(|(_, c)| c.sort == Sort::Attente)
        .map(|(j, _)| j)
        .collect();
    let id = r.id.clone();
    let mut b = kit::bloc(t).child(
        div()
            .flex()
            .items_center()
            .child(div().flex_1().child(kit::label(t, "Contacts proposés")))
            .when(attente.len() > 1, |d| {
                d.child(clic(
                    ui::button("tr-tous", t, BtnKind::Primary, true)
                        .child(format!("Garder les {}", attente.len())),
                    cx,
                    move |this, _, cx| garder(this, &id, i, &attente, cx),
                ))
            }),
    );
    for (j, c) in p.contacts.iter().enumerate() {
        b = b.child(contact(r, i, j, c, t, cx));
    }
    b.child(kit::faint(
        t,
        "Gardées, elles entrent dans « En réserve », à vérifier avant tout message.",
    ))
}

fn garder(this: &mut ReelinApp, id: &str, i: usize, qui: &[usize], cx: &mut Context<ReelinApp>) {
    let jour = this.aujourdhui.clone();
    let mut refus = vec![];
    for j in qui {
        if let Err(e) = this.base.garder_contact(id, i, *j, &jour, maintenant()) {
            refus.push(e.to_string());
        }
    }
    refus.dedup();
    let n = qui.len();
    this.toast = Some(if refus.is_empty() {
        format!("{n} ajoutée{} aux pistes", if n > 1 { "s" } else { "" })
    } else {
        refus.join(" ")
    });
    cx.notify();
}

fn contact(
    r: &Recherche,
    i: usize,
    j: usize,
    c: &ContactTrouve,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let (id, id2) = (r.id.clone(), r.id.clone());
    let ton = if c.priorite == "A" {
        Tone::Ok
    } else {
        Tone::Neutral
    };
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .pt(px(8.))
        .border_t_1()
        .border_color(t.line)
        .when(c.sort == Sort::Ecarte, |d| d.opacity(0.55))
        .child(
            div()
                .id(SharedString::from(format!("tr-prio-{j}")))
                .tooltip(ui::tip(
                    "A vit le besoin, B influence la décision, C plus tard",
                ))
                .child(ui::chip(t, ton, c.priorite.clone(), false)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .font_weight(W_MEDIUM)
                        .child(format!("{} {}", c.prenom, c.nom)),
                )
                .child(kit::faint(t, joindre(&[&c.poste, &c.raison])))
                .child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .children(kit::lien(format!("tr-cs-{j}"), t, &c.source, "source", cx))
                        .children(kit::lien(
                            format!("tr-cl-{j}"),
                            t,
                            &c.linkedin,
                            "profil",
                            cx,
                        )),
                ),
        )
        .map(|d| match c.sort {
            Sort::Garde => d.child(ui::chip(t, Tone::Ok, "Dans vos pistes", false)),
            Sort::Ecarte => d.child(ui::chip(t, Tone::Neutral, "Écartée", false)),
            Sort::Attente => d
                .child(clic(
                    ui::button(
                        SharedString::from(format!("tr-non-{j}")),
                        t,
                        BtnKind::Ghost,
                        true,
                    )
                    .child("Écarter"),
                    cx,
                    move |this, _, cx| {
                        let r = this.base.ecarter_contact(&id, i, j, maintenant());
                        this.apres(r, cx);
                    },
                ))
                .child(clic(
                    ui::button(
                        SharedString::from(format!("tr-oui-{j}")),
                        t,
                        BtnKind::Default,
                        true,
                    )
                    .child("Garder"),
                    cx,
                    move |this, _, cx| garder(this, &id2, i, &[j], cx),
                )),
        })
}

/// L'IA prévue n'a pas répondu ou son plafond est atteint : la suivante, si la personne le veut.
pub fn secours(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let s = app.ia.secours.as_ref()?;
    Some(
        bandeau(t)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(format!("{} Demander à {} à la place ?", s.raison, s.ia.nom)),
            )
            .child(clic(
                crate::app::bouton("ia-non", t, BtnKind::Ghost, "Non"),
                cx,
                |this, _, _| this.ia.secours = None,
            ))
            .child(clic(
                crate::app::bouton(
                    "ia-oui",
                    t,
                    BtnKind::Primary,
                    &format!("Oui · environ {}", s.prix()),
                ),
                cx,
                |this, _, cx| this.secourir(cx),
            )),
    )
}

fn bandeau(t: &Tokens) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .mx(px(20.))
        .mt(px(12.))
        .p(px(10.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.focus)
        .bg(t.accent_soft)
}

/// Ce que l'IA de la personne vient d'ajouter depuis sa propre application (MCP).
pub fn ajouts(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let id = app.ajouts_ia.clone()?;
    let lot = app.base.lots.get(&id).filter(|l| l.annule.is_none())?;
    let n = app
        .base
        .pistes
        .values()
        .filter(|l| l.lot.as_ref() == Some(&id))
        .count();
    let quoi = match (n, lot.completees.len()) {
        (0, c) => format!("{c} fiche(s) complétée(s)"),
        (n, 0) => format!("{n} piste(s) ajoutée(s)"),
        (n, c) => format!("{n} piste(s) ajoutée(s), {c} fiche(s) complétée(s)"),
    };
    let voir = id.clone();
    Some(
        bandeau(t)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(format!("{} : {quoi}, à vérifier.", lot.fichier)),
            )
            .child(clic(
                crate::app::bouton("aj-annuler", t, BtnKind::DangerGhost, "Tout annuler"),
                cx,
                move |this, _, _| {
                    super::importer::annuler(this, &id);
                    this.ajouts_ia = None;
                },
            ))
            .when(n > 0, |d| {
                d.child(clic(
                    crate::app::bouton("aj-voir", t, BtnKind::Default, "Voir ces ajouts"),
                    cx,
                    move |this, _, _| {
                        this.filtre_pistes = crate::app::FiltrePistes::Ajouts(voir.clone());
                        this.piste = None;
                        this.fiche = None;
                    },
                ))
            })
            .child(clic(
                ui::icon_button("aj-x", t, "x", true),
                cx,
                |this, _, _| this.ajouts_ia = None,
            )),
    )
}
