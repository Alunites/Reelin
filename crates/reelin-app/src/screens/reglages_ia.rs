//! Réglages de la prospection assistée (L-16, L-17) : les consignes et les règles, les droits, les
//! IA reliées par clé, et l'application Claude de chacun (MCP).

use crate::app::{ReelinApp, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClipboardItem, Context, Div, Entity, SharedString, Window, div, px};
use reelin_core::Refus;
use reelin_core::ia::{Branchement, MODELES, Tache, dollars};
use reelin_core::prospection::{Consignes, Droits, Personnel, Regles, parmi};
use reelin_core::rules::{date_courte, jour_de};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM};

// ------------------------------------------------------------------ consignes et règles

/// Ce qui est en cours de saisie ; rien n'est gardé avant « Enregistrer ».
pub struct ReglesUi {
    /// La version des règles que la saisie modifie.
    lue: i64,
    /// La marque montrée ; `None` : les consignes communes.
    marque: Option<String>,
    communes: Entity<TextareaState>,
    marques: Vec<(String, [Entity<TextareaState>; 5])>,
    pub modeles: super::courriel::ModelesUi,
    /// PME (de, à), grande entreprise (de, à), invitation Premium, gratuite, message, relance.
    chiffres: [Entity<InputState>; 8],
    historique: bool,
    erreur: Option<String>,
}

/// Un exemple dans chaque case vide, dans l'ordre de [`Consignes::TITRES`].
const EXEMPLES: [&str; 5] = [
    "Ce que la marque vend, en une phrase",
    "Nouveau site, salon, recrutement, anniversaire…",
    "Direction de la communication, responsable de la marque…",
    "Simple et direct, une question à la fin",
    "Un superlatif, une promesse, un concurrent nommé",
];

impl ReglesUi {
    fn neuve(app: &ReelinApp, window: &mut Window, cx: &mut Context<ReelinApp>) -> Self {
        let r = &app.base.regles;
        let mut zone = |v: String, exemple: &'static str| {
            cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder(exemple)
                    .auto_grow(2, 8)
                    .default_value(v)
            })
        };
        let communes = zone(
            r.communes.clone(),
            "Ce qui vaut pour toutes les marques : vouvoyer, une seule idée par message, jamais de prix…",
        );
        let marques = app
            .base
            .marques
            .keys()
            .map(|m| {
                let c = r.marques.get(m).cloned().unwrap_or_default();
                let mut exemples = EXEMPLES.into_iter();
                let champs = c
                    .champs()
                    .map(|x| zone(x.clone(), exemples.next().unwrap_or_default()));
                (m.clone(), champs)
            })
            .collect();
        let modeles = super::courriel::ModelesUi::neuve(app, window, cx);
        let chiffres = [
            r.pme.0,
            r.pme.1,
            r.grande.0,
            r.grande.1,
            r.invitation_max,
            r.invitation_gratuit,
            r.message_max,
            r.relance_jours,
        ]
        .map(|n| cx.new(|cx| InputState::new(window, cx).default_value(n.to_string())));
        ReglesUi {
            lue: r.modifie,
            marque: None,
            communes,
            marques,
            modeles,
            chiffres,
            historique: false,
            erreur: None,
        }
    }

    fn lire(&self, avant: &Regles, cx: &gpui_kit::App) -> Result<Regles, String> {
        let mut n = [0u32; 8];
        for (n, champ) in n.iter_mut().zip(&self.chiffres) {
            *n = champ
                .read(cx)
                .value()
                .trim()
                .parse()
                .map_err(|_| "Les règles vérifiées sont des nombres.".to_owned())?;
        }
        let mut r = avant.clone();
        [
            r.pme.0,
            r.pme.1,
            r.grande.0,
            r.grande.1,
            r.invitation_max,
            r.invitation_gratuit,
            r.message_max,
            r.relance_jours,
        ] = n;
        r.communes = self.communes.read(cx).value().trim().to_owned();
        for (m, champs) in &self.marques {
            let c = Consignes::de(champs.each_ref().map(|c| c.read(cx).value().to_string()));
            if c == Consignes::default() {
                r.marques.remove(m);
            } else {
                r.marques.insert(m.clone(), c);
            }
        }
        self.modeles.lire(&mut r, cx);
        Ok(r)
    }
}

