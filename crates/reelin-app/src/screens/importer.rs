//! L'import d'un tableau de prospection ou d'un bloc collé (L-18), une page d'« Ajouter des
//! prospects » : le fichier est lu sur le
//! poste, trié en groupes, relu, puis entre d'un coup ; un import se défait en entier.

use crate::app::{Dialogue, ReelinApp, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, PathPromptOptions, SharedString, Window, div, px,
};
use reelin_core::Origine;
use reelin_core::importation::{
    self as imp, Avec, Bilan, Champ, Choix, Correspondances, Etat, Feuille, Lecture, Membre, Plan,
    Traduit,
};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM};

/// Les lignes montrées dans la liste.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Groupe {
    Pretes,
    ATrancher,
    ACompleter,
    Connues,
    Ecartees,
}

/// L'import ouvert.
pub struct ImportUi {
    texte: Entity<TextareaState>,
    fichier: String,
    feuilles: Vec<Feuille>,
    feuille: usize,
    lecture: Option<Lecture>,
    plan: Option<Plan>,
    groupe: Groupe,
    /// Le tableau des colonnes déplié, et celle dont on choisit le champ.
    colonnes: bool,
    colonne: Option<usize>,
    en_cours: bool,
    bilan: Option<Bilan>,
    erreur: Option<String>,
}

impl ReelinApp {
    /// L'équipe : les membres de l'organisation, sinon ceux que citent les pistes.
    /// Les administrateurs de l'organisation, par identifiant.
    pub fn admins(&self, cx: &gpui_kit::App) -> Vec<String> {
        self.session(cx)
            .and_then(|s| s.org.as_ref()?.state.as_ref())
            .map(|st| {
                st.members
                    .iter()
                    .filter(|m| cleis_core::org::is_admin_role(&m.role))
                    .map(|m| m.id.to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn equipe(&self, cx: &gpui_kit::App) -> Vec<Membre> {
        let membres = self.cleis.as_ref().and_then(|c| match &c.read(cx).phase {
            reelin_socle::app::Phase::Main(s) if self.lieu == crate::entreprise::Lieu::Reel => {
                s.org.as_ref()?.state.as_ref().map(|st| st.members.clone())
            }
            _ => None,
        });
        let mut v: Vec<Membre> = match membres {
            Some(m) => {
                let prenom = |nom: &str| nom.split_whitespace().next().unwrap_or(nom).to_owned();
                m.iter()
                    .filter(|x| !x.revoked && !x.name.trim().is_empty())
                    .map(|x| {
                        let court = prenom(&x.name);
                        let memes = m.iter().filter(|y| prenom(&y.name) == court).count();
                        Membre {
                            // Deux mêmes prénoms : le nom entier les distingue.
                            nom: if memes > 1 { x.name.clone() } else { court },
                            id: Some(x.id.to_string()),
                        }
                    })
                    .collect()
            }
            None => {
                let mut noms: Vec<String> = self
                    .base
                    .pistes
                    .values()
                    .map(|l| l.responsable.clone())
                    .filter(|n| !n.is_empty())
                    .collect();
                noms.sort();
                noms.dedup();
                noms.into_iter()
                    .map(|nom| Membre { nom, id: None })
                    .collect()
            }
        };
        if !v
            .iter()
            .any(|m| self.base.qui().est(&m.nom, m.id.as_deref()))
        {
            v.push(Membre {
                nom: self.base.moi.clone(),
                id: self.base.moi_id.clone(),
            });
        }
        v.sort_by(|a, b| a.nom.cmp(&b.nom));
        v
    }
}

/// L'import ouvert et la base, ensemble (le plan se recalcule contre la base).
fn avec(this: &mut ReelinApp, f: impl FnOnce(&mut ImportUi, &reelin_core::Base)) {
    let ReelinApp { dialogue, base, .. } = this;
    if let Some(Dialogue::Ajouter(ui)) = dialogue {
        f(&mut ui.import, base);
    }
}

fn avec_plan(this: &mut ReelinApp, f: impl FnOnce(&mut Plan, &reelin_core::Base)) {
    avec(this, |ui, base| {
        if let Some(p) = &mut ui.plan {
            f(p, base);
        }
    });
}

impl ImportUi {
    pub fn neuf(window: &mut Window, cx: &mut Context<ReelinApp>) -> Self {
        ImportUi {
            texte: cx.new(|cx| TextareaState::new(window, cx).auto_grow(6, 10)),
            fichier: String::new(),
            feuilles: vec![],
            feuille: 0,
            lecture: None,
            plan: None,
            groupe: Groupe::Pretes,
            colonnes: false,
            colonne: None,
            en_cours: false,
            bilan: None,
            erreur: None,
        }
    }

    /// Des personnes sont lues, ou l'import est fait.
    pub fn a_relire(&self) -> bool {
        self.bilan.is_some() || self.plan.as_ref().is_some_and(|p| !p.lignes.is_empty())
    }

    /// Prépare la relecture de personnes déjà lues (bloc collé, fiches contact).
    pub fn relire_lignes(
        &mut self,
        fichier: &str,
        lignes: Vec<imp::Ligne>,
        base: &reelin_core::Base,
        origine: Origine,
    ) {
        self.fichier = fichier.to_owned();
        self.erreur = None;
        let appris = base.correspondances.clone();
        self.plan = Some(Plan::nouveau(base, fichier, lignes, appris, origine));
        self.cadrer();
    }

    /// Relit la feuille choisie avec les correspondances connues.
    fn relire(&mut self, base: &reelin_core::Base, appris: Correspondances) {
        self.lecture = self
            .feuilles
            .get(self.feuille)
            .and_then(|f| imp::reconnaitre(f, &appris));
        self.plan = self.lecture.as_ref().map(|l| {
            let lignes = imp::lire(&self.feuilles[self.feuille], l);
            Plan::nouveau(base, &self.fichier, lignes, appris, Origine::Import)
        });
        self.erreur = match &self.plan {
            Some(p) if !p.lignes.is_empty() => None,
            _ => Some("Aucune personne reconnue dans cette feuille : il faut une ligne de titres avec au moins « Nom ».".into()),
        };
    }

    /// Montre le premier groupe où il y a quelque chose à faire.
    fn cadrer(&mut self) {
        if let Some(p) = &self.plan {
            let c = p.comptes();
            self.groupe = if c.manques > 0 {
                Groupe::ACompleter
            } else if c.a_trancher > 0 {
                Groupe::ATrancher
            } else {
                Groupe::Pretes
            };
        }
    }
}

pub fn choisir_fichier(cx: &mut Context<ReelinApp>) {
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Importer".into()),
    });
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(Some(paths))) = rx.await
            && let Some(p) = paths.into_iter().next()
        {
            let _ = this.update(cx, |this, cx| ouvrir_fichier(this, p, cx));
        }
    })
    .detach();
}

