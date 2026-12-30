//! Pilotage (D-40, D-41, maquette « Pilotage2 ») : l'exercice en trois couches (facturé, en cours,
//! probable) et sa marge, par quadrimestre ou par mois ; par marque, par responsable, par client ;
//! objectifs fixés sur place ; tout ce qui est montré s'exporte.

use crate::app::{Onglet, ReelinApp};
use crate::kit::{self, clic};
use crate::pilotage::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, Hsla, SharedString, Subscription, Window, div, px,
};
use reelin_core::export::Cellule;
use reelin_socle::billing::{self as b, VersCleis};
use reelin_socle::screens::billing::{Bought, Liste, Pick, View};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, W_MEDIUM, W_STRONG};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vue {
    #[default]
    Ensemble,
    Marques,
    Responsables,
    Clients,
    Activites,
    /// Les totaux des anciens dossiers, à rapprocher de la comptabilité.
    Controle,
    Tresorerie,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Marques,
    Responsables,
    Exercice,
    Comparer,
    Exporter,
    /// Le dossier du catalogue où compter un groupe de l'ancien logiciel.
    Rattacher(usize),
    /// Le détail d'une colonne du graphique.
    Colonne(usize),
}

/// Un objectif en cours de saisie : son quadrimestre, chiffre d'affaires ou marge.
struct Case {
    q: usize,
    marge: bool,
    champ: Entity<InputState>,
    _abonnement: Subscription,
}

#[derive(Default)]
pub struct PilotageUi {
    pub vue: Vue,
    /// 0 l'exercice, 1 à 3 un quadrimestre.
    periode: u8,
    /// L'exercice montré, s'il n'est pas celui d'aujourd'hui, et celui qu'on lui compare.
    pub annees: Annees,
    par_mois: bool,
    filtre: Filtre,
    client: Option<(Entity<InputState>, Subscription)>,
    menu: Option<Menu>,
    case: Option<Case>,
    pub tresorerie: super::tresorerie::TresorerieUi,
}

impl PilotageUi {
    /// La case d'objectif ouverte.
    pub fn champ(&self) -> Option<Entity<InputState>> {
        self.case.as_ref().map(|c| c.champ.clone())
    }
    /// Échap : ferme le menu ou la case ouverts.
    pub fn fermer(&mut self) -> bool {
        self.menu.take().is_some()
            || self.case.take().is_some()
            || self.tresorerie.saisie.take().is_some()
    }
}

pub(super) fn eur(c: i64) -> String {
    b::whole(c, "EUR")
}

pub(super) fn signe(c: i64) -> String {
    format!("{}{}", if c > 0 { "+ " } else { "" }, eur(c))
}

/// « 60 % » ; points de base.
fn taux(bp: i64) -> String {
    format!("{} %", (bp as f64 / 100.).round() as i64)
}

fn nom_du_mois(ex: Exercice, i: usize) -> &'static str {
    nom_mois(((ex.mois - 1 + i as u32) % 12) + 1)
}

fn nom_periode(ex: Exercice, (de, a): (usize, usize)) -> String {
    format!("{} à {}", nom_du_mois(ex, de), nom_du_mois(ex, a - 1))
}

/// Tout ce que l'écran montre et exporte.
fn preparer(app: &ReelinApp, cx: &Context<ReelinApp>) -> Option<(Chiffres, Exercice, Page)> {
    let s = app.session(cx)?;
    let ui = &app.pilotage;
    let jour = reelin_socle::screens::commun::today();
    let c = calculer(s, &app.base, jour, ui.annees, &ui.filtre);
    let ex = c.exercice?;
    let r = &app.base.reglages;
    let limite = b::limite(s);
    let tout = ui.filtre == Filtre::default() && !limite;
    // Les objectifs valent pour toute l'organisation : sans filtre seulement.
    let objectif = |q: usize| tout.then(|| r.objectifs.get(&ex.cle(q)).copied()).flatten();
    let objectif_marge = |q: usize| {
        tout.then(|| r.objectifs_marge.get(&ex.cle(q)).copied())
            .flatten()
            .map(i64::from)
    };
    let per = periode(ui.periode);
    let g = c.total(per);
    let nette = c.marge_nette(per);
    // Un exercice terminé a tous ses quadrimestres derrière lui.
    let ce_mois = ex.mois_de(jour).unwrap_or(11);
    let compare = (ui.annees.compare).and(c.compare).map(Exercice::nom);
    let quads: Vec<usize> = match ui.periode {
        0 => vec![1, 2, 3],
        q => vec![q as usize],
    };
    let lignes: Vec<LigneObjectif> = quads
        .iter()
        .map(|&q| {
            let p = periode(q as u8);
            LigneObjectif {
                q,
                nom: nom_periode(ex, p),
                commence: p.0 <= ce_mois,
                objectif: objectif(q),
                objectif_marge: objectif_marge(q),
                g: c.total(p),
            }
        })
        .collect();
    let vise: Option<i64> = lignes
        .iter()
        .map(|l| l.objectif)
        .collect::<Option<Vec<_>>>()
        .map(|v| v.iter().sum());
    let vise_marge = marge_visee(&lignes);
    let ecart = ecart_a_date(&lignes);
    let n1 = Chiffres::somme(&c.facture_n1, per);
    let part = |v: i64, sur: i64| (v * 100).checked_div(sur).unwrap_or(0);
    let evolution = (n1 > 0).then(|| part(g.facture - n1, n1));
    let tuiles = vec![
        Tuile {
            nom: "Facturé",
            valeur: eur(g.facture),
            sous: match (vise.filter(|v| *v > 0), evolution) {
                (_, Some(e)) if compare.is_some() => format!(
                    "{}{e} % sur {}",
                    if e > 0 { "+ " } else { "" },
                    compare.as_deref().unwrap_or_default()
                ),
                (Some(v), _) => format!("{} % de l'objectif", part(g.facture, v)),
                _ => "HT, sur la période".into(),
            },
            aide: "Factures émises, avoirs déduits",
            etat: Etat::Neutre,
        },
        Tuile {
            nom: "En cours et probable",
            valeur: eur(g.en_cours + g.probable),
            sous: format!("dont {} signés", eur(g.en_cours)),
            aide: "Devis signés à facturer, et devis envoyés selon la chance de leur dossier",
            etat: Etat::Neutre,
        },
        Tuile {
            nom: "Marge brute",
            valeur: g.taux().map_or("—".into(), |_| eur(g.marge)),
            sous: match (g.taux(), vise_marge) {
                (Some(x), Some(v)) => format!("{} · objectif {}", taux(x), taux(v)),
                (Some(x), None) => taux(x),
                _ => "Pas encore de dossier chiffré".into(),
            },
            aide: "Le chiffre d'affaires moins les achats ; pour un dossier en cours, d'après l'objectif de coût du devis",
            etat: match (g.taux(), vise_marge) {
                (Some(x), Some(v)) if x < v => Etat::Sous,
                (Some(_), _) => Etat::Bien,
                _ => Etat::Neutre,
            },
        },
        Tuile {
            nom: "Marge nette",
            valeur: nette.map_or("—".into(), |(m, _)| eur(m)),
            sous: nette
                .filter(|(_, v)| *v > 0)
                .map_or("Aucun dossier soldé".into(), |(m, v)| {
                    format!("{} % · dossiers soldés", part(m, v))
                }),
            aide: "Le facturé moins les achats et le temps interne, des dossiers entièrement facturés ; chacun compte au mois de sa dernière facture",
            etat: Etat::Neutre,
        },
        Tuile {
            nom: "Écart à l'objectif",
            valeur: ecart.map_or("—".into(), signe),
            sous: match (ecart, tout) {
                (Some(_), _) => "à date, facturé et en cours".into(),
                (None, false) if limite => "Pour toute l'entreprise seulement".into(),
                (None, false) => "Sans filtre seulement".into(),
                _ => "Pas d'objectif fixé".into(),
            },
            aide: "Les quadrimestres commencés : facturé et en cours, moins l'objectif",
            etat: match ecart {
                Some(e) if e < 0 => Etat::Sous,
                Some(_) => Etat::Bien,
                None => Etat::Neutre,
            },
        },
    ];
    let colonnes: Vec<Colonne> = if ui.par_mois {
        (per.0..per.1)
            .map(|m| Colonne {
                nom: nom_du_mois(ex, m).to_owned(),
                mois: (m, m + 1),
                g: c.total((m, m + 1)),
                n1: compare.is_some().then(|| c.facture_n1[m]),
                objectif: None,
            })
            .collect()
    } else {
        lignes
            .iter()
            .map(|l| {
                let p = periode(l.q as u8);
                Colonne {
                    nom: l.nom.clone(),
                    mois: p,
                    g: l.g.clone(),
                    n1: compare.is_some().then(|| Chiffres::somme(&c.facture_n1, p)),
                    objectif: l.objectif,
                }
            })
            .collect()
    };
    let groupes = grouper(app, &c, ui.vue, per);
    let mut controle = vec![];
    if ui.vue == Vue::Controle && reelin_socle::anciens::voit_couts(s) {
        let v = reelin_core::anciens::controle(&reelin_socle::anciens::anciens(s), ex);
        let mut total = reelin_core::anciens::Sommes::default();
        for (m, x) in v.into_iter().enumerate().take(per.1).skip(per.0) {
            total += x;
            controle.push((nom_du_mois(ex, m).to_owned(), x));
        }
        controle.push(("Total".into(), total));
    }
    let titre = match ui.vue {
        Vue::Ensemble | Vue::Tresorerie => "Chiffre d'affaires et marge",
        Vue::Marques => "Par marque",
        Vue::Responsables => "Par responsable",
        Vue::Clients => "Par client",
        Vue::Activites => "Par activité",
        Vue::Controle => "Contrôle comptable",
    };
    let mut sous = format!("Exercice {}", ex.nom());
    if ui.periode > 0 {
        sous += &format!(" · {}", nom_periode(ex, per));
    }
    if let Some(m) = &ui.filtre.marque {
        sous += &format!(" · {}", nom_marque(app, m));
    }
    if let Some(r) = &ui.filtre.responsable {
        sous += &format!(" · {}", nom_ou(r, "Sans responsable"));
    }
    if let Some(x) = &ui.filtre.client {
        sous += &format!(" · client « {x} »");
    }
    if let Some(x) = &compare {
        sous += &format!(" · comparé à {x}");
    }
    let page = Page {
        titre,
        sous,
        tuiles,
        colonnes,
        objectifs: lignes,
        groupes,
        colonnes_groupes: match (ui.vue, &compare) {
            (Vue::Activites, None) => 3,
            (Vue::Activites, Some(_)) => 5,
            _ => 7,
        },
        compare,
        controle,
    };
    Some((c, ex, page))
}