fn enregistrer_regles(this: &mut ReelinApp, cx: &mut Context<ReelinApp>) {
    let admin = this.facturation_admin(cx);
    let Some(ui) = &this.regles_ui else { return };
    let r = if ui.lue == this.base.regles.modifie {
        ui.lire(&this.base.regles, cx).and_then(|r| {
            this.base
                .changer_regles(admin, r, maintenant())
                .map_err(|e| e.to_string())
        })
    } else {
        Err(
            "Quelqu'un vient de changer ces règles. Copiez votre texte, rouvrez la page, et reprenez."
                .into(),
        )
    };
    match r {
        Ok(()) => {
            this.regles_ui = None;
            this.toast = Some("Règles enregistrées".into());
        }
        Err(e) => {
            if let Some(ui) = &mut this.regles_ui {
                ui.erreur = Some(e);
            }
        }
    }
}

/// Une consigne : à écrire pour un administrateur, à lire pour les autres.
fn zone(c: &Entity<TextareaState>, admin: bool, t: &Tokens, cx: &gpui_kit::App) -> AnyElement {
    if admin {
        return Textarea::new(c).into_any_element();
    }
    let texte = c.read(cx).value();
    if texte.trim().is_empty() {
        return kit::faint(t, "Pas encore écrit").into_any_element();
    }
    div().child(texte).into_any_element()
}

pub fn regles(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    if app.regles_ui.is_none() {
        app.regles_ui = Some(ReglesUi::neuve(app, window, cx));
    }
    let Some(ui) = &app.regles_ui else {
        return div();
    };
    let r = &app.base.regles;
    // Les administrateurs écrivent, les autres lisent.
    let admin = app.facturation_admin(cx);
    let mut onglets = div().flex().flex_wrap().gap(px(4.)).child(clic(
        kit::pastille(
            "rr-communes".into(),
            t,
            ui.marque.is_none(),
            "Toutes les marques",
        ),
        cx,
        |this, _, _| {
            if let Some(ui) = &mut this.regles_ui {
                ui.marque = None;
            }
        },
    ));
    for (id, _) in &ui.marques {
        let id = id.clone();
        onglets = onglets.child(clic(
            kit::pastille(
                format!("rr-{id}"),
                t,
                ui.marque.as_ref() == Some(&id),
                app.base.nom_marque(&id),
            ),
            cx,
            move |this, _, _| {
                if let Some(ui) = &mut this.regles_ui {
                    ui.marque = Some(id.clone());
                }
            },
        ));
    }
    let mut consignes = ui::section(t).child(ui::section_title(t, "Consignes données à l'IA"));
    let montree = ui
        .marque
        .as_ref()
        .and_then(|m| ui.marques.iter().find(|(id, _)| id == m));
    consignes = match montree {
        None => consignes.child(zone(&ui.communes, admin, t, cx)),
        Some((_, champs)) => {
            let cx = &*cx;
            consignes.children(Consignes::TITRES.iter().zip(champs).map(|(titre, c)| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(kit::label(t, *titre))
                    .child(zone(c, admin, t, cx))
            }))
        }
    };

    let modeles = ui
        .modeles
        .section(ui.marque.as_deref().unwrap_or_default(), admin, t, cx);

    let [pme0, pme1, gr0, gr1, inv, gratuit, msg, relance] = &ui.chiffres;
    let nombre = |c: &Entity<InputState>| {
        if admin {
            div().w(px(64.)).child(Input::new(c))
        } else {
            div().child(c.read(cx).value())
        }
    };
    let deux = |a, b| {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(nombre(a))
            .child(kit::faint(t, "à"))
            .child(nombre(b))
    };
    let un = |a, suite: &str| {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(nombre(a))
            .child(kit::faint(t, suite.to_owned()))
    };
    let verifiees = ui::section(t)
        .child(ui::section_title(t, "Règles vérifiées par Reelin"))
        .child(ligne(t, "Contacts par PME", deux(pme0, pme1)))
        .child(ligne(t, "Contacts par grande entreprise", deux(gr0, gr1)))
        .child(ligne(t, "Invitation, compte Premium", un(inv, "caractères")))
        .child(ligne(
            t,
            "Invitation, compte gratuit",
            un(gratuit, "caractères (0 : sans note)"),
        ))
        .child(ligne(
            t,
            "Message après acceptation",
            un(msg, "caractères"),
        ))
        .child(ligne(
            t,
            "Relance, une seule",
            un(relance, "jours ouvrés après"),
        ))
        .child(kit::faint(
            t,
            "Toujours actives : une personne, une seule marque ; « Ne plus contacter » est définitif ; une réponse met en pause ses collègues.",
        ));

    let mut c = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(ui::page_heading(super::reglages::REGLES))
        .when(!admin, |d| {
            d.child(kit::faint(
                t,
                "Un administrateur de l'organisation modifie ces consignes.",
            ))
        })
        .child(onglets)
        .child(consignes)
        .child(modeles)
        .child(verifiees)
        .when_some(ui.erreur.clone(), |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .when(!r.versions.is_empty(), |d| {
                    d.child(clic(
                        crate::app::bouton("rr-histo", t, BtnKind::Ghost, "Historique"),
                        cx,
                        |this, _, _| {
                            if let Some(ui) = &mut this.regles_ui {
                                ui.historique = !ui.historique;
                            }
                        },
                    ))
                })
                .child(div().flex_1())
                .when(admin, |d| {
                    d.child(clic(
                        crate::app::bouton("rr-ok", t, BtnKind::Primary, "Enregistrer"),
                        cx,
                        |this, _, cx| enregistrer_regles(this, cx),
                    ))
                }),
        );
    if ui.historique {
        let mut h = ui::section(t).child(ui::section_title(t, "Versions précédentes"));
        for v in r.versions.iter().rev() {
            let quand = v.quand;
            h = h.child(
                div()
                    .flex()
                    .items_center()
                    .child(div().flex_1().child(format!(
                        "Avant le changement de {}, le {}",
                        v.par,
                        date_courte(&jour_de(quand), app.annee)
                    )))
                    .when(admin, |d| {
                        d.child(clic(
                            ui::button(
                                SharedString::from(format!("rr-v-{quand}")),
                                t,
                                BtnKind::Default,
                                true,
                            )
                            .child("Revenir à celle-ci"),
                            cx,
                            move |this, _, cx| {
                                let admin = this.facturation_admin(cx);
                                let r = this.base.restaurer_regles(admin, quand, maintenant());
                                this.regles_ui = None;
                                this.apres(r, cx);
                            },
                        ))
                    }),
            );
        }
        c = c.child(h);
    }
    c
}