/// Lit le fichier à côté de l'interface (un gros classeur prend une ou deux secondes).
pub fn ouvrir_fichier(
    this: &mut ReelinApp,
    chemin: std::path::PathBuf,
    cx: &mut Context<ReelinApp>,
) {
    let nom = chemin
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    avec(this, |ui, _| {
        ui.en_cours = true;
        ui.erreur = None;
        ui.fichier = nom;
    });
    cx.notify();
    let lecture = cx.background_spawn(async move { crate::import::lire_fichier(&chemin) });
    cx.spawn(async move |this, cx| {
        let lu = lecture.await;
        let _ = this.update(cx, |this, cx| {
            avec(this, |ui, base| {
                ui.en_cours = false;
                match lu {
                    Ok(f) => {
                        let appris = base.correspondances.clone();
                        ui.feuille = imp::meilleure_feuille(&f, &appris).unwrap_or(0);
                        ui.feuilles = f;
                        ui.relire(base, appris);
                        ui.cadrer();
                    }
                    Err(e) => ui.erreur = Some(format!("Fichier illisible : {e}")),
                }
            });
            cx.notify();
        });
    })
    .detach();
}

fn lire_colle(this: &mut ReelinApp, cx: &mut Context<ReelinApp>) {
    avec(this, |ui, base| {
        let lignes = crate::import::lire_bloc(&ui.texte.read(cx).value());
        if lignes.is_empty() {
            ui.erreur = Some("Aucune personne reconnue dans ce bloc.".into());
            return;
        }
        ui.relire_lignes("Bloc collé", lignes, base, Origine::Ia);
    });
}