fn nom_ou(nom: &str, sinon: &str) -> String {
    if nom.is_empty() { sinon } else { nom }.to_owned()
}

fn nom_marque(app: &ReelinApp, id: &str) -> String {
    app.base
        .marques
        .get(id)
        .map_or_else(|| "Sans marque".to_owned(), |m| m.nom.clone())
}

/// Les lignes d'une vue. Marques et clients par chiffre d'affaires ; les personnes par ordre
/// alphabétique, jamais classées.
fn grouper(app: &ReelinApp, c: &Chiffres, vue: Vue, per: (usize, usize)) -> Vec<LigneGroupe> {
    if matches!(vue, Vue::Ensemble | Vue::Controle) {
        return vec![];
    }
    let comparer = app.pilotage.annees.compare.is_some();
    if vue == Vue::Activites {
        return par_activite(c, per, comparer);
    }
    let cle = |m: &Mouvement| match vue {
        Vue::Marques => marque_de(&app.base, m.page),
        Vue::Responsables => m.responsable.clone(),
        _ => m.client.clone(),
    };
    let mut avant = c.par_avant(per, cle);
    let mut lignes = c.par(per, cle);
    // Un client de l'exercice comparé, sans rien dans celui-ci, a aussi sa ligne.
    if comparer {
        for k in avant.keys() {
            if !lignes.iter().any(|g| g.cle == *k) {
                lignes.push(Groupe {
                    cle: k.clone(),
                    ..Default::default()
                });
            }
        }
    }
    let mut v: Vec<LigneGroupe> = lignes
        .into_iter()
        .map(|g| LigneGroupe {
            nom: match vue {
                Vue::Marques => nom_marque(app, &g.cle),
                Vue::Responsables => nom_ou(&g.cle, "Sans responsable"),
                _ => nom_ou(&g.cle, "Sans client"),
            },
            dossiers: c.dossiers(per, |m| cle(m) == g.cle),
            anciens: c.anciens(per, |m| cle(m) == g.cle),
            avant: comparer.then(|| avant.remove(&g.cle).unwrap_or(0)),
            g,
        })
        .collect();
    if vue == Vue::Responsables {
        v.sort_by_key(|l| cleis_core::text::fold(&l.nom));
    } else {
        v.sort_by_key(|l| std::cmp::Reverse(l.g.ca()));
    }
    v
}

/// Le facturé par activité : le dossier du catalogue, ou le groupe de l'ancien logiciel.
fn par_activite(c: &Chiffres, per: (usize, usize), comparer: bool) -> Vec<LigneGroupe> {
    let mut v: std::collections::BTreeMap<&str, LigneGroupe> = Default::default();
    for (l, avant) in [(&c.activites, false), (&c.activites_avant, true)] {
        if avant && !comparer {
            continue;
        }
        for a in l.iter().filter(|a| (per.0..per.1).contains(&a.mois)) {
            let x = v.entry(&a.nom).or_insert_with(|| LigneGroupe {
                nom: nom_ou(&a.nom, "Sans activité"),
                g: Groupe {
                    cle: a.nom.clone(),
                    ..Default::default()
                },
                avant: comparer.then_some(0),
                dossiers: Default::default(),
                anciens: Default::default(),
            });
            if avant {
                x.avant = x.avant.map(|v| v + a.ca);
            } else {
                x.g.facture += a.ca;
                x.dossiers.extend(a.page);
                x.anciens.extend(a.ancien);
            }
        }
    }
    let mut v: Vec<LigneGroupe> = v.into_values().collect();
    v.sort_by_key(|l| std::cmp::Reverse(l.g.facture));
    v
}

pub(super) fn carte(t: &Tokens) -> Div {
    div()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface_raised)
}

/// Un bouton qui ouvre un menu sous lui.
fn avec_menu(
    app: &ReelinApp,
    m: Menu,
    bouton: gpui_kit::Stateful<Div>,
    boite: Option<Div>,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let ouvert = app.pilotage.menu == Some(m);
    div()
        .relative()
        .child(clic(
            bouton.when(ouvert, |d| d.bg(t.surface_active)),
            cx,
            move |this, _, _| {
                this.pilotage.menu = (this.pilotage.menu != Some(m)).then_some(m);
            },
        ))
        .when_some(boite.filter(|_| ouvert), |d, x| {
            d.child(ui::popup_below(
                x.on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.pilotage.menu = None;
                    cx.notify();
                })),
                CONTROL_MD,
            ))
        })
}

/// Un filtre : tout, ou une valeur.
fn filtre(
    app: &ReelinApp,
    m: Menu,
    tous: &'static str,
    choix: Vec<(String, String)>,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let actuel = match m {
        Menu::Marques => &app.pilotage.filtre.marque,
        _ => &app.pilotage.filtre.responsable,
    };
    let nom = actuel
        .as_ref()
        .and_then(|a| choix.iter().find(|(id, _)| id == a))
        .map_or(tous.to_owned(), |(_, n)| n.clone());
    let actif = actuel.is_some();
    let mut boite = ui::menu_box(t);
    let entrees = std::iter::once((None, tous.to_owned()))
        .chain(choix.into_iter().map(|(id, n)| (Some(id), n)));
    for (i, (id, n)) in entrees.enumerate() {
        boite = boite.child(clic(
            ui::menu_item(format!("pl-choix-{m:?}-{i}"), t, None, n, false),
            cx,
            move |this, _, _| {
                let f = &mut this.pilotage.filtre;
                match m {
                    Menu::Marques => f.marque = id.clone(),
                    _ => f.responsable = id.clone(),
                }
                this.pilotage.menu = None;
            },
        ));
    }
    let bouton = ui::button(
        SharedString::from(format!("pl-filtre-{m:?}")),
        t,
        if actif {
            BtnKind::Default
        } else {
            BtnKind::Ghost
        },
        false,
    )
    .child(nom)
    .child(ui::icon("chevron", 12., t.text_muted));
    avec_menu(app, m, bouton, Some(boite), t, cx)
}