fn ligne(t: &Tokens, nom: &str, el: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .w(px(240.))
                .flex_none()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(nom.to_owned()),
        )
        .child(div().flex_1().min_w_0().child(el))
}

// ------------------------------------------------------------------ IA et droits

/// Une IA en cours de réglage.
pub struct IaUi {
    /// Vide : une nouvelle.
    id: String,
    nom: Entity<InputState>,
    cle: Entity<InputState>,
    plafond: Entity<InputState>,
    modele: String,
    erreur: Option<String>,
}

fn ouvrir_ia(
    this: &mut ReelinApp,
    b: Option<&Branchement>,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) {
    let b = b.cloned().unwrap_or(Branchement {
        nom: "Claude".into(),
        modele: MODELES[0].id.into(),
        plafond: 5_000,
        ..Default::default()
    });
    let reliee = !b.id.is_empty();
    this.ia_ui = Some(IaUi {
        nom: cx.new(|cx| InputState::new(window, cx).default_value(b.nom)),
        cle: cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(if reliee {
                    "Clé en place ; en coller une autre la remplace"
                } else {
                    "Coller la clé ici"
                })
        }),
        plafond: cx
            .new(|cx| InputState::new(window, cx).default_value((b.plafond / 100).to_string())),
        modele: b.modele,
        id: b.id,
        erreur: None,
    });
}

/// Enregistre l'IA en cours de réglage ; rend son identifiant.
fn enregistrer_ia(this: &mut ReelinApp, cx: &mut Context<ReelinApp>) -> Option<String> {
    let admin = this.facturation_admin(cx);
    let ui = this.ia_ui.as_ref()?;
    let r = match ui.plafond.read(cx).value().trim().parse::<u32>() {
        Ok(p) if (1..=10_000).contains(&p) => this.base.relier_ia(
            admin,
            Branchement {
                id: ui.id.clone(),
                nom: ui.nom.read(cx).value().trim().to_owned(),
                modele: ui.modele.clone(),
                plafond: p * 100,
            },
            &ui.cle.read(cx).value(),
            maintenant(),
        ),
        _ => Err(Refus::Champ("Le plafond va de 1 à 10 000 $.".into())),
    };
    match r {
        Ok(id) => {
            this.ia_ui = None;
            // La première IA sert d'abord à qui la relie ; les autres reçoivent ce droit à part.
            if this.base.droits.recherches.is_empty() {
                let moi = Personnel {
                    nom: this.base.moi.clone(),
                    id: this.base.moi_id.clone(),
                };
                regler(this, |d| d.recherches.push(moi), cx);
            }
            Some(id)
        }
        Err(e) => {
            if let Some(ui) = &mut this.ia_ui {
                ui.erreur = Some(e.to_string());
            }
            None
        }
    }
}

