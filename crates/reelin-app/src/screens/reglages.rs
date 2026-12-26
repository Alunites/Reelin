//! Réglages : la page Réglages de Cleis (D-38), avec la rubrique Prospection de Reelin
//! (prénom, numérotation des dossiers, relations, marques, données de test).

use crate::app::{Dialogue, ReelinApp};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, Window, div, px};
use reelin_core::droits::Droit;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind};

/// La page de Reelin dans la navigation des Réglages.
pub const PAGE: &str = "Prospection";
/// Consignes données aux IA et règles de prospection.
pub const REGLES: &str = "Consignes et règles";
/// Droits de prospection et IA reliées, pour les administrateurs.
pub const IA: &str = "IA et droits";
/// Ce que chaque profil peut faire, et le profil de chacun.
pub const DROITS: &str = "Profils et droits";
/// Toute l'entreprise dans un fichier protégé, et sa reprise.
pub const SAUVEGARDE: &str = "Sauvegarde";
/// Qui a changé quoi, quand, avant et après (S3).
pub const JOURNAL: &str = "Journal des modifications";
pub const PROFIL: &str = "Mon profil";
pub const MARQUES: &str = "Marques";
pub const HABILLAGE: &str = "Habillage des marques";
/// Exercice comptable, numérotation des dossiers : la vie comptable de l'entreprise.
pub const EXERCICE: &str = "Exercice et numérotation";
/// La page des organisations du poste (D-45, D-47, D-48, maquette « OrganisationReglages »).
pub const ORGANISATIONS: &str = "Organisations et connexions";
/// L'ajout d'une organisation (maquette « AjouterOrganisation »).
pub const AJOUTER: &str = reelin_socle::screens::settings::ADD_ORG;

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> AnyElement {
    let Some(cleis) = app.cleis.clone() else {
        return crate::screens::sans_coffre(app, t).into_any_element();
    };
    let page = match &cleis.read(cx).phase {
        reelin_socle::app::Phase::Main(s) => s.settings_page,
        _ => PAGE,
    };
    let corps = if page == ORGANISATIONS {
        Some(organisations(app, t, cx).into_any_element())
    } else if page == REGLES {
        Some(super::reglages_ia::regles(app, t, window, cx).into_any_element())
    } else if page == IA {
        Some(super::reglages_ia::administration(app, t, cx).into_any_element())
    } else if page == DROITS {
        Some(super::profils::page(app, t, cx).into_any_element())
    } else if page == JOURNAL {
        Some(journal(app, t, cx).into_any_element())
    } else if page == SAUVEGARDE {
        Some(super::sauvegarde::page(app, t, window, cx).into_any_element())
    } else if page == AJOUTER {
        Some(ajouter(app, t, window, cx).into_any_element())
    } else if page == HABILLAGE {
        if app.habillage_ui.is_none() {
            app.habillage_choisir(None, window, cx);
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(ui::page_heading(HABILLAGE))
                .child(crate::screens::habillage::render(app, t, window, cx))
                .into_any_element(),
        )
    } else {
        let page = [PROFIL, PAGE, MARQUES, EXERCICE]
            .into_iter()
            .find(|p| *p == page)
            .unwrap_or(PAGE);
        corps(app, page, t, cx).map(|d| {
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(ui::page_heading(page))
                .when(page != PAGE || app.droit(Droit::Marques, cx), |x| {
                    x.child(ui::section(t).child(d))
                })
                .when(page == PAGE, |d| {
                    d.child(super::reglages_ia::personnel(app, t, cx))
                })
                .into_any_element()
        })
    };
    let maj = carte_versions(app, t, cx);
    let admin = app.facturation_admin(cx);
    crate::facturation::reglages(&cleis, corps, maj, admin, window, cx)
}