/// Des choix côte à côte.
fn segments(
    id: &'static str,
    noms: Vec<(String, String)>,
    actif: usize,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
    f: impl Fn(&mut PilotageUi, usize) + Clone + 'static,
) -> Div {
    let mut d = div()
        .flex()
        .gap(px(2.))
        .p(px(2.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD);
    for (i, (nom, aide)) in noms.into_iter().enumerate() {
        let on = i == actif;
        let f = f.clone();
        d = d.child(clic(
            div()
                .id(SharedString::from(format!("{id}-{i}")))
                .h(px(22.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(RADIUS_SM)
                .text_color(if on { t.text } else { t.text_muted })
                .when(on, |d| d.bg(t.surface_active))
                .when(!aide.is_empty(), |d| d.tooltip(ui::tip(aide)))
                .child(nom),
            cx,
            move |this, _, _| {
                this.pilotage.menu = None;
                f(&mut this.pilotage, i)
            },
        ));
    }
    d
}

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    if app.pilotage.client.is_none() {
        let champ = cx.new(|cx| InputState::new(window, cx).placeholder("Client"));
        let suivi = cx.subscribe(&champ, |this, champ, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                let v = champ.read(cx).value().trim().to_owned();
                this.pilotage.filtre.client = (!v.is_empty()).then_some(v);
                cx.notify();
            }
        });
        app.pilotage.client = Some((champ, suivi));
    }
    let couts_anciens = (app.session(cx)).is_some_and(|s| {
        reelin_socle::anciens::voit_couts(s) && !reelin_socle::anciens::resumes(s).is_empty()
    });
    if app.pilotage.vue == Vue::Controle && !couts_anciens {
        app.pilotage.vue = Vue::Ensemble;
    }
    let Some((c, ex, page)) = preparer(app, cx) else {
        return div().size_full();
    };
    let droit = app.droit(reelin_core::droits::Droit::Objectifs, cx);
    let voit = app.droit(reelin_core::droits::Droit::VoirFactures, cx);
    // Un périmètre ne montre ni la trésorerie, ni les objectifs, ni la prospection de l'entreprise.
    let limite = app.session(cx).is_some_and(b::limite);
    if (!voit || limite) && app.pilotage.vue == Vue::Tresorerie {
        app.pilotage.vue = Vue::Ensemble;
    }
    let side = colonne(app, &c, voit, couts_anciens, t, cx);
    if app.exports.ouvert {
        return div()
            .size_full()
            .flex()
            .child(side)
            .child(super::exports::centre(app, t, cx));
    }
    if app.pilotage.vue == Vue::Tresorerie {
        return div()
            .size_full()
            .flex()
            .child(side)
            .child(super::tresorerie::centre(app, t, cx));
    }
    let per = periode(app.pilotage.periode);
    let mut corps = div()
        .id("pilotage")
        .flex_1()
        .min_w_0()
        .overflow_y_scroll()
        .p(px(20.))
        .px(px(24.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(entete(app, &c, ex, t, cx));
    if app.pilotage.vue != Vue::Controle {
        corps = corps.child(tuiles(&page, t));
    }
    if app.pilotage.vue == Vue::Ensemble {
        corps = corps
            .child(graphique(app, &c, &page, t, cx))
            .when(!limite, |d| d.child(objectifs(app, &page, droit, t, cx)));
        if !limite
            && app.ouvert(Onglet::Prospection, cx)
            && app.pilotage.filtre == Filtre::default()
        {
            let de = ex.jour_du_mois(per.0 as u32);
            let a = ex.jour_du_mois(per.1 as u32) - 1;
            let devis = app.session(cx).map(b::quotes).unwrap_or_default();
            corps = corps.child(parcours(
                &reelin_core::parcours::calculer(&app.base, devis, de, a),
                t,
            ));
        }
    } else if app.pilotage.vue == Vue::Controle {
        corps = corps.child(controle(app, &page, droit, t, cx));
    } else {
        corps = corps.child(groupes(app, &page, droit, t, cx));
    }
    div().size_full().flex().child(side).child(corps)
}

fn colonne(
    app: &ReelinApp,
    c: &Chiffres,
    voit: bool,
    couts_anciens: bool,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let mut side = kit::sidebar(t);
    for (id, nom, vue) in [
        ("pl-vue", "Vue d'ensemble", Vue::Ensemble),
        ("pl-marques", "Par marque", Vue::Marques),
        ("pl-responsables", "Par responsable", Vue::Responsables),
        ("pl-clients", "Par client", Vue::Clients),
        ("pl-activites", "Par activité", Vue::Activites),
        ("pl-controle", "Contrôle comptable", Vue::Controle),
    ] {
        if vue == Vue::Controle && !couts_anciens {
            continue;
        }
        let on = !app.exports.ouvert && app.pilotage.vue == vue;
        side = side.child(clic(
            kit::side_item(id, t, nom, None, None, on),
            cx,
            move |this, _, _| {
                this.exports.ouvert = false;
                this.pilotage.fermer();
                this.pilotage.vue = vue;
            },
        ));
    }
    side = side
        .child(clic(
            kit::side_item("pl-marges", t, "Marges par dossier", None, None, false),
            cx,
            |this, _, cx| this.voir_liste(View::Projects(Pick::All), cx),
        ))
        .child(clic(
            kit::side_item("pl-exports", t, "Exports", None, None, app.exports.ouvert),
            cx,
            |this, _, _| this.exports.ouvert = true,
        ));
    if voit {
        let retard = if c.en_retard > 0 {
            format!("dont {} en retard", eur(c.en_retard))
        } else {
            "Rien en retard".into()
        };
        side = side
            .child(kit::side_title(t, "Trésorerie"))
            .when(!app.session(cx).is_some_and(b::limite), |d| {
                d.child(clic(
                    kit::side_item(
                        "pl-tresorerie",
                        t,
                        "Prévision",
                        None,
                        None,
                        !app.exports.ouvert && app.pilotage.vue == Vue::Tresorerie,
                    ),
                    cx,
                    |this, _, _| {
                        this.exports.ouvert = false;
                        this.pilotage.fermer();
                        this.pilotage.vue = Vue::Tresorerie;
                    },
                ))
            })
            .child(clic(
                kit::side_item(
                    "pl-encaisser",
                    t,
                    "À encaisser",
                    Some(eur(c.a_encaisser)),
                    None,
                    false,
                )
                .tooltip(ui::tip(retard)),
                cx,
                |this, _, cx| this.voir_liste_filtree(View::Invoices, Liste::AEncaisser, None, cx),
            ))
            .child(clic(
                kit::side_item("pl-payer", t, "À payer", Some(eur(c.a_payer)), None, false)
                    .tooltip(ui::tip(reelin_socle::i18n::plural(
                        c.nb_a_payer,
                        "{} facture fournisseur",
                        "{} factures fournisseurs",
                    ))),
                cx,
                |this, _, cx| {
                    this.voir_liste_filtree(
                        View::Purchases,
                        Liste::Tout,
                        Some(Bought::Approved),
                        cx,
                    )
                },
            ));
    }
    side.child(div().flex_1()).child(clic(
        kit::side_item("pl-exercice", t, "Réglages du pilotage", None, None, false)
            .tooltip(ui::tip("Le mois où commence l'exercice")),
        cx,
        |this, window, cx| this.reglages_exercice(window, cx),
    ))
}

/// Un choix d'exercice : celui que l'on regarde, ou celui auquel on le compare.
fn choix_exercice(
    app: &ReelinApp,
    m: Menu,
    c: &Chiffres,
    ex: Exercice,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let nom = |annee: i64| Exercice { annee, ..ex }.nom();
    let regarde = m == Menu::Exercice;
    let mut boite = ui::menu_box(t);
    let mut entrees: Vec<(Option<i64>, String)> = vec![];
    if !regarde {
        entrees.push((None, "Aucune comparaison".into()));
        // Même sans facture, l'exercice d'avant se compare : il vaut zéro.
        let avant = ex.annee - 1;
        if !c.annees.contains(&avant) {
            entrees.push((Some(avant), nom(avant)));
        }
    }
    entrees.extend(
        (c.annees.iter().rev())
            .filter(|a| regarde || **a != ex.annee)
            .map(|a| (Some(*a), nom(*a))),
    );
    for (i, (annee, n)) in entrees.into_iter().enumerate() {
        boite = boite.child(clic(
            ui::menu_item(format!("pl-{m:?}-{i}"), t, None, n, false),
            cx,
            move |this, _, _| {
                let a = &mut this.pilotage.annees;
                if regarde {
                    a.exercice = annee;
                    a.compare = a.compare.filter(|x| Some(*x) != annee);
                } else {
                    a.compare = annee;
                }
                this.pilotage.menu = None;
                this.pilotage.case = None;
            },
        ));
    }
    let chevron = ui::icon("chevron", 12., t.text_muted);
    let bouton = if regarde {
        ui::button("pl-exercices", t, BtnKind::Ghost, false)
            .text_size(TEXT_LG)
            .child(format!("Exercice {}", ex.nom()))
    } else {
        let actif = app.pilotage.annees.compare;
        ui::button(
            "pl-n1",
            t,
            if actif.is_some() {
                BtnKind::Primary
            } else {
                BtnKind::Default
            },
            false,
        )
        .child(actif.map_or("Comparer à…".to_owned(), |a| {
            format!("Comparé à {}", nom(a))
        }))
    };
    avec_menu(app, m, bouton.child(chevron), Some(boite), t, cx)
}

fn entete(
    app: &ReelinApp,
    c: &Chiffres,
    ex: Exercice,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let marques = app
        .base
        .marques
        .values()
        .map(|m| (m.id.clone(), m.nom.clone()))
        .chain([(String::new(), "Sans marque".to_owned())])
        .collect();
    let responsables: std::collections::BTreeSet<String> = app
        .session(cx)
        .map(|s| {
            b::projects(s)
                .iter()
                .filter_map(|p| b::lead_of(s, p))
                .map(|m| b::member(s, m).0)
                .collect()
        })
        .unwrap_or_default();
    let responsables = responsables.into_iter().map(|r| (r.clone(), r)).collect();
    let periodes = ["Exercice", "Q1", "Q2", "Q3"]
        .iter()
        .enumerate()
        .map(|(i, n)| ((*n).to_owned(), nom_periode(ex, periode(i as u8))))
        .collect();
    let mut boite = ui::menu_box(t);
    for (id, icone, nom, format) in [
        (
            "pl-ex-xlsx",
            "table",
            "Données affichées, Excel",
            Format::Excel,
        ),
        ("pl-ex-csv", "table", "Données affichées, CSV", Format::Csv),
        ("pl-ex-png", "image", "Graphique, image PNG", Format::Png),
        ("pl-ex-pdf", "file", "Page, PDF", Format::Pdf),
        (
            "pl-ex-pieces",
            "table",
            "Détail des pièces, Excel",
            Format::Pieces,
        ),
    ] {
        if format == Format::Png && app.pilotage.vue != Vue::Ensemble
            || format == Format::Pieces && app.pilotage.vue != Vue::Controle
        {
            continue;
        }
        boite = boite.child(clic(
            ui::menu_item(id, t, Some(icone), nom, false),
            cx,
            move |this, _, cx| {
                this.pilotage.menu = None;
                exporter(this, format, cx)
            },
        ));
    }
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .child(choix_exercice(app, Menu::Exercice, c, ex, t, cx))
        .child(div().flex_1())
        .children(
            (app.pilotage.client.as_ref())
                .map(|(champ, _)| div().w(px(130.)).child(Input::new(champ).cleanable(true))),
        )
        .child(filtre(app, Menu::Marques, "Marques", marques, t, cx))
        .child(filtre(
            app,
            Menu::Responsables,
            "Responsables",
            responsables,
            t,
            cx,
        ))
        .child(segments(
            "pl-per",
            periodes,
            app.pilotage.periode as usize,
            t,
            cx,
            |u, i| u.periode = i as u8,
        ))
        .child(choix_exercice(app, Menu::Comparer, c, ex, t, cx))
        .child(avec_menu(
            app,
            Menu::Exporter,
            crate::app::bouton("pl-exporter", t, BtnKind::Default, "Exporter").child(ui::icon(
                "chevron",
                12.,
                t.text_muted,
            )),
            Some(boite),
            t,
            cx,
        ))
}

fn tuiles(page: &Page, t: &Tokens) -> Div {
    let mut d = div().flex().gap(px(10.));
    for (i, k) in page.tuiles.iter().enumerate() {
        d = d.child(
            div()
                .id(SharedString::from(format!("pl-kpi-{i}")))
                .flex_1()
                .min_w_0()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .rounded(RADIUS_LG)
                .border_1()
                .border_color(t.line)
                .bg(t.surface_raised)
                .tooltip(ui::tip(k.aide))
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .font_weight(W_MEDIUM)
                        .text_color(t.text_muted)
                        .child(k.nom),
                )
                .child(
                    div()
                        .text_size(TEXT_XL)
                        .font_weight(W_STRONG)
                        .text_color(match k.etat {
                            Etat::Neutre => t.text,
                            Etat::Bien => t.success_text,
                            Etat::Sous => t.warning_text,
                        })
                        .child(k.valeur.clone()),
                )
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .truncate()
                        .child(k.sous.clone()),
                ),
        );
    }
    d
}

