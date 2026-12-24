//! Les petites fenêtres du suivi : la suite d'un dossier (O3), l'exclusion d'une société,
//! l'effacement d'une personne (C16), et plusieurs pistes modifiées d'un coup (P6).

use crate::app::{Dialogue, ReelinApp, date_fr, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Window, div, px};
use reelin_core::base::Changement;
use reelin_core::{Etape, MOTIFS, Statut};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind};

pub struct SuiteUi {
    dossier: String,
    etape: Etape,
    probabilite: u8,
    action: Entity<InputState>,
    echeance: Entity<InputState>,
    erreur: Option<String>,
}

pub struct ExclureUi {
    societe: String,
    /// Vide : pour toutes les marques.
    marques: Vec<String>,
    raison: Entity<InputState>,
}

pub struct LotUi {
    pistes: Vec<String>,
    statut: Option<Statut>,
    responsable: Option<(String, Option<String>)>,
    echeance: Entity<InputState>,
    erreur: Option<String>,
}

fn case(
    v: String,
    ph: &'static str,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
}

impl ReelinApp {
    pub fn dialogue_suite(&mut self, dossier: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.base.dossiers.get(dossier).cloned() else {
            return;
        };
        let ui = SuiteUi {
            dossier: d.id,
            etape: d.etape,
            probabilite: d.probabilite,
            action: case(d.action, "Relancer, envoyer le devis…", window, cx),
            echeance: case(
                d.echeance.as_deref().map(date_fr).unwrap_or_default(),
                "JJ/MM",
                window,
                cx,
            ),
            erreur: None,
        };
        ui.action.update(cx, |s, cx| s.focus(window, cx));
        self.dialogue = Some(Dialogue::Suite(Box::new(ui)));
    }

    fn valider_suite(&mut self, cx: &mut Context<Self>) {
        let jour = self.aujourdhui.clone();
        let Some(Dialogue::Suite(ui)) = &mut self.dialogue else {
            return;
        };
        let texte = ui.echeance.read(cx).value().trim().to_string();
        let echeance = crate::dates::lire(&texte, &jour);
        if !texte.is_empty() && echeance.is_none() {
            ui.erreur = Some("Date illisible : JJ/MM ou JJ/MM/AAAA".into());
            return;
        }
        let Some(d) = self.base.dossiers.get(&ui.dossier) else {
            self.dialogue = None;
            return;
        };
        let neuf = reelin_core::Dossier {
            etape: ui.etape,
            probabilite: ui.probabilite,
            action: ui.action.read(cx).value().trim().to_string(),
            echeance,
            ..d.clone()
        };
        if neuf != *d {
            let r = self.base.modifier_dossier(neuf, maintenant());
            self.apres(r, cx);
        }
        self.dialogue = None;
    }

    pub fn dialogue_exclure(&mut self, societe: &str, window: &mut Window, cx: &mut Context<Self>) {
        let raison = case(String::new(), "Raison (facultatif)", window, cx);
        self.dialogue = Some(Dialogue::Exclure(Box::new(ExclureUi {
            societe: societe.to_owned(),
            marques: vec![],
            raison,
        })));
    }

    fn valider_exclusion(&mut self, cx: &mut Context<Self>) {
        let Some(Dialogue::Exclure(ui)) = self.dialogue.take() else {
            return;
        };
        let raison = ui.raison.read(cx).value().to_string();
        let r = self
            .base
            .exclure_societe(&ui.societe, ui.marques, &raison, maintenant());
        if let Ok(n) = &r {
            self.toast = Some(match n {
                0 => "Société exclue de la prospection".into(),
                1 => "Société exclue, 1 piste arrêtée".into(),
                n => format!("Société exclue, {n} pistes arrêtées"),
            });
        }
        self.apres(r.map(|_| ()), cx);
    }

    pub fn dialogue_lot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pistes: Vec<String> = self
            .choisies
            .iter()
            .filter(|p| self.base.pistes.contains_key(*p))
            .cloned()
            .collect();
        if pistes.is_empty() {
            return;
        }
        let echeance = case(String::new(), "Inchangée", window, cx);
        self.dialogue = Some(Dialogue::Lot(Box::new(LotUi {
            pistes,
            statut: None,
            responsable: None,
            echeance,
            erreur: None,
        })));
    }

    fn valider_lot(&mut self, cx: &mut Context<Self>) {
        let jour = self.aujourdhui.clone();
        let Some(Dialogue::Lot(ui)) = &mut self.dialogue else {
            return;
        };
        let texte = ui.echeance.read(cx).value().trim().to_string();
        let echeance = crate::dates::lire(&texte, &jour);
        if !texte.is_empty() && echeance.is_none() {
            ui.erreur = Some("Date illisible : JJ/MM ou JJ/MM/AAAA".into());
            return;
        }
        let change = Changement {
            statut: ui.statut,
            echeance,
            responsable: ui.responsable.clone(),
        };
        let pistes = ui.pistes.clone();
        let (faites, refusees) = self.base.modifier_pistes(&pistes, &change, maintenant());
        self.toast = Some(if refusees > 0 {
            format!(
                "{faites} pistes modifiées, {refusees} refusées (déjà une piste ouverte, ou « Ne plus contacter »)"
            )
        } else {
            format!("{faites} pistes modifiées")
        });
        self.choisies.clear();
        self.dialogue = None;
        cx.notify();
    }
}

