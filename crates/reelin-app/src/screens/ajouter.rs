//! « Ajouter des prospects » (L-24) : une seule porte, quelle que soit la façon dont ils arrivent.
//! Recherche par IA, à la main, profil LinkedIn, contacts déjà connus, carte de visite (.vcf),
//! tableau. Rien n'entre sans relecture, et l'origine est retenue.

use super::importer::{self, ImportUi};
use super::objectifs::{self, ObjectifUi};
use crate::app::{Dialogue, FiltrePistes, Onglet, ReelinApp, date_fr, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Div, Entity, PathPromptOptions, SharedString, Subscription, Window, div, px,
};
use reelin_core::importation::{self as imp, Champ, Depart, Ligne};
use reelin_core::texte::fold;
use reelin_core::{Origine, Statut, rules};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM};
use std::collections::BTreeSet;

/// Par où arrivent les prospects, dans l'ordre de la fenêtre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moyen {
    Ia,
    Main,
    LinkedIn,
    Contacts,
    Carte,
    Tableau,
}

impl Moyen {
    const TOUS: [Moyen; 6] = [
        Moyen::Ia,
        Moyen::Main,
        Moyen::LinkedIn,
        Moyen::Contacts,
        Moyen::Carte,
        Moyen::Tableau,
    ];
    fn libelle(self) -> &'static str {
        match self {
            Moyen::Ia => "Recherche par IA",
            Moyen::Main => "À la main",
            Moyen::LinkedIn => "Profil LinkedIn",
            Moyen::Contacts => "Mes contacts",
            Moyen::Carte => "Carte de visite",
            Moyen::Tableau => "Tableau Excel",
        }
    }
}

const SOURCES: [&str; 5] = [
    "Rendez-vous",
    "Salon",
    "Recommandation",
    "Appel reçu",
    "Autre",
];

/// Où en est la personne : l'étape, et ce qu'on fait le plus souvent ensuite.
const ETAPES: [(Statut, &str, &str); 3] = [
    (Statut::AInviter, "Jamais contacté", "Inviter"),
    (Statut::Connectee, "Déjà en lien", "Écrire"),
    (Statut::EnDiscussion, "En discussion", "Rappeler"),
];

/// Les cases de la personne.
#[derive(Clone)]
struct Cases {
    prenom: Entity<InputState>,
    nom: Entity<InputState>,
    societe: Entity<InputState>,
    poste: Entity<InputState>,
    telephone: Entity<InputState>,
    email: Entity<InputState>,
    linkedin: Entity<InputState>,
    note: Entity<TextareaState>,
}

pub struct AjouterUi {
    pub moyen: Moyen,
    pub import: ImportUi,
    pub recherche: ObjectifUi,
    cases: Cases,
    /// Le texte collé d'un profil, et ce qui en a été deviné.
    colle: Entity<TextareaState>,
    devine: Vec<Champ>,
    carte_lue: bool,
    source: Option<&'static str>,
    statut: Statut,
    action: Entity<InputState>,
    echeance: Entity<InputState>,
    marque: Option<String>,
    filtre: Entity<InputState>,
    choisis: BTreeSet<String>,
    erreur: Option<String>,
    _subs: Vec<Subscription>,
}