/// Ajouter une organisation : l'adresse de son serveur et le code, comme dans Cleis. Le serveur
/// déjà connu de ce poste est proposé.
fn ajouter(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let Some(cleis) = app.cleis.clone() else {
        return div();
    };
    let essai = app.lieu == crate::entreprise::Lieu::Essai;
    let champs = cleis.update(cx, |a, cx| {
        let neuf = a.session().is_some_and(|s| s.join.address.is_none());
        a.ensure_org_inputs(window, cx);
        let s = a.session()?;
        if neuf
            && let Some(champ) = s.join.address.clone()
            && let Some(serveur) = crate::entreprise::serveur_connu()
        {
            champ.update(cx, |i, cx| i.set_value(serveur, window, cx));
        }
        // Le bac à sable a un profil fictif : il ne se présente pas à une vraie organisation.
        if neuf && essai {
            let s = a.session()?;
            let champs = [s.join.name.clone(), s.join.email.clone()];
            for champ in champs.into_iter().flatten() {
                champ.update(cx, |i, cx| i.set_value("", window, cx));
            }
        }
        let s = a.session()?;
        Some((
            reelin_socle::screens::org::join_fields(&s.join, t, cx),
            s.join.info.is_some(),
        ))
    });
    let Some((champs, pret)) = champs else {
        return div();
    };
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(ui::page_heading("Organisation"))
        .child(
            ui::section(t)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(ui::section_title(t, "Rejoindre une organisation"))
                        .child(kit::faint(
                            t,
                            "Une organisation ouverte à la fois dans Reelin",
                        )),
                )
                .child(champs)
                .child(
                    div().flex().justify_end().child(
                        clic(
                            crate::app::bouton("org-rejoindre", t, BtnKind::Primary, "Rejoindre"),
                            cx,
                            |this, _, cx| this.rejoindre(cx),
                        )
                        .when(!pret, |b| b.opacity(0.6)),
                    ),
                ),
        )
}