fn importer(this: &mut ReelinApp, cx: &mut Context<ReelinApp>) {
    let equipe = this.equipe(cx);
    let jour = this.aujourdhui.clone();
    let ReelinApp { dialogue, base, .. } = this;
    let Some(Dialogue::Ajouter(ui)) = dialogue else {
        return;
    };
    let ui = &mut ui.import;
    let Some(plan) = &ui.plan else { return };
    match imp::appliquer(base, plan, &equipe, &jour, maintenant()) {
        Ok(b) => ui.bilan = Some(b),
        Err(e) => ui.erreur = Some(e.to_string()),
    }
}

/// Défait un import (depuis son bilan ou les Réglages).
pub fn annuler(this: &mut ReelinApp, lot: &str) {
    this.toast = Some(match imp::annuler(&mut this.base, lot, maintenant()) {
        Ok((n, 0)) => format!("Import annulé : {n} pistes retirées"),
        Ok((n, g)) => {
            format!("Import annulé : {n} pistes retirées, {g} gardées (travaillées depuis)")
        }
        Err(e) => e.to_string(),
    });
    this.fermer_piste_disparue();
}

// ------------------------------------------------------------------ dessin

pub fn corps(
    app: &ReelinApp,
    ui: &ImportUi,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> (&'static str, Div, f32) {
    match (&ui.bilan, &ui.plan) {
        (Some(b), _) => ("Import terminé", bilan(app, b, t, cx), 480.),
        (None, Some(p)) if !p.lignes.is_empty() => {
            ("Importer des contacts", relecture(app, ui, p, t, cx), 900.)
        }
        _ => ("Importer des contacts", source(app, ui, t, cx), 560.),
    }
}

fn erreur(t: &Tokens, e: &Option<String>) -> Option<Div> {
    e.clone()
        .map(|e| div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
}

/// Première étape : un fichier, ou un bloc collé.
fn source(app: &ReelinApp, ui: &ImportUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .when(app.lieu == crate::entreprise::Lieu::Essai, |d| {
            d.child(super::reglages_ia::bac_a_sable(
                t,
                "Bac à sable : n'y importez pas de vraies personnes, son mot de passe est connu.",
            ))
        })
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
                        .flex()
                        .flex_col()
                        .child(div().font_weight(W_MEDIUM).child("Un tableau Excel ou CSV"))
                        .child(kit::faint(
                            t,
                            "Colonnes, statuts et doublons reconnus sur ce poste. Rien n'entre avant votre relecture.",
                        )),
                )
                .child(clic(
                    crate::app::bouton(
                        "imp-fichier",
                        t,
                        BtnKind::Primary,
                        if ui.en_cours { "Lecture…" } else { "Choisir" },
                    ),
                    cx,
                    |_, _, cx| choisir_fichier(cx),
                )),
        )
        .children(erreur(t, &ui.erreur))
        .when(ui.feuilles.len() > 1, |d| d.child(feuilles(ui, t, cx)))
        .child(
            div()
                .id("imp-aide")
                .tooltip(ui::tip(
                    "Une ligne par personne : Prénom NOM | Poste | Société | lien LinkedIn | note. Un tableau JSON est lu aussi.",
                ))
                .child(kit::label(t, "Ou un bloc préparé par une IA")),
        )
        .child(Textarea::new(&ui.texte))
        .child(div().flex().justify_end().child(clic(
            crate::app::bouton("imp-lire", t, BtnKind::Default, "Lire le bloc"),
            cx,
            |this, _, cx| lire_colle(this, cx),
        )))
}

/// Une pastille à choisir.
/// Les feuilles du classeur ; celle qui contient le plus de personnes est proposée.
fn feuilles(ui: &ImportUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let mut d = div().flex().flex_wrap().items_center().gap(px(4.));
    for (i, f) in ui.feuilles.iter().enumerate() {
        d = d.child(clic(
            kit::pastille(format!("imp-f-{i}"), t, i == ui.feuille, f.nom.clone()),
            cx,
            move |this, _, _| {
                avec(this, |ui, base| {
                    let appris = match ui.plan.take() {
                        Some(p) => p.appris,
                        None => base.correspondances.clone(),
                    };
                    ui.feuille = i;
                    ui.colonne = None;
                    ui.relire(base, appris);
                    ui.cadrer();
                });
            },
        ));
    }
    d
}