impl ReelinApp {
    pub fn ajouter_prospects(&mut self, moyen: Moyen, window: &mut Window, cx: &mut Context<Self>) {
        let mut champ = |ph: &'static str, v: String| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
        };
        let (prenom, nom) = (champ("", String::new()), champ("", String::new()));
        let societe = champ("", String::new());
        let (poste, telephone) = (champ("", String::new()), champ("", String::new()));
        let (email, linkedin) = (champ("", String::new()), champ("", String::new()));
        let action = champ("Prochaine action", ETAPES[0].2.into());
        let echeance = champ("JJ/MM/AAAA", date_fr(&self.aujourdhui));
        let filtre = champ("Rechercher un contact", String::new());
        let note = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 5));
        let colle = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 8));
        let mut subs = vec![];
        for e in [&societe, &filtre] {
            subs.push(cx.subscribe(e, |_, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }));
        }
        subs.push(
            cx.subscribe_in(&colle, window, |this, st, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::Change) {
                    let (l, devine) = imp::lire_profil(&st.read(cx).value());
                    if let Some(ui) = ouverte(this) {
                        ui.devine = devine;
                        ui.cases.clone().remplir(&l, window, cx);
                    }
                    cx.notify();
                }
            }),
        );
        if moyen == Moyen::Main {
            prenom.update(cx, |s, cx| s.focus(window, cx));
        }
        let marque = match &self.filtre_pistes {
            FiltrePistes::Marque(m) => Some(m.clone()),
            _ => self.base.marques.keys().next().cloned(),
        };
        let recherche = self.criteres_recherche(marque.clone(), window, cx);
        self.dialogue = Some(Dialogue::Ajouter(Box::new(AjouterUi {
            moyen,
            import: ImportUi::neuf(window, cx),
            recherche,
            cases: Cases {
                prenom,
                nom,
                societe,
                poste,
                telephone,
                email,
                linkedin,
                note,
            },
            colle,
            devine: vec![],
            carte_lue: false,
            source: None,
            statut: Statut::AInviter,
            action,
            echeance,
            marque,
            filtre,
            choisis: BTreeSet::new(),
            erreur: None,
            _subs: subs,
        })));
        cx.notify();
    }

    /// La saisie à la main, avec sa société déjà écrite.
    pub fn ajouter_personne_chez(
        &mut self,
        societe: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ajouter_prospects(Moyen::Main, window, cx);
        if let Some(ui) = ouverte(self) {
            ui.cases
                .societe
                .update(cx, |s, cx| s.set_value(societe.to_owned(), window, cx));
        }
    }

    /// La case où coller un profil.
    pub fn texte_profil(&self) -> Option<Entity<TextareaState>> {
        match &self.dialogue {
            Some(Dialogue::Ajouter(ui)) => Some(ui.colle.clone()),
            _ => None,
        }
    }

    /// Crée la piste des cases tapées. `autre` : la fenêtre reste, prête pour la suivante.
    fn creer_piste(&mut self, autre: bool, window: &mut Window, cx: &mut Context<Self>) {
        let r = self.lire_ajout(cx).and_then(|(marque, d)| {
            let Some(Dialogue::Ajouter(ui)) = &self.dialogue else {
                return Err(String::new());
            };
            let l = ui.cases.lire(cx);
            imp::ouvrir_piste(&mut self.base, &l, marque, &d, maintenant())
                .map_err(|e| e.to_string())
        });
        match r {
            Err(e) => self.refuser(e),
            Ok(id) if autre => {
                self.toast = Some(format!(
                    "Piste créée : {}",
                    self.base.nom_personne(&self.base.pistes[&id].personne)
                ));
                if let Some(ui) = ouverte(self) {
                    ui.erreur = None;
                    ui.carte_lue = false;
                    ui.devine.clear();
                    let (cases, colle) = (ui.cases.clone(), ui.colle.clone());
                    cases.remplir(&Ligne::default(), window, cx);
                    cases.note.update(cx, |s, cx| s.set_value("", window, cx));
                    colle.update(cx, |s, cx| s.set_value("", window, cx));
                    cases.prenom.update(cx, |s, cx| s.focus(window, cx));
                }
            }
            Ok(id) => {
                self.dialogue = None;
                self.onglet = Onglet::Prospection;
                self.ouvrir_piste(&id, window, cx);
                self.toast = Some("Piste créée".into());
            }
        }
        cx.notify();
    }

    fn creer_depuis_contacts(&mut self, cx: &mut Context<Self>) {
        let r = self.lire_ajout(cx).and_then(|(marque, d)| {
            let Some(Dialogue::Ajouter(ui)) = &self.dialogue else {
                return Err(String::new());
            };
            let choix: Vec<String> = ui.choisis.iter().cloned().collect();
            imp::ouvrir_pour(&mut self.base, &choix, &marque, &d, maintenant())
                .map_err(|e| e.to_string())
        });
        match r {
            Err(e) => self.refuser(e),
            Ok((pistes, laissees)) => {
                self.dialogue = None;
                self.onglet = Onglet::Prospection;
                self.montrer(FiltrePistes::Toutes, cx);
                let mut m = match pistes.len() {
                    1 => "1 piste créée".to_owned(),
                    n => format!("{n} pistes créées"),
                };
                if laissees > 0 {
                    m += &format!(", {laissees} laissées de côté");
                }
                self.toast = Some(m);
            }
        }
        cx.notify();
    }

    fn refuser(&mut self, e: String) {
        if let Some(ui) = ouverte(self) {
            ui.erreur = Some(e);
        }
    }

    /// La marque et le départ choisis dans la fenêtre.
    fn lire_ajout(&self, cx: &Context<Self>) -> Result<(String, Depart), String> {
        let Some(Dialogue::Ajouter(ui)) = &self.dialogue else {
            return Err(String::new());
        };
        let marque = ui.marque.clone().ok_or("Choisissez la marque.")?;
        let date = ui.echeance.read(cx).value().trim().to_owned();
        let echeance = crate::dates::lire(&date, &self.aujourdhui);
        if echeance.is_none() && !date.is_empty() {
            return Err("Date illisible : JJ/MM ou JJ/MM/AAAA.".into());
        }
        let source = match ui.moyen {
            Moyen::LinkedIn => "LinkedIn",
            Moyen::Contacts => "Contact déjà connu",
            Moyen::Carte => ui.source.unwrap_or("Carte de visite"),
            _ => ui.source.unwrap_or_default(),
        };
        let note = match ui.moyen {
            Moyen::Contacts => String::new(),
            _ => ui.cases.note.read(cx).value().trim().to_owned(),
        };
        let depart = Depart {
            statut: ui.statut,
            action: ui.action.read(cx).value().trim().to_owned(),
            echeance,
            source: source.to_owned(),
            note,
        };
        Ok((marque, depart))
    }
}