/// Organisations et connexions : le bac à sable (données, numérotation, connexions et leur mode),
/// les organisations de ce poste et le circuit des versions.
fn organisations(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let reinit = matches!(app.reglages, Some(Dialogue::Reglages { reinit: true, .. }));
    let b = &app.base;
    let ouvertes = b.pistes.values().filter(|p| p.statut.ouverte()).count();
    let mode = |m: &'static str| {
        let (fg, bg) = match m {
            "Production" => (t.success_text, t.success_text.opacity(0.14)),
            "Bac à sable" => (t.warning_text, t.warning_bg),
            _ => (t.text_muted, t.surface_active),
        };
        div()
            .h(px(22.))
            .px(px(8.))
            .rounded(RADIUS_SM)
            .bg(bg)
            .text_color(fg)
            .text_size(TEXT_SM)
            .flex()
            .items_center()
            .child(m)
    };
    let ligne = |id: &'static str, nom: &'static str, droite: Div, aide: &'static str| {
        ui::row(t, true)
            .child(
                div()
                    .w(px(170.))
                    .flex_none()
                    .text_color(t.text_muted)
                    .child(nom),
            )
            .child(
                div()
                    .id(id)
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(droite)
                    .tooltip(ui::tip(aide)),
            )
    };
    let connexion = |id: &'static str, nom: &'static str, m: &'static str, detail: &'static str| {
        ligne(
            id,
            nom,
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(mode(m))
                .child(div().text_color(t.text_faint).child(detail)),
            "Le bac à sable n'a droit qu'aux modes Simulé, Fichiers et Bac à sable ; jamais à une clé de production",
        )
    };
    let essai = ui::section(t)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .h(px(22.))
                        .px(px(6.))
                        .rounded(RADIUS_SM)
                        .bg(t.warning_bg)
                        .text_color(t.warning_text)
                        .text_size(TEXT_XS)
                        .font_weight(ui::W_STRONG)
                        .flex()
                        .items_center()
                        .child("TEST"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(ui::W_STRONG).child("Bac à sable"))
                        .child(kit::faint(t, "Données fictives, sur ce poste · active")),
                ),
        )
        .child(ligne(
            "ent-donnees",
            "Données",
            div().child(format!(
                "Jeu d'essai : {} pistes ouvertes, {} sociétés",
                ouvertes,
                b.societes.len()
            )),
            "Recalé chaque jour : les échéances à la date du jour, les pistes d'exemple à votre nom",
        ))
        .child(ligne(
            "ent-numeros",
            "Numérotation",
            div().child(format!("à part, à partir de {}", b.reglages.premier_dossier)),
            "Jamais mêlée à celle d'une vraie organisation",
        ))
        .child(connexion("ent-pa", "Plateforme agréée", "Simulé", "rien n'est transmis à l'administration"))
        .child(connexion("ent-mail", "E-mails", "Simulé", "aucun envoi"))
        .child(connexion("ent-ms", "Microsoft 365", "Simulé", "ni Outlook ni agenda"))
        .child(connexion("ent-sage", "Comptabilité", "Fichiers", "export d'écritures, à importer dans un dossier d'essai"))
        .child(connexion("ent-paie", "Paie", "Fichiers", "export de la paie, jeu fictif"))
        .child(div().pt(px(6.)).child(reinitialiser(reinit, t, cx)));
    // D-55, D-60 : les vrais coffres de ce poste, un par entreprise (Alunites, l'entreprise
    // d'essai…), chacun rejoint à son organisation ; changer d'entreprise relance Reelin.
    let reel = app.lieu == crate::entreprise::Lieu::Reel;
    let ajout = liste_entreprises(app, t, cx);
    let beta = crate::store::lire_canal_beta();
    let canal = reelin_socle::ui::slide_seg(
        "ent-canal",
        t,
        usize::from(beta),
        ["Stable", "Bêta"]
            .iter()
            .enumerate()
            .map(|(n, l)| {
                clic(
                    reelin_socle::ui::seg_option(
                        SharedString::from(format!("ent-canal-{n}")),
                        t,
                        usize::from(beta) == n,
                    )
                    .px(px(10.))
                    .child(*l),
                    cx,
                    move |this, _, cx| {
                        crate::store::ecrire_canal_beta(n == 1);
                        this.mise_a_jour = None;
                        this.rechercher_version(cx);
                    },
                )
                .into_any_element()
            })
            .collect(),
    );
    let versions = ui::section(t).child(
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().font_weight(ui::W_STRONG).child("Versions de Reelin"))
                    .child(kit::faint(t, "Bêta : les nouveautés d'abord, à essayer dans le bac à sable")),
            )
            .child(
                div()
                    .id("ent-canal-aide")
                    .child(canal)
                    .tooltip(ui::tip("Stable pour l'équipe ; bêta pour qui teste (versions marquées « pré-version » sur GitHub)")),
            ),
    );
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(ui::page_heading(ORGANISATIONS))
        .when(!reel, |d| d.child(essai))
        .child(ajout)
        .child(versions)
}

