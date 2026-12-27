//! Les objectifs de prospection (L-16) : « Mon tableau », ce que l'équipe voit, et la boîte qui
//! fixe ou ajuste un objectif. Ni classement, ni horaires, ni retard signalé.

use crate::app::{Dialogue, FiltrePistes, ReelinApp, date_fr, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Window, div, px};
use reelin_core::droits::Droit;
use reelin_core::ia::{Criteres, Recherche};
use reelin_core::prospection::{Objectif, Personnel, avancement, total_equipe};
use reelin_core::rules::{self, Action, actions_du_jour, date_courte};
use reelin_core::{Cible, Statut};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM, W_STRONG};
use std::collections::{BTreeMap, BTreeSet};

/// Ce que la boîte ouverte fait.
#[derive(Clone, Debug, PartialEq)]
enum Mode {
    Nouveau,
    /// L'objectif à ajuster.
    Ajuster(String),
    /// Des critères sans objectif, pour une recherche.
    Recherche,
}

pub struct ObjectifUi {
    mode: Mode,
    /// L'objectif dont partent les critères d'une recherche.
    depuis: Option<String>,
    pour: Vec<Personnel>,
    marque: Option<String>,
    cible: Option<Cible>,
    nombre: Entity<InputState>,
    echeance: Entity<InputState>,
    secteur: Entity<InputState>,
    zone: Entity<InputState>,
    mot: Entity<InputState>,
    erreur: Option<String>,
}

impl ReelinApp {
    pub fn dialogue_objectif(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ouvrir_objectif(Mode::Nouveau, window, cx);
    }