impl Cases {
    fn remplir(&self, l: &Ligne, window: &mut Window, cx: &mut gpui_kit::App) {
        for (case, v) in [
            (&self.prenom, rules::prenom(&l.prenom)),
            (&self.nom, rules::nom(&l.nom)),
            (&self.societe, l.societe.clone()),
            (&self.poste, l.poste.clone()),
            (&self.telephone, l.telephone.clone()),
            (&self.email, l.email.clone()),
            (&self.linkedin, l.linkedin.clone()),
        ] {
            case.update(cx, |s, cx| s.set_value(v, window, cx));
        }
    }

    fn lire(&self, cx: &gpui_kit::App) -> Ligne {
        let v = |e: &Entity<InputState>| e.read(cx).value().trim().to_owned();
        Ligne {
            prenom: v(&self.prenom),
            nom: v(&self.nom),
            societe: v(&self.societe),
            poste: v(&self.poste),
            telephone: v(&self.telephone),
            email: v(&self.email),
            linkedin: v(&self.linkedin),
            ..Default::default()
        }
    }
}

fn ouverte(this: &mut ReelinApp) -> Option<&mut AjouterUi> {
    match &mut this.dialogue {
        Some(Dialogue::Ajouter(ui)) => Some(ui),
        _ => None,
    }
}

/// Change l'étape de départ ; l'action et la date proposées suivent, sauf si elles ont été
/// écrites.
fn etape(this: &mut ReelinApp, s: Statut, window: &mut Window, cx: &mut Context<ReelinApp>) {
    let jour = this.aujourdhui.clone();
    let propose = |s: Statut| {
        let action = ETAPES
            .iter()
            .find(|e| e.0 == s)
            .map_or("", |e| e.2)
            .to_owned();
        let n = if s == Statut::AInviter { 0 } else { 7 };
        (action, date_fr(&rules::dans(&jour, n)))
    };
    let Some(ui) = ouverte(this) else { return };
    let (avant, apres) = (propose(ui.statut), propose(s));
    ui.statut = s;
    for (case, avant, apres) in [
        (&ui.action, avant.0, apres.0),
        (&ui.echeance, avant.1, apres.1),
    ] {
        if case.read(cx).value() == avant.as_str() {
            case.update(cx, |st, cx| st.set_value(apres, window, cx));
        }
    }
}