/// Les vraies entreprises de ce poste : nom, serveur, marque « essai » (badge TEST), « Ouvrir » ;
/// puis « Ajouter une organisation » et le bac à sable.
fn liste_entreprises(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let reel = app.lieu == crate::entreprise::Lieu::Reel;
    let mut sec = ui::section(t).child(ui::section_title(t, "Organisations"));
    for (rang, f) in crate::entreprise::entreprises().into_iter().enumerate() {
        let active = reel && f.id == app.coffre;
        let nom = if active {
            app.nom_entreprise(cx)
        } else {
            crate::app::nom_fiche(&f)
        };
        let attend = crate::entreprise::attente(&f.id).is_some();
        let detail = match (f.adresse.is_empty(), active) {
            _ if attend => format!("{} · pas encore ouverte", f.adresse),
            (true, true) => "Sur ce poste".to_owned(),
            (true, false) => "Pas encore rejointe".to_owned(),
            (false, _) => f.adresse.clone(),
        };
        let id = f.id.clone();
        let id_essai = f.id.clone();
        let id_attente = f.id.clone();
        let essai = f.essai;
        sec = sec.child(
            ui::row(t, rang == 0)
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
                                .gap(px(8.))
                                .child(div().font_weight(ui::W_STRONG).child(nom))
                                .when(essai, |d| {
                                    d.child(
                                        div()
                                            .h(px(16.))
                                            .px(px(5.))
                                            .rounded(RADIUS_SM)
                                            .bg(t.warning_bg)
                                            .text_color(t.warning_text)
                                            .text_size(TEXT_XS)
                                            .font_weight(ui::W_STRONG)
                                            .flex()
                                            .items_center()
                                            .child("TEST"),
                                    )
                                }),
                        )
                        .child(kit::faint(t, detail)),
                )
                .when(attend && !active, |d| {
                    d.child(
                        clic(
                            crate::app::bouton(
                                &format!("ent-retirer-{}", f.id),
                                t,
                                BtnKind::Ghost,
                                "Retirer",
                            ),
                            cx,
                            move |_, _, _| crate::entreprise::abandonner(&id_attente),
                        )
                        .tooltip(ui::tip("Oublie cette invitation ; il faudra un nouveau code")),
                    )
                })
                .child(
                    div()
                        .id(SharedString::from(format!("ent-essai-{}", f.id)))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child("Essai")
                        .child(clic(
                            ui::switch(SharedString::from(format!("ent-essai-sw-{}", f.id)), t, essai),
                            cx,
                            move |this, _, cx| this.marquer_essai(&id_essai, !essai, cx),
                        ))
                        .tooltip(ui::tip(
                            "Organisation d'essai : badge TEST, pour tester sans toucher aux vraies données",
                        )),
                )
                // Une même largeur sur chaque ligne : les interrupteurs restent alignés.
                .child(
                    div()
                        .w(px(84.))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .child(if active {
                            div()
                                .id("ent-ouverte")
                                .child(ui::chip(t, ui::Tone::Ok, "Ouverte", false))
                                .tooltip(ui::tip("L'organisation où vous êtes"))
                                .into_any_element()
                        } else {
                            clic(
                                crate::app::bouton(
                                    &format!("ent-ouvrir-{}", f.id),
                                    t,
                                    BtnKind::Default,
                                    "Ouvrir",
                                ),
                                cx,
                                move |this, _, cx| this.ouvrir_coffre(&id, cx),
                            )
                            .tooltip(ui::tip("Reelin redémarre sur cette organisation"))
                            .into_any_element()
                        }),
                ),
        );
    }
    sec.child(
        div()
            .pt(px(12.))
            .border_t_1()
            .border_color(t.line)
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                clic(
                    crate::app::bouton("ent-ajouter", t, BtnKind::Primary, "Ajouter une organisation"),
                    cx,
                    |this, window, cx| this.ajouter_organisation(window, cx),
                )
                .tooltip(ui::tip(
                    "Avec l'adresse de son serveur et un code d'invitation donné par un administrateur",
                )),
            )
            .when(reel, |d| {
                d.child(
                    clic(
                        crate::app::bouton("ent-essai", t, BtnKind::Default, "Ouvrir le bac à sable"),
                        cx,
                        |this, _, cx| this.changer_entreprise(crate::entreprise::Lieu::Essai, cx),
                    )
                    .tooltip(ui::tip("Données fictives sur ce poste ; Reelin redémarre")),
                )
            }),
    )
}