    /// Les critères d'une recherche libre (« Ajouter des prospects »).
    pub fn criteres_recherche(
        &self,
        marque: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ObjectifUi {
        let o = Objectif {
            marque,
            ..Default::default()
        };
        self.cases_objectif(Mode::Recherche, o, window, cx)
    }

    fn ouvrir_objectif(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let o = match &mode {
            Mode::Ajuster(id) => match self.base.objectifs.get(id) {
                Some(o) => o.clone(),
                None => return,
            },
            _ => Objectif {
                nombre: 30,
                echeance: rules::dans(&self.aujourdhui, 7),
                ..Default::default()
            },
        };
        let ui = self.cases_objectif(mode, o, window, cx);
        self.dialogue = Some(Dialogue::Objectif(Box::new(ui)));
    }

    fn cases_objectif(
        &self,
        mode: Mode,
        o: Objectif,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ObjectifUi {
        let mut champ = |v: String, ph: &'static str| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
        };
        ObjectifUi {
            pour: vec![self.moi()],
            marque: o
                .marque
                .or_else(|| self.base.marques.keys().next().cloned()),
            cible: o.cible,
            nombre: champ(o.nombre.to_string(), "30"),
            echeance: champ(date_fr(&o.echeance), "JJ/MM/AAAA"),
            secteur: champ(o.secteur, "Tous"),
            zone: champ(o.zone, "Partout"),
            mot: champ(
                String::new(),
                if mode == Mode::Recherche {
                    "Des marques qui ouvrent un lieu, un secteur qui bouge…"
                } else {
                    "Un mot, si besoin"
                },
            ),
            erreur: None,
            depuis: None,
            mode,
        }
    }

    pub fn moi(&self) -> Personnel {
        Personnel {
            nom: self.base.moi.clone(),
            id: self.base.moi_id.clone(),
        }
    }

    /// Valide la boîte. `chercher` : ouvre aussitôt une recherche pour cet objectif.
    fn valider_objectif(&mut self, chercher: bool, cx: &mut Context<Self>) {
        match self.lire_objectif(cx) {
            Ok(None) => self.dialogue = None,
            Ok(Some((criteres, objectif, titre))) => {
                self.dialogue = None;
                if chercher {
                    self.nouvelle_recherche(criteres, objectif, titre, cx);
                }
            }
            Err(e) => {
                avec(self, |ui| ui.erreur = Some(e));
            }
        }
    }

    #[allow(clippy::type_complexity)]
    fn lire_objectif(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<Option<(Criteres, Option<String>, String)>, String> {
        let ui = match &self.dialogue {
            Some(Dialogue::Objectif(ui)) => ui,
            Some(Dialogue::Ajouter(ui)) => &ui.recherche,
            _ => return Ok(None),
        };
        let lu = |e: &Entity<InputState>| e.read(cx).value().trim().to_owned();
        let quand = maintenant();
        let mut o = Objectif {
            marque: ui.marque.clone(),
            cible: ui.cible,
            secteur: lu(&ui.secteur),
            zone: lu(&ui.zone),
            mot: lu(&ui.mot),
            debut: self.aujourdhui.clone(),
            ..Default::default()
        };
        if ui.mode == Mode::Recherche {
            if o.marque.is_none() {
                return Err("Choisissez la marque.".into());
            }
            let titre = [o.secteur.as_str(), o.zone.as_str()]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            let titre = if titre.is_empty() {
                "Recherche".into()
            } else {
                titre
            };
            return Ok(Some((Criteres::de(&o), ui.depuis.clone(), titre)));
        }
        o.nombre = lu(&ui.nombre)
            .parse()
            .map_err(|_| "Le nombre est un chiffre.".to_owned())?;
        o.echeance = crate::dates::lire(&lu(&ui.echeance), &self.aujourdhui)
            .ok_or("La date s'écrit JJ/MM/AAAA.".to_owned())?;
        if let Mode::Ajuster(id) = ui.mode.clone() {
            let a_moi_de_dire = self
                .base
                .objectifs
                .get(&id)
                .is_some_and(|x| x.par(self.base.qui()));
            self.base
                .changer_objectif(&id, o.nombre, &o.echeance, &o.mot, quand)
                .map_err(|e| e.to_string())?;
            if !a_moi_de_dire {
                self.toast = Some("Proposition envoyée".into());
            }
            return Ok(None);
        }
        if ui.pour.is_empty() {
            return Err("Choisissez au moins une personne.".into());
        }
        if o.marque.is_none() {
            return Err("Choisissez la marque.".into());
        }
        let donner = self.droit(Droit::DonnerObjectifs, cx);
        let mut a_moi = None;
        for p in ui.pour.clone() {
            let o = Objectif {
                pour: p.nom.clone(),
                pour_id: p.id.clone(),
                ..o.clone()
            };
            let id = self
                .base
                .fixer_objectif(o, donner, quand)
                .map_err(|e| e.to_string())?;
            if self.base.qui().est(&p.nom, p.id.as_deref()) {
                a_moi = Some(id);
            }
        }
        Ok(a_moi.map(|id| (Criteres::de(&o), Some(id), o.titre())))
    }

    /// Ouvre une recherche et la lance ; son prix a été annoncé sur le bouton.
    pub fn nouvelle_recherche(
        &mut self,
        criteres: Criteres,
        objectif: Option<String>,
        titre: String,
        cx: &mut Context<Self>,
    ) {
        let r = Recherche {
            titre,
            objectif,
            criteres,
            ..Default::default()
        };
        let id = self.base.ouvrir_recherche(r, maintenant());
        self.onglet = crate::app::Onglet::Prospection;
        self.filtre_pistes = FiltrePistes::Trouver;
        self.trouver.ouvrir(&id);
        self.chercher_societes(&id, "", cx);
    }
}

// ------------------------------------------------------------------ la boîte

fn avec(this: &mut ReelinApp, f: impl FnOnce(&mut ObjectifUi)) {
    match &mut this.dialogue {
        Some(Dialogue::Objectif(ui)) => f(ui),
        Some(Dialogue::Ajouter(ui)) => f(&mut ui.recherche),
        _ => {}
    }
}

pub fn corps(
    app: &ReelinApp,
    ui: &ObjectifUi,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> (&'static str, Div, f32) {
    let ajuster = matches!(ui.mode, Mode::Ajuster(_));
    let mut c = div().flex().flex_col().gap(px(12.));
    let combien = kit::champ(
        t,
        "Combien, pour quand",
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().w(px(70.)).child(Input::new(&ui.nombre)))
            .child(kit::faint(t, "prises de contact, d'ici le"))
            .child(crate::dates::case(app, "objectif", &ui.echeance, t, cx)),
    );
    if let Mode::Ajuster(id) = &ui.mode {
        let o = app.base.objectifs.get(id);
        let a_moi = o.is_some_and(|o| o.par(app.base.qui()));
        c = c
            .child(combien)
            .child(kit::champ(t, "Un mot", Input::new(&ui.mot)))
            .when_some(o.filter(|_| !a_moi), |d, o| {
                d.child(kit::faint(
                    t,
                    format!(
                        "Donné par {} : votre proposition lui est montrée, l'objectif change quand elle est acceptée.",
                        o.par
                    ),
                ))
            });
    } else {
        {
            if app.droit(Droit::DonnerObjectifs, cx) {
                let mut pour = div().flex().flex_wrap().gap(px(4.));
                for (i, m) in app.equipe(cx).into_iter().enumerate() {
                    let p = Personnel {
                        nom: m.nom,
                        id: m.id,
                    };
                    let on = ui.pour.iter().any(|x| x.qui().est(&p.nom, p.id.as_deref()));
                    let moi = app.base.qui().est(&p.nom, p.id.as_deref());
                    let nom = if moi { "Moi".into() } else { p.nom.clone() };
                    pour = pour.child(clic(
                        kit::pastille(format!("ob-p-{i}"), t, on, nom),
                        cx,
                        move |this, _, _| {
                            avec(this, |ui| {
                                reelin_core::prospection::Droits::basculer(&mut ui.pour, &p)
                            })
                        },
                    ));
                }
                c = c.child(kit::champ(t, "Pour", pour));
            }
            c = c.child(combien);
        }
        c = c.children(criteres(app, ui, t, cx));
    }
    c = c.when_some(ui.erreur.clone(), |d, e| {
        d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
    });
    let prix = app.prix_societes();
    let peut = app.droit(Droit::Ia, cx) && prix.is_some();
    let prix = prix.unwrap_or_default();
    let mut pied = div().flex().gap(px(8.)).pt(px(4.));
    pied = pied.child(div().flex_1()).child(clic(
        crate::app::bouton("dlg-annuler", t, BtnKind::Ghost, "Annuler"),
        cx,
        |this, _, _| this.dialogue = None,
    ));
    let texte = match (&ui.mode, app.ajuste_par_moi(&ui.mode)) {
        (Mode::Ajuster(_), true) => "Enregistrer",
        (Mode::Ajuster(_), false) => "Proposer",
        _ => "Créer",
    };
    let genre = if ajuster || !peut {
        BtnKind::Primary
    } else {
        BtnKind::Default
    };
    pied = pied.child(clic(
        crate::app::bouton("ob-creer", t, genre, texte),
        cx,
        |this, _, cx| this.valider_objectif(false, cx),
    ));
    let pour_moi = ui
        .pour
        .iter()
        .any(|p| app.base.qui().est(&p.nom, p.id.as_deref()));
    if !ajuster && peut && pour_moi {
        let texte = format!("Créer et chercher · environ {prix}");
        pied = pied.child(clic(
            crate::app::bouton("ob-chercher", t, BtnKind::Primary, &texte),
            cx,
            |this, _, cx| this.valider_objectif(true, cx),
        ));
    }
    let titre = if ajuster {
        "Ajuster l'objectif"
    } else {
        "Nouvel objectif"
    };
    (titre, c.child(pied), 560.)
}

/// Ce qu'on cherche : marque, cible, secteur, zone, précision.
fn criteres(app: &ReelinApp, ui: &ObjectifUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> [Div; 5] {
    let mut marques = div().flex().flex_wrap().gap(px(4.));
    for m in app.base.marques.values() {
        let id = m.id.clone();
        marques = marques.child(clic(
            kit::pastille(
                format!("ob-m-{id}"),
                t,
                ui.marque.as_ref() == Some(&id),
                m.nom.clone(),
            ),
            cx,
            move |this, _, _| avec(this, |ui| ui.marque = Some(id.clone())),
        ));
    }
    let mut cibles = div().flex().flex_wrap().gap(px(4.));
    for (i, x) in std::iter::once(None)
        .chain(Cible::TOUTES.map(Some))
        .enumerate()
    {
        cibles = cibles.child(clic(
            kit::pastille(
                format!("ob-c-{i}"),
                t,
                ui.cible == x,
                x.map_or("Toutes", Cible::libelle),
            ),
            cx,
            move |this, _, _| avec(this, |ui| ui.cible = x),
        ));
    }
    let mot = if ui.mode == Mode::Recherche {
        "Vous cherchez"
    } else {
        "Précision"
    };
    [
        kit::champ(t, "Marque", marques),
        kit::champ(t, "Cible", cibles),
        kit::champ(t, "Secteur", Input::new(&ui.secteur)),
        kit::champ(t, "Zone", Input::new(&ui.zone)),
        kit::champ(t, mot, Input::new(&ui.mot)),
    ]
}

/// La recherche par IA, page d'« Ajouter des prospects » : d'un objectif, ou libre.
pub fn recherche(app: &ReelinApp, ui: &ObjectifUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let q = app.base.qui();
    let avis = super::trouver::avis_ia(app, t, cx);
    let pret = avis.is_none();
    let mut depuis = div().flex().flex_wrap().gap(px(4.)).child(clic(
        kit::pastille("ob-libre".into(), t, ui.depuis.is_none(), "Recherche libre"),
        cx,
        |this, _, _| avec(this, |ui| ui.depuis = None),
    ));
    let mut aucun = true;
    for o in app.base.objectifs_visibles(&app.aujourdhui) {
        if !o.pour(q) {
            continue;
        }
        aucun = false;
        let o = o.clone();
        let on = ui.depuis.as_ref() == Some(&o.id);
        depuis = depuis.child(clic(
            kit::pastille(
                format!("ob-de-{}", o.id),
                t,
                on,
                format!("{} · {} contacts", o.titre(), o.nombre),
            ),
            cx,
            move |this, window, cx| {
                avec(this, |ui| {
                    ui.depuis = Some(o.id.clone());
                    ui.marque = o.marque.clone();
                    ui.cible = o.cible;
                    for (case, v) in [
                        (&ui.secteur, &o.secteur),
                        (&ui.zone, &o.zone),
                        (&ui.mot, &o.mot),
                    ] {
                        case.update(cx, |s, cx| s.set_value(v.clone(), window, cx));
                    }
                })
            },
        ));
    }
    let etapes = div().flex().gap(px(16.)).children(
        ["Sociétés", "Contacts", "Pistes"]
            .into_iter()
            .enumerate()
            .map(|(i, x)| kit::faint(t, format!("{} · {x}", i + 1))),
    );
    let prix = app.prix_societes().unwrap_or_default();
    let action = if pret {
        format!("Chercher des sociétés · environ {prix}")
    } else {
        "Chercher des sociétés".into()
    };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .children(avis)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .when(!pret, |d| d.opacity(0.5))
                .when(!aucun, |d| d.child(kit::champ(t, "Partir de", depuis)))
                .children(criteres(app, ui, t, cx))
                .child(
                    div().id("ob-etapes").child(etapes).tooltip(ui::tip(
                        "L'IA propose des sociétés avec leurs sources ; vous gardez ou écartez, puis elle cherche les bons contacts",
                    )),
                ),
        )
        .when_some(ui.erreur.clone(), |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .when(pret, |d| {
                    d.child(kit::faint(
                        t,
                        format!(
                            "Reste cette semaine : {}",
                            reelin_core::ia::dollars(app.base.reste_semaine(&app.aujourdhui))
                        ),
                    ))
                })
                .child(div().flex_1())
                .child(clic(
                    crate::app::bouton("dlg-annuler", t, BtnKind::Ghost, "Annuler"),
                    cx,
                    |this, _, _| this.dialogue = None,
                ))
                .child(
                    clic(
                        crate::app::bouton("ob-chercher", t, BtnKind::Primary, &action),
                        cx,
                        move |this, _, cx| {
                            if pret {
                                this.valider_objectif(true, cx)
                            }
                        },
                    )
                    .when(!pret, |b| b.opacity(0.5)),
                ),
        )
}

impl ReelinApp {
    fn ajuste_par_moi(&self, m: &Mode) -> bool {
        match m {
            Mode::Ajuster(id) => self
                .base
                .objectifs
                .get(id)
                .is_some_and(|o| o.par(self.base.qui())),
            _ => true,
        }
    }
}

// ------------------------------------------------------------------ mon tableau

pub fn tableau(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let q = app.base.qui();
    let objectifs: Vec<Objectif> = app
        .base
        .objectifs_visibles(&app.aujourdhui)
        .into_iter()
        .cloned()
        .collect();
    let mut cartes = div().flex().flex_col().gap(px(10.));
    if objectifs.is_empty() {
        cartes = cartes.child(
            kit::bloc(t).child(kit::faint(
                t,
                "Pas d'objectif en cours. Un objectif, c'est un nombre de prises de contact et une date ; seules la personne qui le suit et celle qui l'a donné le voient.",
            )),
        );
    }
    for o in &objectifs {
        cartes = cartes.child(carte(app, t, o, o.pour(q), cx));
    }

    let jour = &app.aujourdhui;
    let actions = actions_du_jour(&app.base, jour, Some(q));
    let pistes: Vec<(String, i64)> = actions
        .into_iter()
        .filter_map(|a| match a {
            Action::Piste { piste, retard } => Some((piste, retard)),
            _ => None,
        })
        .collect();
    let faites = app
        .base
        .echanges
        .values()
        .filter(|e| {
            e.envoi.is_some() && e.date == *jour && q.est(&e.auteur, e.auteur_id.as_deref())
        })
        .count();
    let mut liste = div()
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .overflow_hidden()
        .flex()
        .flex_col();
    // Au-delà, « Ma journée » les montre toutes.
    const MONTREES: usize = 12;
    for (p, retard) in pistes.iter().take(MONTREES) {
        liste = liste.child(super::journee::ligne_piste(app, t, p, *retard, cx));
    }
    if pistes.is_empty() {
        liste = liste.child(div().p(px(16.)).child(kit::faint(
            t,
            if faites > 0 {
                "Tout est fait pour aujourd'hui."
            } else {
                "Personne à contacter aujourd'hui."
            },
        )));
    }
    if pistes.len() > MONTREES {
        liste = liste.child(div().px(px(14.)).py(px(8.)).child(kit::faint(
            t,
            format!("et {} autres", pistes.len() - MONTREES),
        )));
    }
    let entete = kit::entete(t, "Mon tableau")
        .child(div().flex_1())
        .child(clic(
            crate::app::bouton("mt-objectif", t, BtnKind::Default, "Nouvel objectif"),
            cx,
            |this, window, cx| this.dialogue_objectif(window, cx),
        ))
        .child(super::prospection::bouton_ajouter("mt-ajouter", t, cx));
    page(
        "mon-tableau",
        entete,
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(cartes)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().font_weight(W_MEDIUM).child("Aujourd'hui"))
                    .child(kit::faint(
                        t,
                        format!("{} à faire · {faites} envoyées", pistes.len()),
                    )),
            )
            .child(liste),
    )
}