// ------------------------------------------------------------------ carte de visite

fn choisir_carte(window: &mut Window, cx: &mut Context<ReelinApp>) {
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Lire".into()),
    });
    cx.spawn_in(window, async move |this, cx| {
        if let Ok(Ok(Some(paths))) = rx.await
            && let Some(p) = paths.into_iter().next()
        {
            let _ = this.update_in(cx, |this, window, cx| ouvrir_carte(this, &p, window, cx));
        }
    })
    .detach();
}

/// Un fichier .vcf : une personne remplit les cases, plusieurs passent par la relecture.
pub fn ouvrir_carte(
    this: &mut ReelinApp,
    chemin: &std::path::Path,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) {
    let lu = crate::import::lire_carte(chemin);
    let ReelinApp { dialogue, base, .. } = this;
    let Some(Dialogue::Ajouter(ui)) = dialogue else {
        return;
    };
    ui.erreur = None;
    match lu {
        Err(e) => ui.erreur = Some(e),
        Ok(v) if v.len() == 1 => {
            ui.carte_lue = true;
            ui.cases.remplir(&v[0], window, cx);
        }
        Ok(v) => {
            let nom = chemin.file_name().unwrap_or_default().to_string_lossy();
            ui.import.relire_lignes(&nom, v, base, Origine::Import);
        }
    }
    cx.notify();
}

// ------------------------------------------------------------------ dessin

pub fn corps(
    app: &ReelinApp,
    ui: &AjouterUi,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> (&'static str, Div, f32) {
    // Lu, trié : la relecture prend toute la fenêtre.
    if ui.import.a_relire() {
        return importer::corps(app, &ui.import, t, cx);
    }
    let mut onglets = div()
        .flex()
        .gap(px(2.))
        .border_b_1()
        .border_color(t.line)
        .pb(px(8.));
    let ia = super::trouver::empeche(app, cx).is_none();
    for m in Moyen::TOUS {
        let on = ui.moyen == m;
        onglets = onglets.child(clic(
            div()
                .id(SharedString::from(format!("aj-{m:?}")))
                .flex()
                .flex_none()
                .items_center()
                .h(px(28.))
                .px(px(9.))
                .rounded(RADIUS_MD)
                .text_size(TEXT_SM)
                .text_color(if on { t.accent_text } else { t.text_muted })
                .when(on, |d| d.bg(t.accent_soft).font_weight(W_MEDIUM))
                .when(!on, |d| d.hover(|h| h.bg(t.surface_hover)))
                .when(m == Moyen::Ia && !ia, |d| d.opacity(0.6))
                .child(m.libelle()),
            cx,
            move |this, _, _| {
                this.calendrier = None;
                if let Some(ui) = ouverte(this) {
                    ui.moyen = m;
                    ui.erreur = None;
                }
            },
        ));
    }
    let page = match ui.moyen {
        Moyen::Ia => objectifs::recherche(app, &ui.recherche, t, cx),
        Moyen::Main => fiche(app, ui, t, cx),
        Moyen::LinkedIn => linkedin(app, ui, t, cx),
        Moyen::Contacts => contacts(app, ui, t, cx),
        Moyen::Carte => carte(app, ui, t, cx),
        Moyen::Tableau => importer::corps(app, &ui.import, t, cx).1,
    };
    (
        "Ajouter des prospects",
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(onglets)
            .child(page),
        720.,
    )
}

fn case(t: &Tokens, titre: &str, verifier: bool, el: impl IntoElement) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(16.))
                .child(kit::label(t, titre.to_owned()))
                .when(verifier, |d| {
                    d.child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.warning_text)
                            .child("à vérifier"),
                    )
                }),
        )
        .child(el)
}