/// La réinitialisation des données d'essai, avec sa confirmation (D-37).
fn reinitialiser(reinit: bool, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    if reinit {
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .text_size(TEXT_SM)
                    .text_color(t.danger_text)
                    .child("Tout effacer ?"),
            )
            .child(clic(
                crate::app::bouton("rg-reinit-non", t, BtnKind::Ghost, "Annuler"),
                cx,
                |this, _, _| {
                    if let Some(Dialogue::Reglages { reinit, .. }) = &mut this.reglages {
                        *reinit = false;
                    }
                },
            ))
            .child(clic(
                crate::app::bouton("rg-reinit-oui", t, BtnKind::Danger, "Effacer et redémarrer"),
                cx,
                |this, _, cx| this.reinitialiser(cx),
            ))
    } else {
        div().flex().child(
            clic(
                crate::app::bouton(
                    "rg-reinit",
                    t,
                    BtnKind::DangerGhost,
                    "Réinitialiser les données de test",
                ),
                cx,
                |this, _, _| {
                    if let Some(Dialogue::Reglages { reinit, .. }) = &mut this.reglages {
                        *reinit = true;
                    }
                },
            )
            .tooltip(ui::tip(
                "Pistes, contacts, dossiers, devis et factures de ce poste : effacés, puis remplacés par les données fictives",
            )),
        )
    }
}

/// Général › Mises à jour : la version installée et la recherche d'une nouvelle.
fn carte_versions(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let etat = if app.maj_en_cours {
        Some("Installation…".to_owned())
    } else {
        app.mise_a_jour
            .as_ref()
            .map(|r| format!("Version {} disponible", r.version))
    };
    ui::section(t)
        .child(ui::section_title(t, "Mises à jour"))
        .child(
            ui::row(t, true)
                .child(div().flex_1().min_w_0().child("Version installée"))
                .child(
                    div()
                        .id("version-installee")
                        .font_weight(ui::W_MEDIUM)
                        .child(env!("CARGO_PKG_VERSION")),
                ),
        )
        .child(
            ui::row(t, false)
                .child(
                    clic(
                        crate::app::bouton(
                            "rg-maj",
                            t,
                            BtnKind::Default,
                            "Rechercher une mise à jour",
                        ),
                        cx,
                        |this, _, cx| this.rechercher_version(cx),
                    )
                    .tooltip(ui::tip(
                        "Reelin cherche aussi au démarrage, puis toutes les six heures",
                    )),
                )
                .child(div().flex_1())
                .when_some(etat, |d, e| {
                    d.child(clic(
                        crate::app::bouton("rg-installer", t, BtnKind::Primary, &e),
                        cx,
                        |this, _, cx| this.installer_version(cx),
                    ))
                }),
        )
}

fn journal(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let page = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(ui::page_heading(JOURNAL));
    let admin = app.facturation_admin(cx);
    let corps = match app.session(cx) {
        Some(s) if admin => reelin_socle::screens::bill_journal::lignes(s, None, 200, t),
        _ => kit::faint(t, "Réservé aux administrateurs de l'organisation."),
    };
    page.child(ui::section(t).child(corps))
}

/// Le prochain numéro de chaque série (D-58), et la mise en service (D-59).
fn numeros(app: &ReelinApp, c: Div, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let premier = app.base.reglages.premier_dossier;
    let v = app
        .cleis
        .clone()
        .map(|c| {
            c.update(cx, |a, _| {
                reelin_socle::reelin::prochains_numeros(a, premier)
            })
        })
        .unwrap_or_default();
    let mut suite = div().flex().flex_wrap().gap(px(20.));
    for (nom, n) in v {
        suite = suite.child(
            div()
                .flex()
                .gap(px(6.))
                .child(div().text_color(t.text_muted).child(nom))
                .child(n),
        );
    }
    let c = c
        .child(kit::label(t, "Prochains numéros"))
        .child(
            div()
                .id("rg-prochains")
                .tooltip(ui::tip(
                    "Vu de ce poste ; le serveur peut être déjà plus loin",
                ))
                .child(suite),
        )
        .child(kit::label(t, "Mise en service"));
    if app.en_essai() {
        return c.child(kit::faint(
            t,
            "Organisation d'essai : ses numéros ne comptent pas",
        ));
    }
    let depuis = app.base.reglages.en_service;
    let texte = if depuis > 0 {
        format!(
            "En service depuis le {}",
            reelin_socle::screens::billing::jour_fr(depuis / 86_400_000)
        )
    } else {
        "En test : aucun numéro de dossier, devis, commande ou facture n'est donné".to_owned()
    };
    let c = c.child(div().text_color(t.text_muted).child(texte));
    if !app.facturation_admin(cx) {
        return c;
    }
    c.child(
        div().flex().child(clic(
            crate::app::bouton(
                "rg-service",
                t,
                BtnKind::Default,
                if depuis > 0 {
                    "Remettre en test"
                } else {
                    "Mettre en service"
                },
            )
            .tooltip(ui::tip(if depuis > 0 {
                "Les numéros déjà donnés restent"
            } else {
                "Réglez d'abord le premier numéro de dossier et les séries de la facturation"
            })),
            cx,
            move |this, _, cx| this.mettre_en_service(depuis == 0, cx),
        )),
    )
}

