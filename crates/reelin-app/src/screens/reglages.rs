//! Réglages : la page Réglages de Cleis (D-38), avec la rubrique Prospection de Reelin
//! (prénom, numérotation des dossiers, clients dormants, marques, données de test).

use crate::app::{Dialogue, ReelinApp};
use crate::kit::{self, clic};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, Window, div, px};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind};

/// La page de Reelin dans la navigation des Réglages.
pub const PAGE: &str = "Prospection";
/// La page des entreprises (D-45, D-47, D-48, maquette « Réglages · entreprises et connexions »).
pub const ENTREPRISES: &str = "Entreprises et connexions";

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> AnyElement {
    let Some(cleis) = app.cleis.clone() else {
        return crate::screens::a_venir(app, t).into_any_element();
    };
    let page = match &cleis.read(cx).phase {
        reelin_socle::app::Phase::Main(s) => s.settings_page,
        _ => PAGE,
    };
    let corps = if page == ENTREPRISES {
        Some(entreprises(app, t, cx).into_any_element())
    } else {
        corps(app, t, cx).map(|d| {
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(ui::page_heading(PAGE))
                .child(ui::section(t).child(d))
                .into_any_element()
        })
    };
    let maj = carte_versions(app, t, cx);
    crate::facturation::reglages(&cleis, corps, maj, window, cx)
}

/// Entreprises et connexions : le bac à sable (données, numérotation, connexions et leur mode),
/// l'ajout d'une entreprise (prévu : serveur commun) et le circuit des versions.
fn entreprises(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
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
            "Jamais mêlée à celle d'une vraie entreprise",
        ))
        .child(connexion("ent-pa", "Plateforme agréée", "Simulé", "rien n'est transmis à l'administration"))
        .child(connexion("ent-mail", "E-mails", "Simulé", "aucun envoi"))
        .child(connexion("ent-ms", "Microsoft 365", "Simulé", "ni Outlook ni agenda"))
        .child(connexion("ent-sage", "Comptabilité", "Fichiers", "export d'écritures, à importer dans un dossier d'essai"))
        .child(connexion("ent-paie", "Paie", "Fichiers", "export de la paie, jeu fictif"))
        .child(div().pt(px(6.)).child(reinitialiser(reinit, t, cx)));
    let gris = |el: Div| el.opacity(0.5);
    let ajout = ui::section(t)
        .child(ui::section_title(t, "Ajouter une entreprise"))
        .child(
            div()
                .id("ent-rejoindre")
                .flex()
                .items_center()
                .gap(px(8.))
                .child(gris(
                    div()
                        .flex_1()
                        .h(px(30.))
                        .px(px(10.))
                        .rounded(RADIUS_MD)
                        .border_1()
                        .border_color(t.line)
                        .flex()
                        .items_center()
                        .text_color(t.text_faint)
                        .child("Adresse du serveur"),
                ))
                .child(gris(div().child(crate::app::bouton(
                    "ent-microsoft",
                    t,
                    BtnKind::Primary,
                    "Se connecter avec Microsoft",
                ))))
                .tooltip(ui::tip(
                    "Prévu : rejoindre l'entreprise sur le serveur commun, par le VPN de l'agence et votre compte Microsoft 365",
                )),
        );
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
        .child(ui::page_heading(ENTREPRISES))
        .child(essai)
        .child(ajout)
        .child(versions)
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

fn corps(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let Dialogue::Reglages {
        premier,
        dormant,
        moi,
        marques,
        nouvelle,
        debut,
        objectifs,
        erreur,
        ..
    } = app.reglages.as_ref()?
    else {
        return None;
    };
    // Exercice et objectifs : administrateurs seulement (D-41).
    let admin = app.facturation_admin(cx);
    let ex = crate::pilotage::Exercice::de(
        reelin_socle::screens::agenda::today(),
        app.base.reglages.debut_exercice,
    );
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
    let c = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(kit::label(t, "Moi"))
        .child(ligne(
            "Prénom",
            "Le nom affiché pour vos actions, sur ce poste",
            moi,
            200.,
        ))
        .child(kit::label(t, "Dossiers"))
        .child(ligne(
            "Premier numéro",
            "Réglé à la mise en service ; jamais sous un numéro déjà donné",
            premier,
            120.,
        ))
        .child(ligne(
            "Client dormant après",
            "Jours sans affaire avant de repasser en prospection",
            dormant,
            120.,
        ))
        .child(kit::label(t, "Marques"))
        .child(mq)
        .when(admin, |d| {
            let mut d = d
                .child(kit::label(t, format!("Pilotage, exercice {}", ex.nom())))
                .child(ligne(
                    "Début d'exercice",
                    "Mois de début, de 1 à 12 (11 pour le 1er novembre)",
                    debut,
                    120.,
                ));
            for (q, champ) in objectifs.iter().enumerate() {
                let (de, a) = crate::pilotage::periode(q as u8 + 1);
                let m = |i: usize| crate::pilotage::nom_mois(((ex.mois - 1 + i as u32) % 12) + 1);
                d = d.child(
                    ligne(
                        ["Objectif Q1", "Objectif Q2", "Objectif Q3"][q],
                        [
                            "Chiffre d'affaires HT visé, en euros",
                            "Chiffre d'affaires HT visé, en euros",
                            "Chiffre d'affaires HT visé, en euros",
                        ][q],
                        champ,
                        160.,
                    )
                    .child(kit::faint(t, format!("{} à {}", m(de), m(a - 1)))),
                );
            }
            d
        })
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