/// Des choix côte à côte.
fn choix<T: Clone + PartialEq + 'static>(
    cle: &str,
    t: &Tokens,
    options: Vec<(T, String)>,
    actif: impl Fn(&T) -> bool,
    cx: &mut Context<ReelinApp>,
    f: fn(&mut ReelinApp, T),
) -> Div {
    let mut r = div().flex().flex_wrap().gap(px(4.));
    for (i, (v, nom)) in options.into_iter().enumerate() {
        let el = kit::pastille(format!("{cle}-{i}"), t, actif(&v), nom);
        r = r.child(clic(el, cx, move |this, _, _| f(this, v.clone())));
    }
    r
}

type Corps = (&'static str, Div, f32);

pub fn suite(app: &ReelinApp, ui: &SuiteUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Corps {
    let nom = app
        .base
        .dossiers
        .get(&ui.dossier)
        .map(|d| format!("{} · {}", d.numero, d.titre))
        .unwrap_or_default();
    let etapes = [
        Etape::AvantVente,
        Etape::AppelOffres,
        Etape::Production,
        Etape::Facture,
        Etape::Paye,
        Etape::Perdu,
    ];
    let a_vendre = matches!(ui.etape, Etape::AvantVente | Etape::AppelOffres);
    let mut chances = vec![20u8, 50, 80];
    if !chances.contains(&ui.probabilite) {
        chances.push(ui.probabilite);
        chances.sort_unstable();
    }
    let c = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(kit::faint(t, nom))
        .child(kit::champ(
            t,
            "Étape",
            choix(
                "su-etape",
                t,
                etapes
                    .into_iter()
                    .map(|e| (e, e.libelle().to_owned()))
                    .collect(),
                |e| *e == ui.etape || (*e == Etape::Production && ui.etape == Etape::Signe),
                cx,
                |this, e| {
                    if let Some(Dialogue::Suite(ui)) = &mut this.dialogue {
                        ui.etape = e;
                    }
                },
            ),
        ))
        .child(kit::champ(t, "Prochaine action", Input::new(&ui.action)))
        .child(kit::champ(
            t,
            "Le",
            crate::dates::case(app, "suite", &ui.echeance, t, cx),
        ))
        .when(a_vendre, |d| {
            d.child(kit::champ(
                t,
                "Chance de signer",
                choix(
                    "su-chance",
                    t,
                    chances.into_iter().map(|p| (p, format!("{p} %"))).collect(),
                    |p| *p == ui.probabilite,
                    cx,
                    |this, p| {
                        if let Some(Dialogue::Suite(ui)) = &mut this.dialogue {
                            ui.probabilite = p;
                        }
                    },
                ),
            ))
        })
        .when_some(ui.erreur.clone(), |d, e| {
            d.child(super::dialogues::erreur_txt(t, e))
        })
        .child(super::dialogues::pied(
            t,
            cx,
            "Enregistrer",
            |this, _, cx| this.valider_suite(cx),
        ));
    ("La suite du dossier", c, 520.)
}

pub fn exclure(app: &ReelinApp, ui: &ExclureUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Corps {
    let mut ou = div().flex().flex_wrap().gap(px(4.)).child(clic(
        kit::pastille(
            "ex-tout".into(),
            t,
            ui.marques.is_empty(),
            "Toutes les marques",
        ),
        cx,
        |this, _, _| {
            if let Some(Dialogue::Exclure(ui)) = &mut this.dialogue {
                ui.marques.clear();
            }
        },
    ));
    for (i, m) in app.base.marques.values().enumerate() {
        let id = m.id.clone();
        let on = ui.marques.contains(&id);
        ou = ou.child(clic(
            kit::pastille(format!("ex-m-{i}"), t, on, m.nom.clone()),
            cx,
            move |this, _, _| {
                if let Some(Dialogue::Exclure(ui)) = &mut this.dialogue {
                    match ui.marques.iter().position(|x| *x == id) {
                        Some(i) => {
                            ui.marques.remove(i);
                        }
                        None => ui.marques.push(id.clone()),
                    }
                }
            },
        ));
    }
    let c = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .text_color(t.text_muted)
                .child("Plus aucune piste ne s'ouvre pour elle, et celles en cours s'arrêtent. Cela se lève quand vous voulez."),
        )
        .child(kit::champ(t, "Pour", ou))
        .child(kit::champ(t, "Raison", Input::new(&ui.raison)))
        .child(super::dialogues::pied(t, cx, "Exclure", |this, _, cx| {
            this.valider_exclusion(cx)
        }));
    let _ = &ui.societe;
    ("Exclure de la prospection", c, 480.)
}

pub fn effacer(app: &ReelinApp, ids: &[String], t: &Tokens, cx: &mut Context<ReelinApp>) -> Corps {
    let qui = match ids {
        [id] => app.base.nom_personne(id),
        _ => format!("{} personnes", ids.len()),
    };
    let reste = ids
        .iter()
        .filter_map(|id| app.base.personnes.get(id))
        .any(|p| p.opposee.is_some());
    let ids = ids.to_vec();
    let c = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(div().font_weight(ui::W_MEDIUM).child(qui))
        .child(div().text_color(t.text_muted).child(
            "Fiche, pistes, échanges et coordonnées sont effacés pour de bon : Annuler ne les fait pas revenir. Les devis et factures émis restent, la loi le demande.",
        ))
        .when(reste, |d| {
            d.child(kit::faint(
                t,
                "« Ne plus contacter » : le nom et la société restent, pour ne jamais la recontacter.",
            ))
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
                .child(clic(
                    crate::app::bouton("dlg-ok", t, BtnKind::Danger, "Effacer"),
                    cx,
                    move |this, _, cx| this.effacer_personnes(&ids, cx),
                )),
        );
    ("Effacer définitivement", c, 460.)
}

pub fn lot(app: &ReelinApp, ui: &LotUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Corps {
    let equipe = app
        .equipe(cx)
        .into_iter()
        .map(|m| ((m.nom.clone(), m.id), m.nom))
        .collect();
    let c = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(kit::faint(
            t,
            format!(
                "{} pistes ; ce qui n'est pas choisi ne change pas.",
                ui.pistes.len()
            ),
        ))
        .child(kit::champ(
            t,
            "Étape",
            choix(
                "lo-etape",
                t,
                Statut::TOUS
                    .into_iter()
                    .map(|s| (s, s.libelle().to_owned()))
                    .collect(),
                |s| Some(*s) == ui.statut,
                cx,
                |this, s| {
                    if let Some(Dialogue::Lot(ui)) = &mut this.dialogue {
                        ui.statut = (ui.statut != Some(s)).then_some(s);
                    }
                },
            ),
        ))
        .child(kit::champ(
            t,
            "Échéance",
            crate::dates::case(app, "lot", &ui.echeance, t, cx),
        ))
        .child(kit::champ(
            t,
            "Responsable",
            choix(
                "lo-resp",
                t,
                equipe,
                |r| ui.responsable.as_ref() == Some(r),
                cx,
                |this, r| {
                    if let Some(Dialogue::Lot(ui)) = &mut this.dialogue {
                        ui.responsable = (ui.responsable.as_ref() != Some(&r)).then_some(r);
                    }
                },
            ),
        ))
        .when_some(ui.erreur.clone(), |d, e| {
            d.child(super::dialogues::erreur_txt(t, e))
        })
        .child(super::dialogues::pied(t, cx, "Modifier", |this, _, cx| {
            this.valider_lot(cx)
        }));
    ("Modifier plusieurs pistes", c, 540.)
}

/// O6 : pourquoi une piste s'arrête, d'un clic et sans obligation. Lu dans Pilotage.
pub fn pourquoi(l: &reelin_core::Piste, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    if !matches!(l.statut, Statut::Perdue | Statut::SansSuite) {
        return None;
    }
    let mut r = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(4.))
        .child(kit::faint(t, "Pourquoi ?"));
    for (i, m) in MOTIFS.into_iter().enumerate() {
        let on = l.motif == m;
        let (id, statut) = (l.id.clone(), l.statut);
        r = r.child(clic(
            kit::pastille(format!("motif-{i}"), t, on, m),
            cx,
            move |this, _, cx| {
                let motif = if on { "" } else { m };
                let r = this.base.arreter_piste(&id, statut, motif, maintenant());
                this.apres(r, cx);
            },
        ));
    }
    if !l.motif.is_empty() && !MOTIFS.contains(&l.motif.as_str()) {
        r = r.child(ui::chip(
            t,
            ui::Tone::Neutral,
            SharedString::from(l.motif.clone()),
            false,
        ));
    }
    Some(r)
}
