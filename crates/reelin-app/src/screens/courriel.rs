//! « Écrire un mail » depuis une piste : un modèle de la marque, relu, ouvert dans la messagerie de
//! la personne, puis noté une fois envoyé. Et les modèles, dans « Consignes et règles ».

use super::dialogues::{erreur_txt, pied};
use crate::app::{Dialogue, ReelinApp, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{ClipboardItem, Context, Div, Entity, SharedString, Window, div, px};
use reelin_core::Piste;
use reelin_core::courriel::{Brouillon, CHAMPS, Modele, lien};
use reelin_core::prospection::Regles;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind};

pub struct CourrielUi {
    /// Sans identifiant : une piste neuve, qui n'entrera qu'avec l'envoi noté (L-46).
    piste: Piste,
    adresse: Entity<InputState>,
    objet: Entity<InputState>,
    corps: Entity<TextareaState>,
    /// Le modèle posé (son rang), et le texte qu'il a donné.
    modele: Option<usize>,
    pose: String,
    partage: bool,
    /// La messagerie est ouverte : reste à dire si le message est parti.
    ouvert: bool,
    erreur: Option<String>,
}

impl CourrielUi {
    fn lire(&self, cx: &gpui_kit::App) -> Brouillon {
        Brouillon {
            adresse: self.adresse.read(cx).value().trim().to_string(),
            objet: self.objet.read(cx).value().trim().to_string(),
            corps: self.corps.read(cx).value().trim().to_string(),
        }
    }
}

impl ReelinApp {
    pub fn dialogue_courriel(&mut self, piste: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.garder_message(cx);
        if let Some(l) = self.base.pistes.get(piste).cloned() {
            self.courriel_pour(l, window, cx);
        }
    }