fn relecture(
    app: &ReelinApp,
    ui: &ImportUi,
    plan: &Plan,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let c = plan.comptes();
    let mut d = div().flex().flex_col().gap(px(12.)).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().font_weight(W_MEDIUM).child(ui.fichier.clone()))
            .child(kit::faint(
                t,
                format!("{} personnes lues", plan.lignes.len()),
            ))
            .child(div().flex_1())
            .when_some(ui.lecture.as_ref(), |d, l| {
                let lues = l.champs.iter().filter(|c| **c != Champ::Ignorer).count();
                let texte = match l.inconnus.len() {
                    0 => format!("{lues} colonnes reconnues"),
                    n => format!("{lues} colonnes reconnues, {n} laissées"),
                };
                d.child(
                    clic(
                        crate::app::bouton("imp-colonnes", t, BtnKind::Ghost, &texte),
                        cx,
                        |this, _, _| avec(this, |ui, _| ui.colonnes = !ui.colonnes),
                    )
                    .tooltip(ui::tip("Voir ou corriger ce que contient chaque colonne")),
                )
            }),
    );
    if ui.feuilles.len() > 1 {
        d = d.child(feuilles(ui, t, cx));
    }
    if let Some(l) = ui.lecture.as_ref().filter(|_| ui.colonnes) {
        d = d.child(colonnes(ui, l, t, cx));
    }
    let (statuts, marques) = plan.questions(&app.base);
    if !(statuts.is_empty() && marques.is_empty()) {
        d = d.child(questions(app, &statuts, &marques, t, cx));
    }
    let retires = plan.lignes.iter().filter(|l| l.lien_retire).count();
    if retires > 0 {
        d = d.child(kit::faint(
            t,
            format!("{retires} profils LinkedIn étaient collés sur la mauvaise personne : retirés, fiches à vérifier après l'import"),
        ));
    }
    let mut groupes = div().flex().items_center().gap(px(4.));
    for (g, nom, n) in [
        (Groupe::Pretes, "Prêtes", c.pretes),
        (Groupe::ATrancher, "À trancher", c.a_trancher),
        (Groupe::ACompleter, "À compléter", c.manques),
        (Groupe::Connues, "Déjà connues", c.doublons),
        (Groupe::Ecartees, "Écartées", c.refusees + c.ecartees),
    ] {
        if n == 0 && g != Groupe::Pretes && g != ui.groupe {
            continue;
        }
        groupes = groupes.child(clic(
            kit::pastille(
                format!("imp-g-{g:?}"),
                t,
                g == ui.groupe,
                format!("{nom} · {n}"),
            ),
            cx,
            move |this, _, _| avec(this, |ui, _| ui.groupe = g),
        ));
    }
    groupes = groupes.child(div().flex_1());
    if ui.groupe == Groupe::ATrancher && c.a_trancher > 1 {
        for (id, texte, choix) in [
            ("imp-tous-memes", "Toutes déjà connues", Choix::Meme),
            ("imp-tous-neufs", "Toutes nouvelles", Choix::Nouvelle),
        ] {
            groupes = groupes.child(clic(
                crate::app::bouton(id, t, BtnKind::Ghost, texte),
                cx,
                move |this, _, _| avec_plan(this, |p, base| p.trancher_tout(base, choix)),
            ));
        }
    }
    let attente = c.a_trancher + c.manques;
    let action = match (c.pretes, c.doublons) {
        (0, 0) => "Rien à importer".to_owned(),
        (0, n) => format!("Compléter {n} fiches"),
        (n, _) => format!("Importer {n} personnes"),
    };
    let prete = c.pretes + c.doublons > 0;
    d.child(groupes)
        .child(lignes(ui.groupe, plan, t, cx))
        .children(erreur(t, &ui.erreur))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .when(attente > 0, |d| {
                    d.child(kit::faint(
                        t,
                        format!(
                            "{attente} lignes resteront dehors tant qu'elles ne sont pas réglées"
                        ),
                    ))
                })
                .child(div().flex_1())
                .child(clic(
                    crate::app::bouton("imp-annuler", t, BtnKind::Ghost, "Annuler"),
                    cx,
                    |this, _, _| this.dialogue = None,
                ))
                .child(
                    clic(
                        crate::app::bouton("imp-ok", t, BtnKind::Primary, &action),
                        cx,
                        move |this, _, cx| {
                            if prete {
                                importer(this, cx);
                            }
                        },
                    )
                    .when(!prete, |b| b.opacity(0.5))
                    .tooltip(ui::tip(
                        "L'import entier pourra être annulé, ici ou dans Réglages › Prospection",
                    )),
                ),
        )
}

