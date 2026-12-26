//! Réglages › Profils et droits (maquette « Administration ») : ce que chaque profil peut faire,
//! et le profil de chacun.

use crate::app::ReelinApp;
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Window, div, px};
use reelin_core::droits::{GROUPES, Profils};
use reelin_core::prospection::Personnel;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, W_MEDIUM};

const COLONNE: f32 = 92.;

/// Le profil ouvert dans le tableau : son nom, à changer.
pub struct ProfilUi {
    pub id: String,
    pub nom: Entity<InputState>,
}

fn ouvrir(app: &mut ReelinApp, id: String, window: &mut Window, cx: &mut Context<ReelinApp>) {
    let nom = app
        .base
        .profils
        .profils
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.nom.clone())
        .unwrap_or_default();
    let champ = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("Nom du profil")
            .default_value(nom)
    });
    champ.update(cx, |c, cx| c.focus(window, cx));
    app.profil_ui = Some(ProfilUi { id, nom: champ });
}

pub fn page(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let page = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(ui::page_heading(super::reglages::DROITS));
    if !app.facturation_admin(cx) {
        return page.child(ui::section(t).child(kit::faint(
            t,
            "Réservé aux administrateurs de l'organisation.",
        )));
    }
    // Rien de réglé : les profils de départ, pas encore en service.
    let regles = app.base.profils.regles();
    let depart = Profils::proposes();
    let p = if regles { &app.base.profils } else { &depart };
    page.when(!regles, |d| {
        d.child(
            ui::section(t).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child("Les profils ne sont pas encore en service")
                            .child(kit::faint(
                                t,
                                "Pour l'instant, chacun fait tout sauf les factures à suivre, le catalogue et les objectifs. Une fois en service, qui n'a pas de profil est Membre.",
                            )),
                    )
                    .child(clic(
                        crate::app::bouton("pr-service", t, BtnKind::Primary, "Mettre en service"),
                        cx,
                        |this, _, cx| this.regler_profils(|_| {}, cx),
                    )),
            ),
        )
    })
    .child(tableau(app, p, regles, t, cx))
    .when(regles, |d| d.child(personnes(app, p, t, cx)))
    .child(super::reglages_ia::droits(app, t, cx))
}

fn tableau(
    app: &ReelinApp,
    p: &Profils,
    regles: bool,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let case = || div().w(px(COLONNE)).flex_none().flex().justify_center();
    let mut tete = div().flex().items_center().child(
        div()
            .flex_1()
            .child(kit::faint(t, "Admin a tous les droits")),
    );
    for x in &p.profils {
        let id = x.id.clone();
        let cellule = div()
            .id(SharedString::from(format!("pr-nom-{}", x.id)))
            .w(px(COLONNE))
            .flex_none()
            .px(px(4.))
            .text_center()
            .text_size(TEXT_SM)
            .font_weight(W_MEDIUM)
            .child(x.nom.clone());
        tete = tete.child(if regles {
            clic(
                cellule.hover(|d| d.text_color(t.accent_text)),
                cx,
                move |this, w, cx| ouvrir(this, id.clone(), w, cx),
            )
            .tooltip(ui::tip("Renommer, essayer ou retirer"))
            .into_any_element()
        } else {
            cellule.into_any_element()
        });
    }
    let mut s = ui::section(t).child(
        div()
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .child(ui::section_title(t, "Ce que chaque profil peut faire")),
            )
            .when(regles, |d| {
                d.child(clic(
                    crate::app::bouton("pr-ajouter", t, BtnKind::Default, "Nouveau profil"),
                    cx,
                    |this, w, cx| {
                        let id = format!("profil-{}", crate::app::maintenant());
                        let neuf = id.clone();
                        this.regler_profils(|p| p.ajouter(neuf, "Nouveau profil"), cx);
                        ouvrir(this, id, w, cx);
                    },
                ))
            }),
    );
    if let Some(ui_) = app
        .profil_ui
        .as_ref()
        .filter(|u| regles && p.profils.iter().any(|x| x.id == u.id))
    {
        s = s.child(ouvert(ui_, p, t, cx));
    }
    s = s.child(tete);
    for (groupe, droits) in GROUPES {
        s = s.child(div().pt(px(6.)).child(kit::label(t, groupe)));
        for (d, nom, aide) in droits {
            let d = *d;
            let mut ligne = div().flex().items_center().child(
                div()
                    .id(SharedString::from(format!("pr-l-{d:?}")))
                    .flex_1()
                    .min_w_0()
                    .child(*nom)
                    .when(!aide.is_empty(), |l| l.tooltip(ui::tip(*aide))),
            );
            for x in &p.profils {
                let coche = ui::tick_box(t, x.droits.contains(&d));
                ligne = ligne.child(if regles {
                    let id = x.id.clone();
                    case().child(clic(
                        div()
                            .id(SharedString::from(format!("pr-{}-{d:?}", x.id)))
                            .child(coche),
                        cx,
                        move |this, _, cx| this.regler_profils(|p| p.basculer(&id, d), cx),
                    ))
                } else {
                    case().opacity(0.6).child(coche)
                });
            }
            s = s.child(ligne);
        }
    }
    s.child(div().pt(px(6.)).child(kit::faint(
        t,
        "Contrôlé par Reelin sur chaque poste. Ce que le serveur garantit, lui, ce sont les espaces : la rubrique Personnes de l'organisation.",
    )))
}