const HAUT: f32 = 220.;

fn graphique(
    app: &ReelinApp,
    c: &Chiffres,
    page: &Page,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let (pas, max) = echelle(&page.colonnes);
    let h = |v: i64| px(v.max(0) as f32 / max as f32 * HAUT);
    let marge = t.success_text;
    let legende = |forme: Div, nom: &str| {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(TEXT_XS)
            .text_color(t.text_muted)
            .child(forme)
            .child(nom.to_owned())
    };
    let carre = || div().size(px(10.)).rounded(px(2.));
    let vise = page.colonnes.iter().any(|x| x.objectif.is_some());
    let titre = div()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(
            div()
                .flex_1()
                .text_size(TEXT_LG)
                .font_weight(W_MEDIUM)
                .child(page.titre),
        )
        .child(legende(carre().bg(t.primary), "Facturé"))
        .child(legende(carre().bg(t.primary.opacity(0.45)), "En cours"))
        .child(legende(
            carre()
                .border_1()
                .border_dashed()
                .border_color(t.accent_text),
            "Probable",
        ))
        .child(legende(carre().bg(marge), "Marge brute"))
        .when(vise, |d| {
            d.child(legende(div().w(px(14.)).h(px(2.)).bg(t.text), "Objectif"))
        })
        .when_some(page.compare.as_ref(), |d, x| {
            d.child(legende(carre().bg(t.text_faint), &format!("Facturé {x}")))
        })
        .child(segments(
            "pl-grain",
            vec![
                ("Quadrimestres".into(), String::new()),
                ("Mois".into(), String::new()),
            ],
            usize::from(app.pilotage.par_mois),
            t,
            cx,
            |u, i| u.par_mois = i == 1,
        ));
    // L'échelle, et ses traits derrière les colonnes.
    let mut axe = div().relative().w(px(48.)).h(px(HAUT)).flex_none();
    let mut zone = div()
        .relative()
        .flex_1()
        .h(px(HAUT))
        .flex()
        .items_end()
        .gap(px(10.));
    for v in (0..).map(|i| i * pas).take_while(|v| *v <= max) {
        let y = h(v);
        axe = axe.child(
            div()
                .absolute()
                .right(px(8.))
                .bottom(y - px(7.))
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(court(v)),
        );
        zone = zone.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(y)
                .h(px(1.))
                .bg(if v == 0 { t.line_strong } else { t.line }),
        );
    }
    let large = if app.pilotage.par_mois { 22. } else { 64. };
    let mut noms = div().flex().gap(px(10.)).pl(px(48.));
    for (i, col) in page.colonnes.iter().enumerate() {
        let ouvert = app.pilotage.menu == Some(Menu::Colonne(i));
        let g = &col.g;
        let pile = div()
            .w(px(large))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(h(g.probable))
                    .when(g.probable > 0, |d| {
                        d.border_1().border_dashed().border_color(t.accent_text)
                    })
                    .rounded_t(px(3.)),
            )
            .child(div().h(h(g.en_cours)).bg(t.primary.opacity(0.45)))
            .child(div().h(h(g.facture)).bg(t.primary));
        let barre = |v: i64, couleur: Hsla| {
            div()
                .w(px(large / 3.))
                .h(h(v))
                .bg(couleur)
                .rounded_t(px(2.))
        };
        let mut boite = div()
            .id(SharedString::from(format!("pl-col-{i}")))
            .relative()
            .flex_1()
            .h_full()
            .flex()
            .items_end()
            .justify_center()
            .gap(px(3.))
            .rounded(RADIUS_SM)
            .hover(|d| d.bg(t.surface_hover.opacity(0.5)))
            .when(ouvert, |d| d.bg(t.surface_hover.opacity(0.5)))
            .when_some(col.n1, |d, v| d.child(barre(v, t.text_faint)))
            .child(pile)
            .child(barre(g.marge, marge));
        if let Some(o) = col.objectif {
            boite = boite.child(
                div()
                    .absolute()
                    .left(px(8.))
                    .right(px(8.))
                    .bottom(h(o))
                    .h(px(2.))
                    .bg(t.text),
            );
        }
        if ouvert {
            boite = boite.child(ui::popup_below(
                detail(c, col, t, cx).on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.pilotage.menu = None;
                    cx.notify();
                })),
                px(40.),
            ));
        }
        zone = zone.child(clic(boite, cx, move |this, _, _| {
            let m = Menu::Colonne(i);
            this.pilotage.menu = (this.pilotage.menu != Some(m)).then_some(m);
        }));
        noms = noms.child(
            div()
                .flex_1()
                .flex()
                .justify_center()
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(col.nom.clone()),
        );
    }
    carte(t)
        .child(titre)
        .child(div().pt(px(8.)).flex().child(axe).child(zone))
        .child(noms)
}