/// Ce que contient chaque colonne, à corriger d'un clic ; le choix est retenu.
fn colonnes(ui: &ImportUi, l: &Lecture, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let mut d = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(12.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface);
    let mut titres = div().flex().flex_wrap().gap(px(4.));
    for (i, titre) in l.titres.iter().enumerate().filter(|(_, x)| !x.is_empty()) {
        let champ = l.champs[i];
        titres = titres.child(clic(
            kit::pastille(
                format!("imp-c-{i}"),
                t,
                ui.colonne == Some(i),
                format!("{titre} → {}", champ.libelle()),
            )
            .when(champ == Champ::Ignorer, |d| d.text_color(t.text_faint)),
            cx,
            move |this, _, _| {
                avec(this, |ui, _| {
                    ui.colonne = (ui.colonne != Some(i)).then_some(i);
                });
            },
        ));
    }
    d = d.child(titres);
    if let Some(i) = ui.colonne {
        let mut choix = div()
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .pt(px(8.))
            .border_t_1()
            .border_color(t.line)
            .child(kit::faint(t, format!("« {} » contient :", l.titres[i])));
        for champ in Champ::TOUS {
            choix = choix.child(clic(
                kit::pastille(
                    format!("imp-ch-{champ:?}"),
                    t,
                    l.champs[i] == champ,
                    champ.libelle(),
                ),
                cx,
                move |this, _, _| {
                    avec(this, |ui, base| {
                        let (Some(plan), Some(l)) = (ui.plan.take(), &ui.lecture) else {
                            return;
                        };
                        let mut appris = plan.appris;
                        imp::apprendre_colonne(&mut appris, &l.titres[i], champ);
                        ui.colonne = None;
                        ui.relire(base, appris);
                    });
                },
            ));
        }
        d = d.child(choix);
    }
    d
}