fn regler(this: &mut ReelinApp, f: impl FnOnce(&mut Droits), cx: &mut Context<ReelinApp>) {
    let admin = this.facturation_admin(cx);
    let r = this.base.regler_droits(admin, f, maintenant());
    this.apres(r, cx);
}

pub fn administration(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let page = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(ui::page_heading(super::reglages::IA));
    if !app.facturation_admin(cx) {
        return page.child(ui::section(t).child(kit::faint(
            t,
            "Réservé aux administrateurs de l'organisation.",
        )));
    }
    page.child(ias(app, t, cx))
        .when(!app.base.droits.ias.is_empty(), |d| {
            d.child(priorites(app, t, cx))
        })
        .child(droits(app, t, cx))
}

fn ias(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let d = &app.base.droits;
    let mut s = ui::section(t).child(ui::section_title(t, "IA reliées par clé"));
    for b in &d.ias {
        let depense = app.base.depense_du_mois(&b.id, &app.aujourdhui);
        let attend = app.ia.attend(&crate::ia::Suite::Essai(b.id.clone()));
        let (essai, regle, copie) = (b.id.clone(), b.id.clone(), b.clone());
        s = s.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(W_MEDIUM).child(b.nom.clone()))
                        .child(kit::faint(
                            t,
                            format!(
                                "{} · {} dépensés ce mois-ci sur {} $",
                                MODELES
                                    .iter()
                                    .find(|m| m.id == b.modele)
                                    .map_or(b.modele.as_str(), |m| m.nom),
                                dollars(depense),
                                b.plafond / 100
                            ),
                        )),
                )
                .child(
                    clic(
                        ui::button(
                            SharedString::from(format!("ia-test-{essai}")),
                            t,
                            BtnKind::Default,
                            true,
                        )
                        .child(if attend {
                            "Essai en cours…"
                        } else {
                            "Tester la connexion"
                        }),
                        cx,
                        move |this, _, cx| this.essayer_ia(&essai, cx),
                    )
                    .tooltip(ui::tip(
                        "Une question et une recherche web : quelques cents",
                    )),
                )
                .child(clic(
                    ui::button(
                        SharedString::from(format!("ia-regler-{regle}")),
                        t,
                        BtnKind::Default,
                        true,
                    )
                    .child("Régler"),
                    cx,
                    move |this, window, cx| ouvrir_ia(this, Some(&copie), window, cx),
                )),
        );
        if let Some((id, r)) = &app.ia.essai
            && *id == b.id
        {
            s = s.child(match r {
                Ok(m) => ui::chip(t, Tone::Ok, m.clone(), true),
                Err(e) => div()
                    .text_size(TEXT_SM)
                    .text_color(t.danger_text)
                    .child(e.clone()),
            });
        }
    }
    if app.lieu == crate::entreprise::Lieu::Essai && app.ia_ui.is_some() {
        s = s.child(bac_a_sable(
            t,
            "Ce coffre d'essai s'ouvre sans mot de passe. Employez une clé créée pour l'essai, avec une limite de dépense basse, puis supprimez-la.",
        ));
    }
    match &app.ia_ui {
        Some(ui) => s.child(formulaire(ui, t, cx)),
        None => s.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().flex_1().child(kit::faint(
                    t,
                    if d.ias.is_empty() {
                        "Pour les boutons de Reelin : chercher, trier, écrire. Une clé, posée une fois pour toute l'organisation."
                    } else {
                        "Une deuxième connexion peut servir de secours."
                    },
                )))
                .child(clic(
                    crate::app::bouton(
                        "ia-relier",
                        t,
                        if d.ias.is_empty() {
                            BtnKind::Primary
                        } else {
                            BtnKind::Default
                        },
                        "Relier une IA",
                    ),
                    cx,
                    |this, window, cx| ouvrir_ia(this, None, window, cx),
                )),
        ),
    }
}