/// Un écran de la prospection : son titre, et le reste qui défile.
pub fn page(id: &'static str, entete: Div, corps: Div) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(entete)
        .child(
            div()
                .id(id)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(20.))
                .pb(px(20.))
                .child(corps),
        )
}

fn chiffre(t: &Tokens, n: u32, quoi: &str) -> Div {
    div()
        .flex()
        .items_baseline()
        .gap(px(5.))
        .child(
            div()
                .text_size(TEXT_XL)
                .font_weight(W_STRONG)
                .child(n.to_string()),
        )
        .child(kit::faint(t, quoi.to_owned()))
}

pub fn barre(t: &Tokens, fait: u32, but: u32) -> Div {
    div().h(px(4.)).rounded(px(2.)).bg(t.surface_active).child(
        div()
            .h(px(4.))
            .rounded(px(2.))
            .bg(t.success_text)
            .w(gpui_kit::relative(
                (fait as f32 / but.max(1) as f32).min(1.),
            )),
    )
}

fn carte(
    app: &ReelinApp,
    t: &Tokens,
    o: &Objectif,
    mien: bool,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let a = avancement(&app.base, o);
    let q = app.base.qui();
    let pluriel = |n: u32, un: &'static str, des: &'static str| if n > 1 { des } else { un };
    let qui = if mien && !o.a_soi() {
        format!("donné par {}", o.par)
    } else if !mien {
        format!("pour {}", o.pour)
    } else {
        String::new()
    };
    let mut c = kit::bloc(t)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(div().font_weight(W_MEDIUM).child(o.titre()))
                .children(
                    o.marque
                        .as_ref()
                        .and_then(|m| app.base.marques.get(m))
                        .map(|m| kit::brand_chip(t, &m.nom, &m.couleur)),
                )
                .child(kit::faint(t, qui))
                .child(div().flex_1())
                .when(mien, |d| d.child(bouton_trouver(app, o, t, cx)))
                .when(mien || o.par(q), |d| d.child(menu(app, o, t, cx))),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .gap(px(20.))
                .child(chiffre(
                    t,
                    a.contacts,
                    &format!(
                        "sur {} · jusqu'au {}",
                        o.nombre,
                        date_courte(&o.echeance, app.annee)
                    ),
                ))
                .child(chiffre(
                    t,
                    a.acceptees,
                    pluriel(a.acceptees, "acceptée", "acceptées"),
                ))
                .child(chiffre(
                    t,
                    a.reponses,
                    pluriel(a.reponses, "réponse", "réponses"),
                )),
        )
        .child(barre(t, a.contacts, o.nombre));
    if mien && a.contacts == 0 {
        c = c.child(kit::faint(
            t,
            "Pour commencer : trouvez des contacts, ou ajoutez les vôtres. Chaque message envoyé compte.",
        ));
    }
    if !o.mot.is_empty() {
        c = c.child(kit::faint(t, format!("« {} »", o.mot)));
    }
    if let Some(p) = &o.proposition {
        let mut l = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(ui::chip(t, Tone::Auto, "proposition", false))
            .child(kit::faint(
                t,
                format!(
                    "{} propose {} d'ici le {}{}",
                    p.par,
                    p.nombre,
                    date_courte(&p.echeance, app.annee),
                    if p.mot.is_empty() {
                        String::new()
                    } else {
                        format!(" : « {} »", p.mot)
                    }
                ),
            ));
        if o.par(q) {
            for (oui, texte, genre) in [
                (true, "Accepter", BtnKind::Primary),
                (false, "Garder tel quel", BtnKind::Ghost),
            ] {
                let id = o.id.clone();
                l = l.child(clic(
                    ui::button(
                        SharedString::from(format!("ob-rep-{oui}-{id}")),
                        t,
                        genre,
                        true,
                    )
                    .child(texte),
                    cx,
                    move |this, _, cx| {
                        let r = this.base.repondre_objectif(&id, oui, maintenant());
                        this.apres(r, cx);
                    },
                ));
            }
        }
        c = c.child(l);
    }
    c
}