/// Le détail d'une colonne : ses montants, et ses dossiers à ouvrir.
fn detail(c: &Chiffres, col: &Colonne, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let g = &col.g;
    let mut lignes = vec![
        ("Facturé", eur(g.facture)),
        ("En cours", eur(g.en_cours)),
        ("Probable", eur(g.probable)),
    ];
    if let Some(x) = g.taux() {
        lignes.push(("Marge brute", format!("{} · {}", eur(g.marge), taux(x))));
    }
    lignes.extend(col.objectif.map(|o| ("Objectif", eur(o))));
    lignes.extend(col.n1.map(|v| ("Facturé, exercice comparé", eur(v))));
    let mut d = ui::menu_box(t)
        .w(px(250.))
        .p(px(12.))
        .gap(px(6.))
        .child(div().font_weight(W_MEDIUM).child(col.nom.clone()));
    for (nom, v) in lignes {
        d = d.child(
            div()
                .flex()
                .text_size(TEXT_SM)
                .child(div().flex_1().text_color(t.text_muted).child(nom))
                .child(v),
        );
    }
    let pages = c.dossiers(col.mois, |_| true);
    let anciens = c.anciens(col.mois, |_| true);
    let nom = col.nom.clone();
    let nom_anciens = col.nom.clone();
    d.when(!pages.is_empty(), |d| {
        d.child(div().pt(px(4.)).flex().child(clic(
            crate::app::bouton(
                "pl-ouvrir",
                t,
                BtnKind::Default,
                &reelin_socle::i18n::plural(
                    pages.len(),
                    "Ouvrir le dossier",
                    "Ouvrir les {} dossiers",
                ),
            ),
            cx,
            move |this, _, cx| this.voir_dossiers(nom.clone(), pages.clone(), cx),
        )))
    })
    .when(!anciens.is_empty(), |d| {
        d.child(div().pt(px(4.)).flex().child(clic(
            crate::app::bouton(
                "pl-ouvrir-anciens",
                t,
                BtnKind::Default,
                &reelin_socle::i18n::plural(
                    anciens.len(),
                    "Ouvrir l'ancien dossier",
                    "Ouvrir les {} anciens dossiers",
                ),
            ),
            cx,
            move |this, _, cx| this.voir_anciens(nom_anciens.clone(), anciens.clone(), cx),
        )))
    })
}

/// Une case de tableau : `None` prend la place qui reste.
pub(super) fn cellule(w: Option<f32>, el: impl IntoElement) -> Div {
    match w {
        Some(w) => div().w(px(w)).flex_none().flex().justify_end(),
        None => div().flex_1().min_w_0().flex().truncate(),
    }
    .child(el)
}