    pub fn courriel_pour(&mut self, l: Piste, window: &mut Window, cx: &mut Context<Self>) {
        let modele = self.base.modele_propose(&l).cloned();
        // Sans modèle : le message déjà préparé sur la fiche.
        let b = self.base.remplir(
            &l,
            &modele.clone().unwrap_or(Modele {
                corps: l.message.clone(),
                ..Default::default()
            }),
        );
        let rang = modele.and_then(|m| {
            self.base
                .regles
                .modeles_de(&l.marque)
                .iter()
                .position(|x| **x == m)
        });
        let corps = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Votre message")
                .auto_grow(8, 14)
                .default_value(b.corps.clone())
        });
        let mut case = |v: String, ph: &'static str| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
        };
        self.dialogue = Some(Dialogue::Courriel(Box::new(CourrielUi {
            piste: l,
            adresse: case(b.adresse, "prenom@societe.fr"),
            objet: case(b.objet, "Objet"),
            corps,
            modele: rang,
            pose: b.corps,
            partage: false,
            ouvert: false,
            erreur: None,
        })));
    }

    /// Une piste neuve part au nom de cette marque, avec ses modèles.
    fn marque_du_courriel(&mut self, marque: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialogue::Courriel(ui)) = &mut self.dialogue else {
            return;
        };
        if let Err(e) =
            reelin_core::rules::peut_ouvrir_piste(&self.base, &ui.piste.personne, marque, None)
        {
            ui.erreur = Some(e.to_string());
            return;
        }
        ui.piste.marque = marque.to_owned();
        ui.modele = None;
        ui.erreur = None;
        let garde = ui.corps.read(cx).value().to_string();
        if garde.trim().is_empty() || garde == ui.pose {
            self.poser_modele(0, window, cx);
        }
    }

    fn poser_modele(&mut self, rang: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialogue::Courriel(ui)) = &mut self.dialogue else {
            return;
        };
        let texte = ui.corps.read(cx).value().to_string();
        if !texte.trim().is_empty() && texte != ui.pose {
            ui.erreur =
                Some("Votre texte est gardé. Videz-le pour prendre un autre modèle.".into());
            return;
        }
        let Some(b) = self
            .base
            .regles
            .modeles_de(&ui.piste.marque)
            .get(rang)
            .map(|m| self.base.remplir(&ui.piste, m))
        else {
            return;
        };
        ui.objet
            .update(cx, |s, cx| s.set_value(b.objet, window, cx));
        ui.corps
            .update(cx, |s, cx| s.set_value(b.corps.clone(), window, cx));
        ui.pose = b.corps;
        ui.modele = Some(rang);
        ui.erreur = None;
    }

    /// Ouvre le message relu dans la messagerie. Organisation d'essai : le texte est copié, rien
    /// ne s'ouvre vers un vrai destinataire (D-60).
    pub fn ouvrir_courriel(&mut self, cx: &mut Context<Self>) {
        let essai = self.demo || self.en_essai();
        let Some(Dialogue::Courriel(ui)) = &mut self.dialogue else {
            return;
        };
        let b = ui.lire(cx);
        if let Err(e) = self.base.verifier_courriel(&ui.piste.personne, &b) {
            ui.erreur = Some(e.to_string());
            return;
        }
        ui.erreur = None;
        ui.ouvert = true;
        let personne = self.base.personnes.get(&ui.piste.personne).cloned();
        let (url, long) = lien(&b);
        if essai || long {
            cx.write_to_clipboard(ClipboardItem::new_string(b.corps));
            self.toast = Some(
                if essai {
                    "Organisation d'essai : texte copié, aucun e-mail ouvert"
                } else {
                    "Texte long : copié, à coller dans votre messagerie"
                }
                .into(),
            );
        }
        if !essai {
            cx.open_url(&url);
        }
        // L'adresse tapée ici complète la fiche.
        if let Some(mut p) = personne
            && p.email.trim() != b.adresse
        {
            p.email = b.adresse;
            let r = self.base.enregistrer_personne(p, maintenant()).map(|_| ());
            self.apres(r, cx);
        }
    }

    pub fn noter_courriel(&mut self, cx: &mut Context<Self>) {
        let Some(Dialogue::Courriel(ui)) = &mut self.dialogue else {
            return;
        };
        let b = ui.lire(cx);
        let quand = maintenant();
        let base = &mut self.base;
        let r = base
            .verifier_courriel(&ui.piste.personne, &b)
            .and_then(|()| match ui.piste.id.as_str() {
                "" => base.nouvelle_piste(ui.piste.clone(), quand),
                id => Ok(id.to_owned()),
            })
            .and_then(|id| base.noter_courriel(&id, &b, ui.partage, &self.aujourdhui, quand));
        match r {
            Ok(mot) => {
                self.dialogue = None;
                self.toast = Some(mot);
            }
            Err(e) => ui.erreur = Some(e.to_string()),
        }
    }
}