/// Toujours là : avec une IA, il annonce son prix ; sans, il mène à ce qui manque.
fn bouton_trouver(
    app: &ReelinApp,
    o: &Objectif,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> gpui_kit::AnyElement {
    let id = format!("ob-trouver-{}", o.id);
    let o = o.clone();
    let lancer = move |this: &mut ReelinApp, cx: &mut Context<ReelinApp>| {
        this.nouvelle_recherche(Criteres::de(&o), Some(o.id.clone()), o.titre(), cx)
    };
    app.bouton_chercher(id.clone(), t, cx, lancer)
        .unwrap_or_else(|| {
            clic(
                ui::button(SharedString::from(id), t, BtnKind::Default, true)
                    .child("Trouver des contacts"),
                cx,
                |this, window, cx| {
                    this.ajouter_prospects(super::ajouter::Moyen::Ia, window, cx);
                },
            )
            .into_any_element()
        })
}

/// Le menu « … » d'un objectif.
fn menu(app: &ReelinApp, o: &Objectif, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let id = o.id.clone();
    let ouvert = app.menu_objectif.as_ref() == Some(&o.id);
    let mut d = div().relative().child(clic(
        ui::icon_button(SharedString::from(format!("ob-menu-{id}")), t, "more", true),
        cx,
        move |this, _, _| {
            let vient_de_fermer = this
                .menu_ferme
                .take()
                .is_some_and(|i| i.elapsed().as_millis() < 300);
            this.menu_objectif = (!vient_de_fermer).then(|| id.clone());
        },
    ));
    if ouvert {
        let boite = ui::menu_box(t)
            .relative()
            .children(
                [
                    ("ajuster", "pen", "Ajuster", false),
                    ("clore", "check", "Terminer", false),
                    ("supprimer", "trash", "Supprimer", true),
                ]
                .map(|(quoi, icone, texte, danger)| {
                    let id = o.id.clone();
                    clic(
                        ui::menu_item(
                            SharedString::from(format!("ob-{quoi}-{id}")),
                            t,
                            Some(icone),
                            texte,
                            danger,
                        ),
                        cx,
                        move |this, window, cx| {
                            this.menu_objectif = None;
                            let quand = maintenant();
                            let r = match quoi {
                                "ajuster" => {
                                    let mode = Mode::Ajuster(id.clone());
                                    return this.ouvrir_objectif(mode, window, cx);
                                }
                                "clore" => this.base.clore_objectif(&id, quand),
                                _ => this.base.supprimer_objectif(&id),
                            };
                            if r.is_ok() {
                                this.toast = Some(
                                    if quoi == "clore" {
                                        "Objectif terminé : il quitte le tableau, les pistes restent"
                                    } else {
                                        "Objectif supprimé"
                                    }
                                    .into(),
                                );
                            }
                            this.apres(r, cx);
                        },
                    )
                }),
            )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.menu_objectif = None;
                this.menu_ferme = Some(std::time::Instant::now());
                cx.notify();
            }));
        d = d.child(ui::popup_below(boite, CONTROL_SM));
    }
    d
}