/// Une question par valeur inconnue du fichier, jamais une par ligne.
fn questions(
    app: &ReelinApp,
    statuts: &[(String, usize)],
    marques: &[(String, usize)],
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let ligne = |titre: String, choix: Vec<AnyElement>| {
        div()
            .flex()
            .items_start()
            .gap(px(10.))
            .child(
                div()
                    .w(px(220.))
                    .flex_none()
                    .pt(px(3.))
                    .text_size(TEXT_SM)
                    .child(titre),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(choix),
            )
    };
    let mut d = div()
        .id("imp-questions")
        .max_h(px(190.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(12.))
        .rounded(RADIUS_LG)
        .bg(t.warning_bg);
    for (k, (texte, n)) in marques.iter().enumerate() {
        let titre = if texte.is_empty() {
            format!("{n} lignes sans marque")
        } else {
            format!("Marque « {texte} » ({n})")
        };
        let choix = app
            .base
            .marques
            .values()
            .map(|m| {
                let (id, texte) = (m.id.clone(), texte.clone());
                clic(
                    kit::pastille(format!("imp-m-{k}-{}", m.id), t, false, m.nom.clone()),
                    cx,
                    move |this, _, _| {
                        avec_plan(this, |p, base| p.apprendre_marque(base, &texte, &id));
                        avec(this, |ui, _| ui.cadrer());
                    },
                )
                .into_any_element()
            })
            .collect();
        d = d.child(ligne(titre, choix));
    }
    for (k, (texte, n)) in statuts.iter().enumerate() {
        let choix = Traduit::TOUS
            .into_iter()
            .map(|s| {
                let texte = texte.clone();
                clic(
                    kit::pastille(format!("imp-s-{k}-{s:?}"), t, false, s.libelle()),
                    cx,
                    move |this, _, _| {
                        avec_plan(this, |p, base| p.apprendre_statut(base, &texte, s));
                        avec(this, |ui, _| ui.cadrer());
                    },
                )
                .into_any_element()
            })
            .collect();
        d = d.child(ligne(format!("Statut « {texte} » ({n})"), choix));
    }
    div().child(d)
}

fn dans(groupe: Groupe, e: &Etat, c: Choix) -> bool {
    let ecartee = c == Choix::Ecarter;
    match groupe {
        Groupe::Ecartees => ecartee || matches!(e, Etat::Refusee(_)),
        _ if ecartee => false,
        Groupe::Pretes => matches!(e, Etat::Prete),
        Groupe::ATrancher => matches!(e, Etat::Peut(_)),
        Groupe::ACompleter => matches!(e, Etat::Manque(_)),
        Groupe::Connues => matches!(e, Etat::Doublon(_)),
    }
}

/// Les lignes du groupe choisi ; seules celles à l'écran sont dessinées.
fn lignes(groupe: Groupe, plan: &Plan, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let ids: std::rc::Rc<Vec<usize>> = std::rc::Rc::new(
        (0..plan.lignes.len())
            .filter(|i| dans(groupe, &plan.etats[*i], plan.choix[*i]))
            .collect(),
    );
    let cadre = div()
        .h(px(300.))
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .overflow_hidden()
        .flex()
        .flex_col();
    if ids.is_empty() {
        return cadre
            .items_center()
            .justify_center()
            .child(kit::faint(t, "Rien dans ce groupe."));
    }
    cadre.child(
        gpui_kit::uniform_list(
            "imp-lignes",
            ids.len(),
            cx.processor(
                move |this: &mut ReelinApp, vus: std::ops::Range<usize>, _, cx| {
                    let Some(t) = this.cleis.as_ref().map(|c| c.read(cx).tokens(cx).clone()) else {
                        return vec![];
                    };
                    let Some(Dialogue::Ajouter(ui)) = &this.dialogue else {
                        return vec![];
                    };
                    let Some(plan) = &ui.import.plan else {
                        return vec![];
                    };
                    vus.filter_map(|k| ids.get(k))
                        .filter(|i| **i < plan.lignes.len())
                        .map(|i| ligne(&this.base, plan, *i, &t, cx).into_any_element())
                        .collect()
                },
            ),
        )
        .flex_1(),
    )
}

fn ligne(
    base: &reelin_core::Base,
    plan: &Plan,
    i: usize,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let l = &plan.lignes[i];
    let etat = &plan.etats[i];
    let ecartee = plan.choix[i] == Choix::Ecarter;
    let (ton, detail) = match etat {
        _ if ecartee => (Tone::Neutral, "écartée".to_owned()),
        Etat::Prete => (
            Tone::Neutral,
            plan.statut(l)
                .map(|s| s.libelle())
                .unwrap_or_default()
                .into(),
        ),
        Etat::Manque(quoi) => (Tone::Warn, (*quoi).to_owned()),
        Etat::Refusee(quoi) => (Tone::Danger, (*quoi).to_owned()),
        Etat::Doublon(d) | Etat::Peut(d) => {
            let avec = match &d.avec {
                Avec::Base(id) => base.nom_personne(id),
                Avec::Fichier(j) => format!("ligne {}", plan.lignes[*j].numero),
            };
            (
                if d.certain { Tone::Neutral } else { Tone::Warn },
                format!("{} : {avec}", d.pourquoi),
            )
        }
    };
    let choisir = |id: &str, texte: &str, choix: Choix, cx: &mut Context<ReelinApp>| {
        clic(
            ui::button(
                SharedString::from(format!("{id}-{i}")),
                t,
                BtnKind::Ghost,
                true,
            )
            .child(texte.to_owned()),
            cx,
            move |this, _, _| avec_plan(this, |p, base| p.trancher(base, i, choix)),
        )
    };
    let mut fin = div().flex().flex_none().gap(px(2.));
    if ecartee {
        fin = fin.child(choisir("imp-re", "Reprendre", Choix::Auto, cx));
    } else if matches!(etat, Etat::Peut(_)) {
        fin = fin
            .child(choisir("imp-me", "C'est elle", Choix::Meme, cx))
            .child(choisir("imp-ne", "Nouvelle", Choix::Nouvelle, cx));
    } else if !matches!(etat, Etat::Refusee(_)) {
        fin = fin.child(choisir("imp-ec", "Écarter", Choix::Ecarter, cx));
    }
    let sous = [l.poste.as_str(), l.societe.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    div()
        .w_full()
        .h(px(40.))
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .w(px(40.))
                .flex_none()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(l.numero.to_string()),
        )
        .child(
            div()
                .w(px(190.))
                .flex_none()
                .truncate()
                .font_weight(W_MEDIUM)
                .child(l.nom_complet()),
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
        .child(ui::chip(t, ton, detail, false))
        .child(fin)
}

fn bilan(app: &ReelinApp, b: &Bilan, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let lot = b.lot.clone();
    let annule = app.base.lots.get(&lot).is_some_and(|l| l.annule.is_some());
    let compte = |n: usize, texte: &str| {
        (n > 0).then(|| {
            div()
                .flex()
                .gap(px(10.))
                .child(
                    div()
                        .w(px(48.))
                        .flex_none()
                        .text_right()
                        .font_weight(ui::W_STRONG)
                        .child(n.to_string()),
                )
                .child(div().flex_1().child(texte.to_owned()))
        })
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .children(compte(b.pistes, "pistes ouvertes"))
        .children(compte(b.completees, "fiches déjà connues complétées"))
        .children(compte(
            b.refus,
            "refus et pistes closes gardés, à ne pas recontacter",
        ))
        .children(compte(
            b.reserve,
            "relances déjà passées, mises en réserve : à répartir depuis Prospection › En réserve",
        ))
        .children(compte(b.laissees, "lignes laissées de côté"))
        .child(
            div()
                .flex()
                .gap(px(8.))
                .pt(px(8.))
                .when(!annule, |d| {
                    d.child(clic(
                        crate::app::bouton(
                            "imp-defaire",
                            t,
                            BtnKind::DangerGhost,
                            "Annuler cet import",
                        ),
                        cx,
                        move |this, _, _| {
                            annuler(this, &lot);
                            this.dialogue = None;
                        },
                    ))
                })
                .child(div().flex_1())
                .child(clic(
                    crate::app::bouton("imp-fin", t, BtnKind::Primary, "Terminé"),
                    cx,
                    |this, _, _| this.dialogue = None,
                )),
        )
}

/// Les imports déjà faits (Réglages › Prospection), chacun annulable en entier.
pub fn faits(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let mut lots: Vec<_> = app.base.lots.values().collect();
    if lots.is_empty() {
        return None;
    }
    lots.sort_by_key(|l| std::cmp::Reverse(l.cree));
    let mut d = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(kit::label(t, "Imports"));
    for l in lots {
        let id = l.id.clone();
        let jour = reelin_core::rules::jour_de(l.cree);
        d = d.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().flex_1().min_w_0().truncate().child(l.fichier.clone()))
                .child(kit::faint(
                    t,
                    format!(
                        "{} pistes · {} · {}",
                        l.pistes,
                        l.par,
                        reelin_core::rules::date_courte(&jour, app.annee)
                    ),
                ))
                .child(if l.annule.is_some() {
                    ui::chip(t, Tone::Neutral, "annulé", false).into_any_element()
                } else {
                    clic(
                        ui::button(
                            SharedString::from(format!("imp-x-{id}")),
                            t,
                            BtnKind::DangerGhost,
                            true,
                        )
                        .child("Annuler l'import"),
                        cx,
                        move |this, _, _| annuler(this, &id),
                    )
                    .tooltip(ui::tip(
                        "Retire ce que l'import a créé ; ce qui a été travaillé depuis reste",
                    ))
                    .into_any_element()
                }),
        );
    }
    Some(d)
}