const CONSOLE: &str = "https://platform.claude.com/settings/keys";

fn formulaire(ui: &IaUi, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let mut modeles = div().flex().flex_wrap().gap(px(4.));
    for m in &MODELES {
        modeles = modeles.child(clic(
            kit::pastille(format!("ia-{}", m.id), t, ui.modele == m.id, m.nom),
            cx,
            move |this, _, _| {
                if let Some(ui) = &mut this.ia_ui {
                    ui.modele = m.id.into();
                }
            },
        ));
    }
    let nouvelle = ui.id.is_empty();
    let id = ui.id.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .p(px(14.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line_strong)
        .when(nouvelle, |d| {
            d.child(ligne(
                t,
                "1. Créer une clé chez Claude",
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        clic(
                            crate::app::bouton(
                                "ia-console",
                                t,
                                BtnKind::Default,
                                "Ouvrir la Console Claude",
                            ),
                            cx,
                            |_, _, cx| cx.open_url(CONSOLE),
                        )
                        .tooltip(ui::tip(CONSOLE)),
                    )
                    .child(kit::faint(
                        t,
                        "Un espace « Reelin », avec sa propre limite de dépense",
                    )),
            ))
        })
        .child(ligne(
            t,
            if nouvelle { "2. La clé" } else { "La clé" },
            Input::new(&ui.cle),
        ))
        .child(kit::faint(
            t,
            "Chiffrée avec le coffre de l'organisation, jamais réaffichée ni exportée.",
        ))
        .child(ligne(
            t,
            if nouvelle {
                "3. Le modèle"
            } else {
                "Le modèle"
            },
            modeles,
        ))
        .child(ligne(
            t,
            if nouvelle {
                "4. Plafond par mois"
            } else {
                "Plafond par mois"
            },
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().w(px(90.)).child(Input::new(&ui.plafond)))
                .child(kit::faint(t, "$, au-delà Reelin ne demande plus rien")),
        ))
        .child(ligne(t, "Son nom dans Reelin", Input::new(&ui.nom)))
        .when_some(ui.erreur.clone(), |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
        .child(
            div()
                .flex()
                .gap(px(8.))
                .when(!nouvelle, |d| {
                    d.child(
                        clic(
                            crate::app::bouton(
                                "ia-retirer",
                                t,
                                BtnKind::DangerGhost,
                                "Déconnecter",
                            ),
                            cx,
                            move |this, _, cx| {
                                let admin = this.facturation_admin(cx);
                                let r = this.base.retirer_ia(admin, &id, maintenant());
                                this.ia_ui = None;
                                this.apres(r, cx);
                            },
                        )
                        .tooltip(ui::tip("Efface la clé pour toute l'organisation")),
                    )
                })
                .child(div().flex_1())
                .child(clic(
                    crate::app::bouton("ia-annuler", t, BtnKind::Ghost, "Annuler"),
                    cx,
                    |this, _, _| this.ia_ui = None,
                ))
                .child(clic(
                    crate::app::bouton(
                        "ia-ok",
                        t,
                        BtnKind::Primary,
                        if nouvelle {
                            "Relier et tester"
                        } else {
                            "Enregistrer"
                        },
                    ),
                    cx,
                    move |this, _, cx| {
                        if let Some(id) = enregistrer_ia(this, cx)
                            && nouvelle
                        {
                            this.essayer_ia(&id, cx);
                        }
                    },
                )),
        )
}