fn paire(a: Div, b: Div) -> Div {
    div().flex().gap(px(12.)).child(a).child(b)
}

fn personne(ui: &AjouterUi, t: &Tokens) -> Div {
    let c = &ui.cases;
    let doute = |ch: Champ| ui.moyen == Moyen::LinkedIn && ui.devine.contains(&ch);
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(paire(
            case(t, "Prénom", false, Input::new(&c.prenom)),
            case(t, "NOM", doute(Champ::Nom), Input::new(&c.nom)),
        ))
        .child(paire(
            case(t, "Société", doute(Champ::Societe), Input::new(&c.societe)),
            case(t, "Poste", doute(Champ::Poste), Input::new(&c.poste)),
        ))
        .child(paire(
            case(t, "Téléphone", false, Input::new(&c.telephone)),
            case(t, "E-mail", false, Input::new(&c.email)),
        ))
}

/// La société est déjà suivie par quelqu'un : on le dit avant de créer.
fn deja_suivie(
    app: &ReelinApp,
    ui: &AjouterUi,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Option<Div> {
    let nom = ui.cases.societe.read(cx).value().trim().to_owned();
    if nom.is_empty() {
        return None;
    }
    let piste = app.base.piste_de_societe(&nom)?;
    let (id, par) = (piste.id.clone(), piste.responsable.clone());
    let avec = app.base.nom_personne(&piste.personne);
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(8.))
            .rounded(RADIUS_MD)
            .bg(t.accent_soft)
            .text_size(TEXT_SM)
            .child(
                div()
                    .flex_1()
                    .child(format!("{nom} est déjà suivie par {par}, avec {avec}.")),
            )
            .child(clic(
                ui::button("aj-voir", t, BtnKind::Ghost, true).child("Voir la piste"),
                cx,
                move |this, window, cx| {
                    this.dialogue = None;
                    this.onglet = Onglet::Prospection;
                    this.ouvrir_piste(&id, window, cx);
                },
            )),
    )
}

fn sources(ui: &AjouterUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let mut d = div().flex().flex_wrap().gap(px(4.));
    for s in SOURCES {
        let on = ui.source == Some(s);
        d = d.child(clic(
            kit::pastille(format!("aj-o-{s}"), t, on, s),
            cx,
            move |this, window, cx| {
                if let Some(ui) = ouverte(this) {
                    ui.source = (!on).then_some(s);
                }
                // On s'est déjà parlé : la piste ne commence pas par une invitation.
                if !on && matches!(s, "Rendez-vous" | "Appel reçu") {
                    etape(this, Statut::EnDiscussion, window, cx);
                }
            },
        ));
    }
    d
}