pub(super) fn rangee(t: &Tokens, titre: bool) -> Div {
    div()
        .h(px(34.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(t.line)
        .when(titre, |d| {
            d.text_size(TEXT_XS)
                .text_color(t.text_muted)
                .font_weight(W_MEDIUM)
        })
}

fn objectifs(
    app: &ReelinApp,
    page: &Page,
    droit: bool,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let l = [
        None,
        Some(130.),
        Some(130.),
        Some(120.),
        Some(120.),
        Some(110.),
        Some(80.),
    ];
    let mut tete = rangee(t, true);
    for (w, n) in l.into_iter().zip(TITRES_OBJECTIFS) {
        tete = tete.child(cellule(w, n));
    }
    let couleur = |v: Option<i64>| match v {
        Some(x) if x < 0 => t.warning_text,
        Some(_) => t.success_text,
        None => t.text_faint,
    };
    let modifiable = droit && app.pilotage.filtre == Filtre::default();
    let mut d = carte(t).gap(px(0.)).child(
        div()
            .flex()
            .items_center()
            .pb(px(8.))
            .child(
                div()
                    .flex_1()
                    .text_size(TEXT_LG)
                    .font_weight(W_MEDIUM)
                    .child("Objectifs et écarts"),
            )
            .when(app.pilotage.filtre != Filtre::default(), |d| {
                d.child(kit::faint(
                    t,
                    "Les objectifs valent pour toute l'organisation",
                ))
            }),
    );
    d = d.child(tete);
    let mut case = |q: usize, marge: bool, texte: String| -> AnyElement {
        if let Some(c) = &app.pilotage.case
            && c.q == q
            && c.marge == marge
        {
            return div()
                .w(px(110.))
                .child(Input::new(&c.champ))
                .into_any_element();
        }
        if !modifiable {
            return div().child(texte).into_any_element();
        }
        clic(
            div()
                .id(SharedString::from(format!("pl-obj-{q}-{marge}")))
                .h(px(26.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(RADIUS_SM)
                .border_1()
                .border_color(t.line)
                .hover(|d| d.border_color(t.line_strong).bg(t.surface_hover))
                .tooltip(ui::tip(
                    "Modifier l'objectif ; Entrée enregistre, Échap annule",
                ))
                .child(texte),
            cx,
            move |this, window, cx| this.saisir_objectif(q, marge, window, cx),
        )
        .into_any_element()
    };
    let tiret = || "—".to_owned();
    for x in &page.objectifs {
        let (e, em) = (x.ecart(), x.ecart_marge());
        d = d.child(
            rangee(t, false)
                .child(cellule(
                    l[0],
                    div().font_weight(W_MEDIUM).child(x.nom.clone()),
                ))
                .child(cellule(
                    l[1],
                    case(x.q, false, x.objectif.map_or_else(tiret, eur)),
                ))
                .child(cellule(l[2], eur(x.g.ca())))
                .child(cellule(
                    l[3],
                    div()
                        .text_color(couleur(e))
                        .child(e.map_or_else(tiret, signe)),
                ))
                .child(cellule(
                    l[4],
                    case(x.q, true, x.objectif_marge.map_or_else(tiret, taux)),
                ))
                .child(cellule(l[5], x.g.taux().map_or_else(tiret, taux)))
                .child(cellule(
                    l[6],
                    div()
                        .text_color(couleur(em))
                        .child(em.map_or_else(tiret, points)),
                )),
        );
    }
    if page.objectifs.len() > 1 {
        let x = total_objectifs(&page.objectifs);
        d = d.child(
            rangee(t, false)
                .border_b_0()
                .font_weight(W_STRONG)
                .child(cellule(l[0], "Exercice"))
                .child(cellule(l[1], x.objectif.map_or_else(tiret, eur)))
                .child(cellule(l[2], eur(x.g.ca())))
                .child(
                    cellule(l[3], x.ecart().map_or_else(tiret, signe))
                        .id("pl-ecart-date")
                        .tooltip(ui::tip("Quadrimestres commencés seulement")),
                )
                .child(cellule(l[4], x.objectif_marge.map_or_else(tiret, taux)))
                .child(cellule(l[5], x.g.taux().map_or_else(tiret, taux)))
                .child(cellule(l[6], x.ecart_marge().map_or_else(tiret, points))),
        );
    }
    d
}

fn points(bp: i64) -> String {
    let p = (bp as f64 / 100.).round() as i64;
    format!(
        "{}{p} {}",
        if p > 0 { "+ " } else { "" },
        if p.abs() > 1 { "pts" } else { "pt" }
    )
}

fn groupes(
    app: &ReelinApp,
    page: &Page,
    droit: bool,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let l = [
        None,
        Some(80.),
        Some(120.),
        Some(120.),
        Some(120.),
        Some(120.),
        Some(70.),
    ];
    let mut tete = rangee(t, true);
    for (w, n) in (l.into_iter().zip(titres_groupes(page))).take(page.colonnes_groupes) {
        tete = tete.child(cellule(w, n));
    }
    // Les groupes de l'ancien logiciel, pour qui les rattache au catalogue.
    let rattache = droit && app.pilotage.vue == Vue::Activites;
    let (dossiers_cat, anciens_groupes) = match app.session(cx) {
        Some(s) if rattache => (
            (reelin_socle::catalogue::catalogue(s).dossiers.into_iter())
                .filter(|d| d.parent.is_none())
                .map(|d| d.nom)
                .collect::<Vec<_>>(),
            (reelin_socle::anciens::resumes(s).iter())
                .flat_map(|r| r.activites.iter().map(|a| a.1.as_str()))
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .map(str::to_owned)
                .collect::<std::collections::BTreeSet<_>>(),
        ),
        _ => Default::default(),
    };
    let mut d = carte(t)
        .gap(px(0.))
        .child(
            div()
                .pb(px(8.))
                .text_size(TEXT_LG)
                .font_weight(W_MEDIUM)
                .child(page.titre),
        )
        .child(tete);
    if page.groupes.is_empty() {
        d = d.child(
            div()
                .pt(px(12.))
                .child(kit::faint(t, "Rien sur la période")),
        );
    }
    for (i, x) in page.groupes.iter().enumerate() {
        let couleur = (app.pilotage.vue == Vue::Marques).then(|| {
            let c = app.base.marques.get(&x.g.cle).map(|m| m.couleur.clone());
            div()
                .size(px(8.))
                .rounded_full()
                .bg(kit::brand_color(t, c.as_deref().unwrap_or("#8f8f8f")))
        });
        let (nom, pages, anciens) = (x.nom.clone(), x.dossiers.clone(), x.anciens.clone());
        let menu = (rattache && !dossiers_cat.is_empty())
            .then(|| rattacher(app, i, &x.g.cle, &dossiers_cat, &anciens_groupes, t, cx))
            .flatten();
        let [troisieme, quatrieme] = match x.avant {
            Some(v) => [eur(v), signe(x.g.facture - v)],
            None => [eur(x.g.en_cours), eur(x.g.probable)],
        };
        let valeurs = [
            (x.dossiers.len() + x.anciens.len()).to_string(),
            eur(x.g.facture),
            troisieme,
            quatrieme,
            x.g.taux().map_or("—".to_owned(), |_| eur(x.g.marge)),
            x.g.taux().map_or("—".to_owned(), taux),
        ];
        d = d.child(clic(
            rangee(t, false)
                .id(SharedString::from(format!("pl-groupe-{i}")))
                .hover(|d| d.bg(t.surface_hover))
                .tooltip(ui::tip("Ouvrir ces dossiers"))
                .child(
                    cellule(l[0], div())
                        .items_center()
                        .gap(px(8.))
                        .children(couleur)
                        .child(div().font_weight(W_MEDIUM).child(x.nom.clone()))
                        .children(menu),
                )
                .children(
                    (l.into_iter().skip(1).zip(valeurs.into_iter().enumerate()))
                        .take(page.colonnes_groupes - 1)
                        .map(|(w, (k, v))| {
                            cellule(
                                w,
                                div().when(k == 3, |d| d.text_color(t.text_muted)).child(v),
                            )
                        }),
                ),
            cx,
            move |this, _, cx| {
                if !pages.is_empty() {
                    this.voir_dossiers(nom.clone(), pages.clone(), cx)
                } else if !anciens.is_empty() {
                    this.voir_anciens(nom.clone(), anciens.clone(), cx)
                }
            },
        ));
    }
    d
}

/// « Compter avec… » : le dossier du catalogue où ranger un groupe de l'ancien logiciel, ou les
/// groupes déjà rattachés à cette ligne, à en retirer.
fn rattacher(
    app: &ReelinApp,
    i: usize,
    cle: &str,
    dossiers: &[String],
    anciens: &std::collections::BTreeSet<String>,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Option<impl IntoElement + use<>> {
    let r = &app.base.reglages.activites_anciennes;
    let mut choix = vec![];
    let mut entree = |nom: String, groupe: String, vers: Option<String>, k: usize| {
        choix.push(clic(
            ui::menu_item(format!("pl-rat-{i}-{k}"), t, None, nom, false),
            cx,
            move |this, _, cx| {
                this.pilotage.menu = None;
                let mut r = this.base.reglages.clone();
                match &vers {
                    Some(v) => r.activites_anciennes.insert(groupe.clone(), v.clone()),
                    None => r.activites_anciennes.remove(&groupe),
                };
                this.base.enregistrer_reglages(r, crate::app::maintenant());
                this.ecrire(cx);
            },
        ));
    };
    let mut k = 0;
    for (groupe, _) in r.iter().filter(|(_, v)| *v == cle) {
        entree(format!("Séparer « {groupe} »"), groupe.clone(), None, k);
        k += 1;
    }
    if anciens.contains(cle) && !r.contains_key(cle) && !dossiers.iter().any(|d| d == cle) {
        for d in dossiers {
            entree(
                format!("Compter avec « {d} »"),
                cle.to_owned(),
                Some(d.clone()),
                k,
            );
            k += 1;
        }
    }
    if choix.is_empty() {
        return None;
    }
    let bouton = ui::icon_button(SharedString::from(format!("pl-rat-{i}")), t, "link", true)
        .tooltip(ui::tip("Rapprocher du catalogue"));
    let menu = avec_menu(
        app,
        Menu::Rattacher(i),
        bouton,
        Some(ui::menu_box(t).children(choix)),
        t,
        cx,
    );
    // Le clic ne va pas à la ligne, qui ouvrirait ses dossiers.
    Some(
        div()
            .id(SharedString::from(format!("pl-rat-zone-{i}")))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(menu),
    )
}

/// Les totaux des anciens dossiers, mois par mois, pour les rapprocher de la comptabilité.
fn controle(
    app: &ReelinApp,
    page: &Page,
    droit: bool,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let mut tete = rangee(t, true);
    for (i, n) in TITRES_CONTROLE.into_iter().enumerate() {
        tete = tete.child(cellule((i > 0).then_some(140.), n));
    }
    let coche = app.base.reglages.ajustements;
    let mut d = carte(t)
        .gap(px(0.))
        .child(
            div()
                .pb(px(8.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(TEXT_LG)
                        .font_weight(W_MEDIUM)
                        .child(page.titre),
                )
                .child(kit::faint(
                    t,
                    "Pièces de l'ancien logiciel, à leur date, HT",
                ))
                .child(div().flex_1())
                .when(droit, |d| {
                    d.child(clic(
                        div()
                            .id("pl-ajustements")
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .cursor_pointer()
                            .tooltip(ui::tip(
                                "Le chiffre d'affaires ne change pas, seulement les marges",
                            ))
                            .child(ui::tick_box(t, coche))
                            .child("Compter les ajustements dans les marges"),
                        cx,
                        |this, _, cx| {
                            let mut r = this.base.reglages.clone();
                            r.ajustements = !r.ajustements;
                            this.base.enregistrer_reglages(r, crate::app::maintenant());
                            this.ecrire(cx);
                        },
                    ))
                }),
        )
        .child(tete);
    for (i, (nom, x)) in page.controle.iter().enumerate() {
        let mut r = rangee(t, false)
            .when(i + 1 == page.controle.len(), |d| d.font_weight(W_STRONG))
            .child(cellule(None, nom.clone()));
        for v in montants(x) {
            r = r.child(cellule(Some(140.), b::exact(v, "EUR")));
        }
        d = d.child(r);
    }
    d
}

const TITRES_CONTROLE: [&str; 6] = [
    "Mois",
    "Facturé",
    "Achats",
    "Temps interne",
    "Ajust. ventes",
    "Ajust. achats",
];

fn montants(x: &reelin_core::anciens::Sommes) -> [i64; 5] {
    [
        x.ventes,
        x.achats,
        x.internes,
        x.ajust_ventes,
        x.ajust_achats,
    ]
}

/// Chaque pièce qui compte dans le contrôle de la période, pour retrouver un écart.
fn pieces(app: &ReelinApp, cx: &Context<ReelinApp>) -> Option<Vec<Vec<Cellule>>> {
    let s = app.session(cx)?;
    if !reelin_socle::anciens::voit_couts(s) {
        return None;
    }
    let ex = app.exercice();
    let (de, a) = periode(app.pilotage.periode);
    let v = reelin_socle::anciens::anciens(s);
    let mut lignes: Vec<_> = reelin_core::anciens::pieces_de(&v, ex)
        .filter(|(_, p)| ex.mois_de(p.date).is_some_and(|m| (de..a).contains(&m)))
        .collect();
    lignes.sort_by_key(|(d, p)| (p.date, d.numero));
    Some(
        lignes
            .into_iter()
            .map(|(d, p)| {
                let mut l = vec![
                    Cellule::Texte(reelin_socle::screens::billing::jour_fr(p.date)),
                    Cellule::Texte(p.nom().to_owned()),
                    Cellule::Texte(p.numero.clone()),
                    Cellule::Texte(format!("{:04}", d.numero)),
                    Cellule::Texte(d.client.clone()),
                    Cellule::Texte(p.emetteur[0].clone()),
                ];
                l.extend(montants(&p.sommes()).map(Cellule::Montant));
                l
            })
            .collect(),
    )
}

const TITRES_PIECES: [&str; 11] = [
    "Date",
    "Pièce",
    "Numéro",
    "Dossier",
    "Client",
    "Émetteur",
    "Facturé",
    "Achats",
    "Temps interne",
    "Ajust. ventes",
    "Ajust. achats",
];

const TITRES_OBJECTIFS: [&str; 7] = [
    "Quadrimestre",
    "Objectif CA",
    "Réel et en cours",
    "Écart",
    "Objectif marge",
    "Marge brute",
    "Écart",
];
const TITRES_GROUPES: [&str; 7] = [
    "Nom",
    "Dossiers",
    "Facturé",
    "En cours",
    "Probable",
    "Marge brute",
    "Taux",
];

/// Avec une comparaison, l'autre exercice prend la place de ce qui reste à facturer.
fn titres_groupes(page: &Page) -> [String; 7] {
    let mut v = TITRES_GROUPES.map(str::to_owned);
    if let Some(x) = &page.compare {
        v[3] = format!("Facturé {x}");
        v[4] = "Écart".into();
    }
    v
}

/// Le tableau montré, pour Excel ou CSV.
fn donnees(page: &Page) -> (Vec<String>, Vec<Vec<Cellule>>) {
    let m = |v: Option<i64>| v.map_or(Cellule::Vide, Cellule::Montant);
    let pct = |v: Option<i64>| v.map_or(Cellule::Vide, |x| Cellule::Nombre(x as f64 / 100.));
    if !page.controle.is_empty() {
        let lignes = (page.controle.iter())
            .map(|(nom, x)| {
                let mut l = vec![Cellule::Texte(nom.clone())];
                l.extend(montants(x).map(Cellule::Montant));
                l
            })
            .collect();
        return (TITRES_CONTROLE.map(str::to_owned).to_vec(), lignes);
    }
    if page.groupes.is_empty() {
        let n1 = (page.compare.as_ref()).map_or("Facturé N-1".into(), |x| format!("Facturé {x}"));
        let titres = [
            "Période",
            "Facturé",
            "En cours",
            "Probable",
            "Marge brute",
            "Taux de marge (%)",
            "Objectif CA",
            &n1,
        ]
        .map(str::to_owned)
        .to_vec();
        let lignes = page
            .colonnes
            .iter()
            .map(|c| {
                vec![
                    Cellule::Texte(c.nom.clone()),
                    m(Some(c.g.facture)),
                    m(Some(c.g.en_cours)),
                    m(Some(c.g.probable)),
                    m(c.g.taux().map(|_| c.g.marge)),
                    pct(c.g.taux()),
                    m(c.objectif),
                    m(c.n1),
                ]
            })
            .collect();
        return (titres, lignes);
    }
    let lignes = page
        .groupes
        .iter()
        .map(|x| {
            vec![
                Cellule::Texte(x.nom.clone()),
                Cellule::Nombre((x.dossiers.len() + x.anciens.len()) as f64),
                m(Some(x.g.facture)),
                m(Some(x.avant.unwrap_or(x.g.en_cours))),
                m(Some(x.avant.map_or(x.g.probable, |v| x.g.facture - v))),
                m(x.g.taux().map(|_| x.g.marge)),
                pct(x.g.taux()),
            ]
        })
        .map(|l: Vec<Cellule>| l.into_iter().take(page.colonnes_groupes).collect())
        .collect();
    let mut titres = titres_groupes(page);
    titres[6] = "Taux de marge (%)".into();
    (titres[..page.colonnes_groupes].to_vec(), lignes)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Excel,
    Csv,
    Png,
    Pdf,
    Pieces,
}

fn exporter(app: &mut ReelinApp, f: Format, cx: &mut Context<ReelinApp>) {
    if !app.peut_exporter("pilotage", cx) {
        return;
    }
    let Some((_, _, page)) = preparer(app, cx) else {
        return;
    };
    let detail = if f == Format::Pieces {
        pieces(app, cx).unwrap_or_default()
    } else {
        vec![]
    };
    let ext = match f {
        Format::Excel | Format::Pieces => "xlsx",
        Format::Csv => "csv",
        Format::Png => "png",
        Format::Pdf => "pdf",
    };
    let defaut = reelin_socle::pieces::nom_sur(&format!(
        "Pilotage, {}, {} {}.{ext}",
        page.titre, page.sous, app.aujourdhui
    ));
    let rx = cx.prompt_for_new_path(&crate::export::telechargements(), Some(&defaut));
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(Some(chemin))) = rx.await {
            let _ = this.update(cx, |this, cx| {
                let r = ecrire(&page, &detail, f, &chemin);
                this.toast = Some(match r {
                    Ok(()) => format!("Exporté : {}", chemin.display()),
                    Err(e) => format!("Export impossible : {e}"),
                });
                cx.notify();
            });
        }
    })
    .detach();
}

fn ecrire(
    page: &Page,
    detail: &[Vec<Cellule>],
    f: Format,
    chemin: &std::path::Path,
) -> anyhow::Result<()> {
    match f {
        Format::Pieces => crate::export::ecrire_tableau(chemin, "Pièces", &TITRES_PIECES, detail),
        Format::Excel | Format::Csv => {
            let (titres, lignes) = donnees(page);
            let titres: Vec<&str> = titres.iter().map(String::as_str).collect();
            crate::export::ecrire_tableau(chemin, "Pilotage", &titres, &lignes)
        }
        Format::Png => Ok(std::fs::write(chemin, crate::pilotage_export::png(page)?)?),
        Format::Pdf => {
            let (titres, lignes) = donnees(page);
            let titres: Vec<&str> = titres.iter().map(String::as_str).collect();
            let lignes = lignes
                .iter()
                .map(|l| l.iter().map(Cellule::en_texte).collect())
                .collect::<Vec<Vec<String>>>();
            Ok(std::fs::write(
                chemin,
                crate::pilotage_export::pdf(page, &titres, &lignes),
            )?)
        }
    }
}

/// Ce que devient la prospection sur la période (T1, T2) : l'ensemble, jamais une personne.
fn parcours(p: &reelin_core::parcours::Parcours, t: &Tokens) -> Div {
    use reelin_core::parcours::ETAPES;
    let bloc = |titre: &'static str| {
        div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(t.line)
            .bg(t.surface_raised)
            .child(div().text_size(TEXT_LG).font_weight(W_MEDIUM).child(titre))
    };
    let barre = |nom: SharedString, part: usize, valeur: String| {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().w(px(130.)).flex_none().truncate().child(nom))
            .child(
                div()
                    .flex_1()
                    .h(px(8.))
                    .rounded_full()
                    .bg(t.surface_active)
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .bg(t.primary)
                            .w(gpui_kit::relative(part.min(100) as f32 / 100.)),
                    ),
            )
            .child(
                div()
                    .w(px(90.))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(valeur),
            )
    };
    let mut gauche = bloc("De la prise de contact à la signature")
        .flex_1()
        .min_w_0();
    if p.etapes[0] == 0 {
        gauche = gauche.child(kit::faint(t, "Aucune prise de contact sur la période"));
    } else {
        for (i, nom) in ETAPES.into_iter().enumerate() {
            let part = p.part(i, 0).unwrap_or(0);
            let v = if i == 0 {
                p.etapes[0].to_string()
            } else {
                format!("{} · {part} %", p.etapes[i])
            };
            gauche = gauche.child(barre(nom.into(), part, v));
        }
    }
    let mut droite = bloc("Devis décidés").w(px(320.)).flex_none();
    droite = match p.signature() {
        Some(s) => droite
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_weight(W_STRONG)
                            .child(format!("{s} %")),
                    )
                    .child(kit::faint(
                        t,
                        format!("signés, {} sur {}", p.signes, p.decides),
                    )),
            )
            .child(kit::faint(
                t,
                format!("{} signés sur {}", eur(p.signes_ht), eur(p.decides_ht)),
            )),
        None => droite.child(kit::faint(t, "Aucun devis signé ou refusé sur la période")),
    };
    let total: usize = p.motifs.iter().map(|m| m.1).sum();
    if total > 0 {
        droite = droite.child(kit::label(t, "Pourquoi une affaire s'arrête"));
        for (nom, n) in p.motifs.iter().take(6) {
            let part = (n * 100).checked_div(total).unwrap_or(0);
            droite = droite.child(barre(nom.clone().into(), part, n.to_string()));
        }
    }
    div().flex().gap(px(12.)).child(gauche).child(droite)
}