/// Quelle IA d'abord, laquelle en secours, pour chaque tâche.
fn priorites(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let d = &app.base.droits;
    let mut s = ui::section(t)
        .child(ui::section_title(t, "Quelle IA pour quelle tâche"))
        .child(kit::faint(
            t,
            "Reelin demande toujours avant de passer à l'IA de secours.",
        ));
    for tache in Tache::TOUTES {
        let ordre: Vec<String> = app
            .base
            .ias_pour(tache)
            .iter()
            .map(|b| b.id.clone())
            .collect();
        let mut el = div().flex().flex_wrap().items_center().gap(px(4.));
        let rangs: &[(usize, &str)] = if d.ias.len() > 1 {
            &[(0, "D'abord"), (1, "En secours")]
        } else {
            &[(0, "")]
        };
        for (rang, nom) in rangs {
            if *rang == 1 && ordre.is_empty() {
                continue;
            }
            el = el.child(
                div()
                    .pl(px(if *rang == 1 { 12. } else { 0. }))
                    .child(kit::faint(t, *nom)),
            );
            let choix = std::iter::once(None).chain(d.ias.iter().map(Some));
            for (i, b) in choix.enumerate() {
                let id = b.map(|b| b.id.clone());
                // La même IA ne se secourt pas elle-même.
                if *rang == 1 && id.is_some() && id.as_ref() == ordre.first() {
                    continue;
                }
                let on = ordre.get(*rang) == id.as_ref();
                let (rang, avant) = (*rang, ordre.clone());
                el = el.child(clic(
                    kit::pastille(
                        format!("pr-{tache:?}-{rang}-{i}"),
                        t,
                        on,
                        b.map_or("Aucune".to_owned(), |b| b.nom.clone()),
                    ),
                    cx,
                    move |this, _, cx| {
                        let mut v = avant.clone();
                        v.truncate(2);
                        match (rang, id.clone()) {
                            (0, None) => v.clear(),
                            (0, Some(id)) => {
                                let reste = v.get(1).cloned().filter(|x| *x != id);
                                v = std::iter::once(id).chain(reste).collect();
                            }
                            (_, id) => {
                                v.truncate(1);
                                v.extend(id);
                            }
                        }
                        regler(
                            this,
                            |d| {
                                d.priorites.insert(tache, v);
                            },
                            cx,
                        );
                    },
                ));
            }
        }
        s = s.child(ligne(t, tache.libelle(), el));
    }
    s
}

/// Une liste de personnes des droits.
type Liste = fn(&mut Droits) -> &mut Vec<Personnel>;

fn droits(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let d = &app.base.droits;
    let cocher = |id: String, on: bool, p: Personnel, quoi: Liste, cx: &mut Context<ReelinApp>| {
        div().w(px(150.)).flex_none().child(clic(
            div()
                .id(SharedString::from(id))
                .flex()
                .child(ui::tick_box(t, on)),
            cx,
            move |this, _, cx| regler(this, |d| Droits::basculer(quoi(d), &p), cx),
        ))
    };
    let mut table = div().flex().flex_col().gap(px(8.)).child(
        div()
            .flex()
            .gap(px(12.))
            .child(div().flex_1().child(kit::label(t, "Personne")))
            .child(
                div()
                    .w(px(150.))
                    .child(kit::label(t, "Donner des objectifs")),
            )
            .child(
                div()
                    .id("dr-aide")
                    .w(px(150.))
                    .tooltip(ui::tip(
                        "Chercher, trier et écrire avec l'IA de l'organisation : c'est payant",
                    ))
                    .child(kit::label(t, "Utiliser l'IA")),
            ),
    );
    for (i, m) in app.equipe(cx).into_iter().enumerate() {
        let p = Personnel {
            nom: m.nom,
            id: m.id,
        };
        table = table.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().flex_1().child(p.nom.clone()))
                .child(cocher(
                    format!("dr-o-{i}"),
                    parmi(&d.objectifs, p.qui()),
                    p.clone(),
                    |d| &mut d.objectifs,
                    cx,
                ))
                .child(cocher(
                    format!("dr-r-{i}"),
                    parmi(&d.recherches, p.qui()),
                    p,
                    |d| &mut d.recherches,
                    cx,
                )),
        );
    }
    let mut plafonds = div().flex().flex_wrap().gap(px(4.));
    for n in [2u32, 5, 10, 20, 50] {
        plafonds = plafonds.child(clic(
            kit::pastille(
                format!("dr-pl-{n}"),
                t,
                d.plafond_personne == n * 100,
                format!("{n} $"),
            ),
            cx,
            move |this, _, cx| regler(this, |d| d.plafond_personne = n * 100, cx),
        ));
    }
    let bascule = |id: &'static str,
                   on: bool,
                   titre: &'static str,
                   aide: &'static str,
                   f: fn(&mut Droits),
                   cx: &mut Context<ReelinApp>| {
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(titre)
                    .child(kit::faint(t, aide)),
            )
            .child(clic(ui::switch(id, t, on), cx, move |this, _, cx| {
                regler(this, f, cx)
            }))
    };
    ui::section(t)
        .child(ui::section_title(t, "Qui peut faire quoi"))
        .child(table)
        .child(kit::faint(
            t,
            "Se fixer un objectif à soi-même est toujours possible. Un objectif n'est montré qu'à la personne qui le suit et à celle qui l'a donné.",
        ))
        .child(ligne(t, "Plafond par personne, par semaine", plafonds))
        .child(bascule(
            "dr-total",
            d.total_equipe,
            "Total de l'équipe visible par tous",
            "Sans détail par personne",
            |d| d.total_equipe = !d.total_equipe,
            cx,
        ))
        .child(bascule(
            "dr-mcp",
            d.mcp,
            "Chacun peut faire travailler sa propre IA dans Reelin",
            "Depuis l'application Claude : elle remplit la prospection, avec les droits de la personne",
            |d| d.mcp = !d.mcp,
            cx,
        ))
        .when(d.mcp, |s| {
            s.child(bascule(
                "dr-mcp-echanges",
                d.mcp_echanges,
                "Elle peut lire nos échanges avec un contact",
                "Seulement ceux des pistes de la personne",
                |d| d.mcp_echanges = !d.mcp_echanges,
                cx,
            ))
        })
}