/// Où en est la personne, la suite prévue, la marque : commun à toutes les entrées.
fn depart(app: &ReelinApp, ui: &AjouterUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let mut etapes = div().flex().flex_wrap().gap(px(4.));
    for (s, nom, _) in ETAPES {
        etapes = etapes.child(clic(
            kit::pastille(format!("aj-e-{s:?}"), t, ui.statut == s, nom),
            cx,
            move |this, window, cx| etape(this, s, window, cx),
        ));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .pt(px(12.))
        .border_t_1()
        .border_color(t.line)
        .child(case(t, "Où en êtes-vous ?", false, etapes))
        .child(
            div()
                .flex()
                .gap(px(12.))
                .child(case(t, "À faire ensuite", false, Input::new(&ui.action)))
                .child(
                    case(
                        t,
                        "Pour le",
                        false,
                        crate::dates::case(app, "aj-date", &ui.echeance, t, cx),
                    )
                    .flex_none(),
                ),
        )
        .child(case(
            t,
            "Marque",
            false,
            super::dialogues::choix_marque(app, t, ui.marque.clone(), cx),
        ))
}

pub fn choisir_marque(this: &mut ReelinApp, id: &str) {
    if let Some(ui) = ouverte(this) {
        ui.marque = Some(id.to_owned());
    }
}

fn pied(
    ui: &AjouterUi,
    t: &Tokens,
    action: &str,
    pret: bool,
    autre: bool,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let contacts = ui.moyen == Moyen::Contacts;
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .when_some(ui.erreur.clone(), |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_1())
                .child(clic(
                    crate::app::bouton("dlg-annuler", t, BtnKind::Ghost, "Annuler"),
                    cx,
                    |this, _, _| this.dialogue = None,
                ))
                .when(autre, |d| {
                    d.child(clic(
                        crate::app::bouton(
                            "aj-autre",
                            t,
                            BtnKind::Default,
                            "Créer et ajouter une autre",
                        ),
                        cx,
                        |this, window, cx| this.creer_piste(true, window, cx),
                    ))
                })
                .child(
                    clic(
                        crate::app::bouton("dlg-ok", t, BtnKind::Primary, action),
                        cx,
                        move |this, window, cx| match (pret, contacts) {
                            (false, _) => {}
                            (_, true) => this.creer_depuis_contacts(cx),
                            _ => this.creer_piste(false, window, cx),
                        },
                    )
                    .when(!pret, |b| b.opacity(0.5)),
                ),
        )
}

fn formulaire(app: &ReelinApp, ui: &AjouterUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(personne(ui, t))
        .children(deja_suivie(app, ui, t, cx))
        .child(case(
            t,
            "Ce qu'il faut retenir",
            false,
            Textarea::new(&ui.cases.note),
        ))
        .child(depart(app, ui, t, cx))
        .child(pied(ui, t, "Créer la piste", true, true, cx))
}

fn fiche(app: &ReelinApp, ui: &AjouterUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(case(
            t,
            "D'où vient ce prospect ?",
            false,
            sources(ui, t, cx),
        ))
        .child(formulaire(app, ui, t, cx))
}

fn linkedin(app: &ReelinApp, ui: &AjouterUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let colle = !ui.colle.read(cx).value().trim().is_empty();
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            case(
                t,
                "Lien du profil, ou texte copié depuis la page",
                false,
                Textarea::new(&ui.colle),
            )
            .child(kit::faint(
                t,
                "Reelin ne va pas sur LinkedIn : seul ce que vous collez est lu.",
            )),
        )
        .when(colle, |d| {
            d.child(case(t, "Profil", false, Input::new(&ui.cases.linkedin)))
                .child(formulaire(app, ui, t, cx))
        })
        .when(!colle, |d| {
            d.child(pied(ui, t, "Créer la piste", false, false, cx))
        })
}

fn carte(app: &ReelinApp, ui: &AjouterUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .p(px(16.))
                .rounded(RADIUS_LG)
                .border_1()
                .border_color(t.line_strong)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(W_MEDIUM).child("Une fiche contact (.vcf)"))
                        .child(kit::faint(
                            t,
                            "Celle qu'un téléphone partage, reçue par e-mail ou enregistrée. Une ou plusieurs personnes.",
                        )),
                )
                .child(clic(
                    crate::app::bouton(
                        "aj-carte",
                        t,
                        if ui.carte_lue {
                            BtnKind::Default
                        } else {
                            BtnKind::Primary
                        },
                        if ui.carte_lue {
                            "Changer de fichier"
                        } else {
                            "Choisir"
                        },
                    ),
                    cx,
                    |_, window, cx| choisir_carte(window, cx),
                )),
        )
        .map(|d| {
            if ui.carte_lue {
                d.child(case(
                    t,
                    "D'où vient ce prospect ?",
                    false,
                    sources(ui, t, cx),
                ))
                .child(formulaire(app, ui, t, cx))
            } else {
                d.child(pied(ui, t, "Créer la piste", false, false, cx))
            }
        })
}

/// Contacts montrés d'un coup ; au-delà, la recherche précise.
const MONTRES: usize = 80;