/// Mon objectif en bas de « Ma journée ».
pub fn rappel(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let q = app.base.qui();
    let o = app
        .base
        .objectifs_visibles(&app.aujourdhui)
        .into_iter()
        .find(|o| o.pour(q))?;
    let a = avancement(&app.base, o);
    let el = div()
        .id("objectif")
        .p(px(10.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .rounded(RADIUS_MD)
        .hover(|d| d.bg(t.surface_hover))
        .child(
            div()
                .flex()
                .justify_between()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(div().flex_1().min_w_0().truncate().child(o.titre()))
                .child(
                    div()
                        .text_color(t.text)
                        .child(format!("{} / {}", a.contacts, o.nombre)),
                ),
        )
        .child(barre(t, a.contacts, o.nombre));
    Some(
        div().border_t_1().border_color(t.line).pt(px(6.)).child(
            clic(el, cx, |this, _, _| {
                this.onglet = crate::app::Onglet::Prospection;
                this.filtre_pistes = FiltrePistes::MonTableau;
            })
            .tooltip(ui::tip(format!(
                "Jusqu'au {}",
                date_courte(&o.echeance, app.annee)
            ))),
        ),
    )
}

// ------------------------------------------------------------------ l'équipe

/// Une société suivie pour une marque.
struct Suivi {
    secteur: String,
    statut: Statut,
    par: BTreeSet<String>,
}

/// Qui suit quelle société, et le total de la semaine sans détail par personne.
pub fn equipe(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let entete = kit::entete(t, "Équipe")
        .child(div().flex_1())
        .child(div().w(px(220.)).child(Input::new(&app.recherche)));
    let mut c = div().flex().flex_col().gap(px(16.));
    if app.base.droits.total_equipe {
        let a = total_equipe(&app.base, &rules::lundi(&app.aujourdhui));
        c = c.child(
            kit::bloc(t).child(kit::label(t, "Cette semaine")).child(
                div()
                    .flex()
                    .gap(px(24.))
                    .child(chiffre(t, a.contacts, "prises de contact"))
                    .child(chiffre(t, a.acceptees, "acceptées"))
                    .child(chiffre(t, a.reponses, "réponses")),
            ),
        );
    }
    // Une ligne par société et marque : qui la suit, et l'étape la plus avancée.
    let cherche = reelin_core::texte::fold(&app.recherche.read(cx).value());
    let mut lignes: BTreeMap<(String, String), Suivi> = BTreeMap::new();
    for l in app.base.pistes.values().filter(|l| l.statut.ouverte()) {
        let Some(s) = app
            .base
            .personnes
            .get(&l.personne)
            .and_then(|p| app.base.societes.get(p.societe.as_deref()?))
        else {
            continue;
        };
        let texte = reelin_core::texte::fold(&format!("{} {} {}", s.nom, s.secteur, l.responsable));
        if !cherche.split_whitespace().all(|m| texte.contains(m)) {
            continue;
        }
        let e = lignes
            .entry((s.nom.clone(), l.marque.clone()))
            .or_insert_with(|| Suivi {
                secteur: s.secteur.clone(),
                statut: l.statut,
                par: Default::default(),
            });
        e.statut = e.statut.max(l.statut);
        e.par.insert(l.responsable.clone());
    }
    let n = lignes.len();
    const MONTREES: usize = 200;
    let colonnes = [
        (220., "Société"),
        (180., "Secteur"),
        (140., "Marque"),
        (200., "Suivie par"),
        (120., "Où ça en est"),
    ];
    let mut tableau = div()
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(32.))
                .px(px(14.))
                .bg(t.surface_active)
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .children(colonnes.map(|(w, x)| div().w(px(w)).flex_none().child(x))),
        );
    for ((societe, marque), suivi) in lignes.into_iter().take(MONTREES) {
        let case = |w: f32| div().w(px(w)).flex_none().truncate();
        tableau = tableau.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(34.))
                .px(px(14.))
                .border_t_1()
                .border_color(t.line)
                .child(case(220.).font_weight(W_MEDIUM).child(societe))
                .child(case(180.).text_color(t.text_muted).child(suivi.secteur))
                .child(
                    div().w(px(140.)).flex_none().flex().children(
                        app.base
                            .marques
                            .get(&marque)
                            .map(|m| kit::brand_chip(t, &m.nom, &m.couleur)),
                    ),
                )
                .child(case(200.).child(suivi.par.into_iter().collect::<Vec<_>>().join(", ")))
                .child(
                    case(120.)
                        .text_color(t.text_muted)
                        .child(suivi.statut.libelle()),
                ),
        );
    }
    if n == 0 {
        tableau = tableau.child(
            div()
                .p(px(16.))
                .child(kit::faint(t, "Aucune société suivie pour l'instant.")),
        );
    }
    if n > MONTREES {
        tableau = tableau.child(div().px(px(14.)).py(px(8.)).child(kit::faint(
            t,
            format!("et {} autres : précise la recherche", n - MONTREES),
        )));
    }
    let partage = app.base.mes_choix().partage;
    c = c
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().font_weight(W_MEDIUM).child("Qui suit quoi"))
                .child(kit::faint(t, n.to_string())),
        )
        .child(tableau)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(clic(
                    ui::switch("eq-partage", t, partage),
                    cx,
                    |this, _, _| {
                        this.base
                            .regler_mes_choix(|m| m.partage = !m.partage, maintenant())
                    },
                ))
                .child("Partager mon avancement avec l'équipe")
                .child(kit::faint(
                    t,
                    if partage {
                        "Vos objectifs apparaissent dans « Mon tableau » de chacun."
                    } else {
                        "Privé pour l'instant."
                    },
                )),
        );
    page("equipe", entete, c)
}