pub fn corps(
    app: &ReelinApp,
    ui: &CourrielUi,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> (&'static str, Div, f32) {
    let l = &ui.piste;
    let personne = app.base.nom_personne(&l.personne);
    let modeles = app.base.regles.modeles_de(&l.marque);
    let marques = (l.id.is_empty() && app.base.marques.len() > 1).then(|| {
        let mut d = div().flex().flex_wrap().gap(px(4.));
        for m in app.base.marques.values() {
            let id = m.id.clone();
            d = d.child(clic(
                kit::pastille(format!("cr-marque-{id}"), t, l.marque == id, m.nom.clone()),
                cx,
                move |this, window, cx| this.marque_du_courriel(&id, window, cx),
            ));
        }
        kit::champ(t, "Marque", d)
    });
    let mut choix = div().flex().flex_wrap().gap(px(4.));
    for (i, m) in modeles.iter().enumerate() {
        choix = choix.child(clic(
            kit::pastille(
                format!("cr-m-{i}"),
                t,
                ui.modele == Some(i),
                if m.nom.is_empty() {
                    "Sans nom".to_owned()
                } else {
                    m.nom.clone()
                },
            ),
            cx,
            move |this, window, cx| this.poser_modele(i, window, cx),
        ));
    }
    if modeles.is_empty() {
        choix = choix.child(
            clic(
                crate::app::bouton("cr-modeles", t, BtnKind::Default, "Préparer des modèles"),
                cx,
                |this, window, cx| {
                    this.dialogue = None;
                    this.ouvrir_page_reglages(super::reglages::REGLES, window, cx);
                },
            )
            .tooltip(ui::tip("Réglages › Consignes et règles, marque par marque")),
        );
    }
    let partage = ui.partage;
    let c = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(kit::faint(t, personne))
        .children(marques)
        .child(choix)
        .child(kit::champ(t, "À", Input::new(&ui.adresse)))
        .child(kit::champ(t, "Objet", Input::new(&ui.objet)))
        .child(Textarea::new(&ui.corps))
        .child(
            div()
                .id("cr-partage-aide")
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(clic(
                    ui::switch("cr-partage", t, partage),
                    cx,
                    move |this, _, _| {
                        if let Some(Dialogue::Courriel(ui)) = &mut this.dialogue {
                            ui.partage = !partage;
                        }
                    },
                ))
                .child("Partager le texte avec l'équipe")
                .tooltip(ui::tip(
                    "Sinon, l'équipe voit seulement qu'un e-mail est parti, le jour et à qui",
                )),
        )
        .children(ui.erreur.clone().map(|e| erreur_txt(t, e)));
    let c = if ui.ouvert {
        c.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .pt(px(4.))
                .child(div().flex_1().child("L'avez-vous envoyé ?"))
                .child(
                    clic(
                        crate::app::bouton("cr-pas-encore", t, BtnKind::Ghost, "Pas encore"),
                        cx,
                        |this, _, _| {
                            if let Some(Dialogue::Courriel(ui)) = &mut this.dialogue {
                                ui.ouvert = false;
                            }
                        },
                    )
                    .tooltip(ui::tip("Rien n'est noté dans le suivi")),
                )
                .child(
                    clic(
                        crate::app::bouton("cr-noter", t, BtnKind::Primary, "Oui, noter l'envoi"),
                        cx,
                        |this, _, cx| this.noter_courriel(cx),
                    )
                    .tooltip(ui::tip("Dans le suivi, avec une seule relance prévue")),
                ),
        )
    } else {
        c.child(pied(t, cx, "Ouvrir dans ma messagerie", |this, _, cx| {
            this.ouvrir_courriel(cx)
        }))
    };
    ("Écrire un mail", c, 560.)
}

// ------------------------------------------------------------------ les modèles, à régler

struct ModeleUi {
    nom: Entity<InputState>,
    objet: Entity<InputState>,
    corps: Entity<TextareaState>,
}

impl ModeleUi {
    fn neuf(m: Modele, window: &mut Window, cx: &mut Context<ReelinApp>) -> Self {
        let corps = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Bonjour {prénom}…")
                .auto_grow(8, 16)
                .default_value(m.corps)
        });
        let mut case = |v: String, ph: &'static str| {
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).default_value(v))
        };
        ModeleUi {
            nom: case(m.nom, "Nom du modèle"),
            objet: case(m.objet, "Objet"),
            corps,
        }
    }

    fn lire(&self, cx: &gpui_kit::App) -> Modele {
        Modele {
            nom: self.nom.read(cx).value().trim().to_string(),
            objet: self.objet.read(cx).value().trim().to_string(),
            corps: self.corps.read(cx).value().trim().to_string(),
        }
    }
}

/// Les modèles en cours de saisie : marque (vide : toutes) et ses modèles.
pub struct ModelesUi(Vec<(String, Vec<ModeleUi>)>);

impl ModelesUi {
    pub fn neuve(app: &ReelinApp, window: &mut Window, cx: &mut Context<ReelinApp>) -> Self {
        let lire = |m: &str| {
            app.base
                .regles
                .courriels
                .get(m)
                .cloned()
                .unwrap_or_default()
        };
        ModelesUi(
            std::iter::once(String::new())
                .chain(app.base.marques.keys().cloned())
                .map(|m| {
                    let v = lire(&m)
                        .into_iter()
                        .map(|x| ModeleUi::neuf(x, window, cx))
                        .collect();
                    (m, v)
                })
                .collect(),
        )
    }