fn contacts(app: &ReelinApp, ui: &AjouterUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let q = fold(&ui.filtre.read(cx).value());
    let ouvertes: BTreeSet<&str> = app
        .base
        .pistes
        .values()
        .filter(|l| l.statut.ouverte())
        .map(|l| l.personne.as_str())
        .collect();
    // Ceux qu'on peut ajouter d'abord, puis ceux déjà suivis, enfin les refus.
    let mut v: Vec<(u8, String, String, String, bool)> = app
        .base
        .personnes
        .values()
        .filter_map(|p| {
            let societe = p.societe.as_ref().and_then(|s| app.base.societes.get(s));
            let nom_societe = societe.map(|s| s.nom.clone()).unwrap_or_default();
            let sous = [p.poste.as_str(), nom_societe.as_str()]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            let texte = fold(&format!("{} {sous}", p.nom_complet()));
            if !q.split_whitespace().all(|m| texte.contains(m)) {
                return None;
            }
            let rang = match p.opposee {
                Some(_) => 2,
                None => u8::from(ouvertes.contains(p.id.as_str())),
            };
            let client = societe.is_some_and(|s| s.client);
            Some((rang, p.nom_complet(), p.id.clone(), sous, client))
        })
        .collect();
    v.sort();
    let n = v.len();
    let mut liste = div()
        .id("aj-contacts")
        .h(px(260.))
        .overflow_y_scroll()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .flex()
        .flex_col();
    for (rang, nom, id, sous, client) in v.into_iter().take(MONTRES) {
        let on = ui.choisis.contains(&id);
        let ligne = div()
            .id(SharedString::from(format!("aj-c-{id}")))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(px(34.))
            .px(px(12.))
            .border_b_1()
            .border_color(t.line)
            .child(ui::icon(
                if on { "checkboxOn" } else { "checkbox" },
                16.,
                if on { t.accent_text } else { t.text_faint },
            ))
            .child(
                div()
                    .w(px(190.))
                    .flex_none()
                    .truncate()
                    .font_weight(W_MEDIUM)
                    .child(nom),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(sous),
            )
            .when(rang == 0 && client, |d| {
                d.child(ui::chip(t, Tone::Neutral, "Client", false))
            })
            .when(rang == 1, |d| {
                d.child(ui::chip(t, Tone::Neutral, "Piste déjà ouverte", false))
            })
            .when(rang == 2, |d| {
                d.child(ui::chip(t, Tone::Danger, "Ne plus contacter", false))
            });
        liste = if rang == 0 {
            liste.child(clic(
                ligne.hover(|h| h.bg(t.surface_hover)),
                cx,
                move |this, _, _| {
                    if let Some(ui) = ouverte(this)
                        && !ui.choisis.remove(&id)
                    {
                        ui.choisis.insert(id.clone());
                    }
                },
            ))
        } else {
            liste.child(ligne.opacity(0.55))
        };
    }
    if n == 0 {
        liste = liste.child(
            div()
                .p(px(16.))
                .child(kit::faint(t, "Aucun contact à ce nom.")),
        );
    }
    if n > MONTRES {
        liste = liste.child(div().px(px(12.)).py(px(8.)).child(kit::faint(
            t,
            format!("et {} autres : précisez la recherche", n - MONTRES),
        )));
    }
    let k = ui.choisis.len();
    let action = match k {
        0 => "Créer les pistes".to_owned(),
        1 => "Créer 1 piste".to_owned(),
        k => format!("Créer {k} pistes"),
    };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().w(px(260.)).child(Input::new(&ui.filtre)))
                .child(div().flex_1())
                .child(kit::faint(
                    t,
                    match k {
                        0 => "Contacts sans piste ouverte d'abord".to_owned(),
                        1 => "1 choisi".to_owned(),
                        k => format!("{k} choisis"),
                    },
                )),
        )
        .child(liste)
        .child(depart(app, ui, t, cx))
        .child(pied(ui, t, &action, k > 0, false, cx))
}