impl ReelinApp {
    /// Une case d'objectif, prête à taper.
    fn saisir_objectif(
        &mut self,
        q: usize,
        marge: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ex = self.exercice();
        let r = &self.base.reglages;
        let v = if marge {
            r.objectifs_marge.get(&ex.cle(q)).map(|x| b::pct_text(*x))
        } else {
            r.objectifs.get(&ex.cle(q)).map(|x| (x / 100).to_string())
        };
        let champ = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(if marge { "%" } else { "€ HT" })
                .default_value(v.unwrap_or_default())
        });
        let abonnement = cx.subscribe(&champ, |this, _, ev: &InputEvent, cx| match ev {
            InputEvent::PressEnter { .. } => this.fixer_objectif(cx),
            // Quitter la case n'enregistre rien.
            InputEvent::Blur => {
                this.pilotage.case = None;
                cx.notify();
            }
            _ => {}
        });
        champ.update(cx, |s, cx| s.focus(window, cx));
        self.pilotage.menu = None;
        self.pilotage.case = Some(Case {
            q,
            marge,
            champ,
            _abonnement: abonnement,
        });
    }

    /// L'exercice montré.
    fn exercice(&self) -> Exercice {
        let jour = reelin_socle::screens::commun::today();
        let ex = Exercice::de(jour, self.base.reglages.debut_exercice);
        Exercice {
            annee: self.pilotage.annees.exercice.unwrap_or(ex.annee),
            ..ex
        }
    }

    fn fixer_objectif(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.pilotage.case.take() else {
            return;
        };
        let ex = self.exercice();
        let texte = c.champ.read(cx).value().trim().to_owned();
        let cle = ex.cle(c.q);
        let mut r = self.base.reglages.clone();
        if texte.is_empty() {
            if c.marge {
                r.objectifs_marge.remove(&cle);
            } else {
                r.objectifs.remove(&cle);
            }
        } else if c.marge {
            let Some(p) = b::parse_pct(&texte).filter(|p| *p <= 10_000) else {
                self.toast = Some("Objectif de marge : un pourcentage, de 0 à 100".into());
                return cx.notify();
            };
            r.objectifs_marge.insert(cle, p);
        } else {
            let Some(v) = b::parse_cents(&texte).filter(|v| *v >= 0) else {
                self.toast = Some("Objectif : un montant en euros".into());
                return cx.notify();
            };
            r.objectifs.insert(cle, v);
        }
        if r != self.base.reglages {
            self.base.enregistrer_reglages(r, crate::app::maintenant());
            self.ecrire(cx);
        }
        cx.notify();
    }

    fn reglages_exercice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialogue_reglages(window, cx);
        if let Some(c) = self.cleis.clone() {
            c.update(cx, |a, _| {
                if let Some(s) = a.session() {
                    s.settings_page = super::reglages::EXERCICE;
                }
            });
        }
    }

    /// La liste des dossiers, réduite à ceux-ci.
    fn voir_dossiers(
        &mut self,
        nom: String,
        pages: std::collections::BTreeSet<reelin_core::ids::PageId>,
        cx: &mut Context<Self>,
    ) {
        self.pilotage.menu = None;
        self.voir_liste(View::Projects(Pick::All), cx);
        if let Some(c) = &self.cleis {
            c.update(cx, |a, _| {
                if let Some(s) = a.session() {
                    let v = pages.into_iter().map(|p| p.c()).collect();
                    s.billing.ui.choisis = Some((nom, v));
                }
            });
        }
    }

    /// La liste des anciens dossiers, réduite à ceux-ci.
    fn voir_anciens(
        &mut self,
        nom: String,
        numeros: std::collections::BTreeSet<u32>,
        cx: &mut Context<Self>,
    ) {
        self.pilotage.menu = None;
        self.voir_liste(View::Anciens, cx);
        if let Some(c) = &self.cleis {
            c.update(cx, |a, cx| {
                a.bill_anciens_maj(cx, |u| {
                    *u = Default::default();
                    u.choisis = Some((nom, numeros));
                })
            });
        }
    }

    /// Une facture fournisseur, ouverte dans la liste des achats.
    pub fn voir_achat(&mut self, id: reelin_core::facturation::DocId, cx: &mut Context<Self>) {
        self.voir_liste_filtree(View::Purchases, Liste::Tout, Some(Bought::All), cx);
        if let Some(c) = &self.cleis {
            c.update(cx, |a, _| {
                if let Some(s) = a.session() {
                    s.billing.ui.purchase = Some(id);
                }
            });
        }
    }

    /// Une liste filtrée de Dossiers (depuis le Pilotage).
    pub fn voir_liste_filtree(
        &mut self,
        v: View,
        l: Liste,
        bt: Option<Bought>,
        cx: &mut Context<Self>,
    ) {
        self.voir_liste(v, cx);
        if let Some(c) = &self.cleis {
            c.update(cx, |a, _| {
                if let Some(s) = a.session() {
                    s.billing.ui.liste = l;
                    if let Some(bt) = bt {
                        s.billing.ui.bought = bt;
                    }
                }
            });
        }
        self.onglet = Onglet::Dossiers;
    }
}