    pub fn lire(&self, r: &mut Regles, cx: &gpui_kit::App) {
        for (marque, v) in &self.0 {
            let v: Vec<Modele> = v.iter().map(|m| m.lire(cx)).filter(|m| !m.vide()).collect();
            if v.is_empty() {
                r.courriels.remove(marque);
            } else {
                r.courriels.insert(marque.clone(), v);
            }
        }
    }

    fn de(&self, marque: &str) -> &[ModeleUi] {
        self.0
            .iter()
            .find(|(m, _)| m == marque)
            .map_or(&[], |(_, v)| v)
    }

    pub fn ajouter(
        &mut self,
        marque: &str,
        modeles: Vec<Modele>,
        window: &mut Window,
        cx: &mut Context<ReelinApp>,
    ) {
        if let Some((_, v)) = self.0.iter_mut().find(|(m, _)| m == marque) {
            v.extend(modeles.into_iter().map(|m| ModeleUi::neuf(m, window, cx)));
        }
    }

    fn retirer(&mut self, marque: &str, i: usize) {
        if let Some((_, v)) = self.0.iter_mut().find(|(m, _)| m == marque)
            && i < v.len()
        {
            v.remove(i);
        }
    }

    /// Les modèles d'une marque, à écrire pour un administrateur, à lire pour les autres.
    pub fn section(
        &self,
        marque: &str,
        admin: bool,
        t: &Tokens,
        cx: &mut Context<ReelinApp>,
    ) -> Div {
        let modeles = self.de(marque);
        let mut sec = ui::section(t)
            .child(
                div()
                    .id("mm-aide")
                    .child(ui::section_title(t, "Modèles d'e-mails"))
                    .tooltip(ui::tip(
                        "Proposés dans « Écrire un mail », sur la fiche d'une piste. Un modèle dont le nom commence par « Relance » est proposé pour relancer.",
                    )),
            )
            .child(kit::faint(
                t,
                format!(
                    "Remplis tout seuls : {}",
                    CHAMPS.map(|c| format!("{{{c}}}")).join("  ")
                ),
            ));
        for (i, m) in modeles.iter().enumerate() {
            let bloc = div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .when(i > 0, |d| d.pt(px(12.)).border_t_1().border_color(t.line));
            if !admin {
                let m = m.lire(cx);
                sec = sec.child(
                    bloc.child(kit::label(t, m.nom))
                        .child(m.objet)
                        .child(kit::faint(t, m.corps)),
                );
                continue;
            }
            let marque = marque.to_owned();
            sec = sec.child(
                bloc.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().w(px(200.)).flex_none().child(Input::new(&m.nom)))
                        .child(div().flex_1().min_w_0().child(Input::new(&m.objet)))
                        .child(
                            clic(
                                ui::icon_button(
                                    SharedString::from(format!("mm-x-{i}")),
                                    t,
                                    "x",
                                    true,
                                ),
                                cx,
                                move |this, _, _| {
                                    if let Some(ui) = &mut this.regles_ui {
                                        ui.modeles.retirer(&marque, i);
                                    }
                                },
                            )
                            .tooltip(ui::tip("Retirer ce modèle")),
                        ),
                )
                .child(Textarea::new(&m.corps)),
            );
        }
        if !admin {
            return sec.when(modeles.is_empty(), |d| {
                d.child(kit::faint(t, "Pas encore écrit"))
            });
        }
        let bouton = |id: &str, nom: &str, neufs: fn() -> Vec<Modele>, cx: &mut Context<_>| {
            let marque = marque.to_owned();
            clic(
                crate::app::bouton(id, t, BtnKind::Default, nom),
                cx,
                move |this: &mut ReelinApp, window, cx| {
                    if let Some(ui) = &mut this.regles_ui {
                        ui.modeles.ajouter(&marque, neufs(), window, cx);
                    }
                },
            )
        };
        sec.child(
            div()
                .flex()
                .gap(px(8.))
                .child(bouton(
                    "mm-ajouter",
                    "Ajouter un modèle",
                    || vec![Modele::default()],
                    cx,
                ))
                .when(modeles.is_empty(), |d| {
                    d.child(bouton(
                        "mm-exemples",
                        "Partir de deux exemples",
                        Modele::exemples,
                        cx,
                    ))
                }),
        )
    }
}