/// La suite de « Mon profil » : le compte, le profil, la signature, l'onglet du démarrage.
fn profil(
    app: &ReelinApp,
    c: Div,
    signature: &gpui_kit::Entity<gpui_kit::component::input::TextareaState>,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let ligne = |nom: &'static str, el: gpui_kit::AnyElement| {
        div()
            .flex()
            .items_start()
            .gap(px(10.))
            .child(
                div()
                    .w(px(170.))
                    .flex_none()
                    .pt(px(3.))
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(nom),
            )
            .child(div().flex_1().min_w_0().child(el))
    };
    let compte = app
        .session(cx)
        .and_then(|s| s.org.as_ref()?.me().map(|m| m.email.clone()))
        .filter(|e| !e.is_empty());
    let nom_profil = if app.vrai_admin(cx) {
        Some("Admin".to_owned())
    } else {
        app.base.profils.de(app.base.qui()).map(|p| p.nom.clone())
    };
    let choisi = crate::app::Onglet::depuis(&crate::store::lire_demarrage())
        .unwrap_or(crate::app::Onglet::Journee);
    let mut onglets = div().flex().flex_wrap().gap(px(4.));
    for o in crate::app::Onglet::TOUS {
        if !app.onglet_permis(o, cx) {
            continue;
        }
        onglets = onglets.child(clic(
            kit::pastille(format!("rg-dem-{}", o.cle()), t, o == choisi, o.libelle()),
            cx,
            move |_, _, cx| {
                crate::store::ecrire_demarrage(o.cle());
                cx.notify();
            },
        ));
    }
    let texte = |x: String| div().pt(px(3.)).child(x).into_any_element();
    c.when_some(compte, |d, e| d.child(ligne("E-mail du compte", texte(e))))
        .when_some(nom_profil, |d, p| d.child(ligne("Profil", texte(p))))
        .child(ligne(
            "Signature des e-mails",
            div()
                .id("rg-signature")
                .max_w(px(420.))
                .child(Textarea::new(signature))
                .tooltip(ui::tip(
                    "Ajoutée sous les devis et factures envoyés depuis Reelin",
                ))
                .into_any_element(),
        ))
        .child(ligne("Onglet au démarrage", onglets.into_any_element()))
}