/// Le profil ouvert : son nom, l'essayer, le retirer.
fn ouvert(u: &ProfilUi, p: &Profils, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let (renomme, essaye, retire) = (u.id.clone(), u.id.clone(), u.id.clone());
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .p(px(10.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line_strong)
        .child(div().w(px(200.)).child(Input::new(&u.nom)))
        .child(clic(
            crate::app::bouton("pr-renommer", t, BtnKind::Primary, "Enregistrer"),
            cx,
            move |this, _, cx| {
                let Some(u) = this.profil_ui.take() else {
                    return;
                };
                let nom = u.nom.read(cx).value().trim().to_owned();
                if !nom.is_empty() {
                    this.regler_profils(
                        |p| {
                            if let Some(x) = p.profils.iter_mut().find(|x| x.id == renomme) {
                                x.nom = nom;
                            }
                        },
                        cx,
                    );
                }
            },
        ))
        .child(
            clic(
                crate::app::bouton("pr-essayer", t, BtnKind::Default, "Essayer ce profil"),
                cx,
                move |this, _, cx| {
                    this.profil_ui = None;
                    this.essayer_profil(Some(essaye.clone()), cx);
                },
            )
            .tooltip(ui::tip(
                "Montre Reelin comme ce profil le voit, sur ce poste",
            )),
        )
        .child(div().flex_1())
        .when(u.id != p.defaut, |d| {
            d.child(
                clic(
                    crate::app::bouton("pr-retirer", t, BtnKind::DangerGhost, "Retirer"),
                    cx,
                    move |this, _, cx| {
                        this.profil_ui = None;
                        this.regler_profils(|p| p.retirer(&retire), cx);
                    },
                )
                .tooltip(ui::tip("Ses personnes prennent le profil par défaut")),
            )
        })
}

fn personnes(app: &ReelinApp, p: &Profils, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let mut s = ui::section(t).child(ui::section_title(t, "Le profil de chacun"));
    let admins = app.admins(cx);
    for (i, m) in app.equipe(cx).into_iter().enumerate() {
        let q = Personnel {
            nom: m.nom,
            id: m.id,
        };
        let admin = q.id.as_ref().is_some_and(|id| admins.contains(id));
        let mien = p.de(q.qui()).map(|x| x.id.clone());
        let mut choix = div().flex().flex_wrap().gap(px(4.));
        if admin {
            choix = choix.child(kit::faint(t, "Admin de l'organisation"));
        } else {
            for x in &p.profils {
                let (q, id) = (q.clone(), x.id.clone());
                choix = choix.child(clic(
                    kit::pastille(
                        format!("pr-p{i}-{}", x.id),
                        t,
                        mien.as_ref() == Some(&x.id),
                        x.nom.clone(),
                    ),
                    cx,
                    move |this, _, cx| this.regler_profils(|p| p.donner(&q, &id), cx),
                ));
            }
        }
        s = s.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().w(px(180.)).flex_none().child(q.nom.clone()))
                .child(div().flex_1().child(choix)),
        );
    }
    s
}

/// Le bandeau de l'essai d'un profil, sur tous les écrans.
pub fn bandeau(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let p = app.profil_essaye()?;
    Some(
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .py(px(4.))
            .bg(t.warning_bg)
            .text_color(t.warning_text)
            .text_size(TEXT_SM)
            .child(format!("Vous voyez Reelin comme le profil « {} »", p.nom))
            .child(clic(
                ui::button("pr-revenir", t, BtnKind::Default, true).child("Revenir"),
                cx,
                |this, _, cx| this.essayer_profil(None, cx),
            )),
    )
}