// ------------------------------------------------------------------ mes réglages

/// Ce qui ne regarde que la personne : son compte LinkedIn, son application Claude.
pub fn personnel(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let premium = app.base.mes_choix().premium;
    let mut s = div().flex().flex_col().gap(px(16.)).child(
        ui::section(t)
            .child(ui::section_title(t, "Mon compte LinkedIn"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .child("Compte Premium")
                            .child(kit::faint(
                                t,
                                "Premium : une note accompagne l'invitation. Gratuit : l'invitation part sans note, et le message sert après l'acceptation.",
                            )),
                    )
                    .child(clic(
                        ui::switch("rg-premium", t, premium),
                        cx,
                        |this, _, _| {
                            this.base
                                .regler_mes_choix(|m| m.premium = !m.premium, maintenant())
                        },
                    )),
            ),
    );
    let mut claude = ui::section(t).child(ui::section_title(t, "Mon application Claude"));
    if !app.base.droits.mcp {
        claude = claude.child(kit::faint(
            t,
            "Claude peut remplir la prospection depuis son application. Un administrateur l'autorise d'abord, dans IA et droits.",
        ));
    } else {
        let reliee = app.pont.is_some();
        claude = claude
            .child(kit::faint(
                t,
                "Dans Claude, demandez par exemple : « Trouve quatre marques bio de la région et ajoute-les dans Reelin ». Reelin doit être ouvert et déverrouillé. Tout ce qu'elle ajoute est « à vérifier » et s'annule d'un clic ; elle ne supprime rien, n'envoie rien, et ne voit ni devis ni factures.",
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .when(reliee, |d| {
                        d.child(ui::chip(t, Tone::Ok, "Reliée sur ce poste", true))
                    })
                    .child(div().flex_1())
                    .when(reliee, |d| {
                        d.child(clic(
                            crate::app::bouton("mcp-couper", t, BtnKind::DangerGhost, "Couper"),
                            cx,
                            |this, _, _| this.couper_claude(),
                        ))
                    })
                    .child(
                        clic(
                            crate::app::bouton(
                                "mcp-copier",
                                t,
                                BtnKind::Default,
                                "Copier la configuration",
                            ),
                            cx,
                            |this, _, cx| {
                                this.ouvrir_pont(cx);
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    crate::pont::configuration(),
                                ));
                                this.toast =
                                    Some("Configuration copiée, à coller dans votre application".into());
                            },
                        )
                        .tooltip(ui::tip("Pour une autre application que Claude")),
                    )
                    .child(clic(
                        crate::app::bouton(
                            "mcp-relier",
                            t,
                            BtnKind::Primary,
                            if reliee {
                                "Relier à nouveau"
                            } else {
                                "Relier Claude sur ce poste"
                            },
                        ),
                        cx,
                        |this, _, cx| this.relier_claude(cx),
                    )),
            );
    }
    s = s.child(claude);
    s
}

/// Le bac à sable n'est pas protégé : dit là où une vraie donnée pourrait y entrer.
pub fn bac_a_sable(t: &Tokens, texte: &'static str) -> Div {
    div()
        .px(px(12.))
        .py(px(8.))
        .rounded(RADIUS_LG)
        .bg(t.warning_bg)
        .text_size(TEXT_SM)
        .text_color(t.warning_text)
        .child(texte)
}