fn corps(app: &ReelinApp, page: &str, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let Dialogue::Reglages {
        premier,
        relation,
        moi,
        signature,
        marques,
        nouvelle,
        debut,
        erreur,
        ..
    } = app.reglages.as_ref()?
    else {
        return None;
    };
    let ligne = |label: &str,
                 aide: &'static str,
                 champ: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
                 w: f32| {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .id(SharedString::from(format!("rg-{label}")))
                    .w(px(170.))
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .tooltip(ui::tip(aide))
                    .child(label.to_owned()),
            )
            .child(div().w(px(w)).child(Input::new(champ)))
    };
    let mut mq = div().flex().flex_col().gap(px(6.));
    for (id, champ) in marques {
        let couleur = app
            .base
            .marques
            .get(id)
            .map(|m| m.couleur.clone())
            .unwrap_or_default();
        mq = mq.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .size(px(10.))
                        .rounded_full()
                        .bg(kit::brand_color(t, &couleur)),
                )
                .child(div().flex_1().child(Input::new(champ))),
        );
    }
    mq = mq.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().size(px(10.)))
            .child(div().flex_1().child(Input::new(nouvelle))),
    );
    let suffixe = |l: Div, x: &'static str| l.child(kit::faint(t, x));
    let mut c = div().flex().flex_col().gap(px(10.));
    match page {
        PROFIL => {
            c = c.child(ligne(
                "Prénom",
                "Le nom affiché pour vos actions et sur « Ma journée », sur ce poste",
                moi,
                200.,
            ));
            c = profil(app, c, signature, t, cx);
        }
        MARQUES => {
            c = c.child(mq);
        }
        EXERCICE => {
            let choisi = debut.read(cx).value().trim().parse::<u32>().unwrap_or(11);
            let mut mois = div().flex().flex_wrap().gap(px(4.));
            for m in 1..=12u32 {
                let on = m == choisi;
                mois = mois.child(clic(
                    div()
                        .id(SharedString::from(format!("rg-mois-{m}")))
                        .h(px(26.))
                        .px(px(8.))
                        .rounded(RADIUS_SM)
                        .border_1()
                        .border_color(if on { t.accent_text } else { t.line })
                        .when(on, |d| d.bg(t.accent_soft))
                        .text_size(TEXT_SM)
                        .text_color(if on { t.text } else { t.text_muted })
                        .flex()
                        .items_center()
                        .child(crate::pilotage::nom_mois(m)),
                    cx,
                    move |this, window, cx| {
                        if let Some(Dialogue::Reglages { debut, .. }) = &this.reglages {
                            let d = debut.clone();
                            d.update(cx, |i, cx| i.set_value(m.to_string(), window, cx));
                        }
                    },
                ));
            }
            c = c
                .child(kit::label(t, "Exercice"))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(10.))
                        .child(
                            div()
                                .id("rg-debut")
                                .w(px(170.))
                                .pt(px(4.))
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .tooltip(ui::tip("Mois où commence l'exercice comptable : périodes du Pilotage et des Dossiers"))
                                .child("Début d'exercice"),
                        )
                        .child(div().flex_1().child(mois)),
                )
                .child(kit::label(t, "Numérotation des dossiers"))
                .child(suffixe(
                    ligne(
                        "Premier numéro",
                        "À la mise en service : la suite des numéros de l'ancien logiciel ; jamais sous un numéro déjà donné",
                        premier,
                        120.,
                    ),
                    "puis un de plus à chaque dossier",
                ));
            c = numeros(app, c, t, cx);
        }
        _ => {
            c = c.child(
                div()
                    .id("rg-relations")
                    .child(kit::label(t, "Relations"))
                    .tooltip(ui::tip(
                        "Le temps depuis le dernier échange, le dernier devis ou la dernière facture",
                    )),
            );
            for ((nom, aide), champ) in [
                ("Chaude jusqu'à", "Ensuite, elle est à entretenir"),
                ("À entretenir jusqu'à", "Ensuite, elle refroidit"),
                ("Oubliée après", "Proposée en priorité si c'est un client"),
            ]
            .into_iter()
            .zip(relation)
            {
                c = c.child(suffixe(ligne(nom, aide, champ, 80.), "mois"));
            }
            c = c.children(super::importer::faits(app, t, cx));
        }
    }
    let c = c
        .when_some(erreur.clone(), |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
        .child(div().flex().justify_end().child(clic(
            crate::app::bouton("rg-enregistrer", t, BtnKind::Primary, "Enregistrer"),
            cx,
            |this, _, cx| this.enregistrer_reglages(cx),
        )));
    Some(c)
}
