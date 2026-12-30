//! Réglages › Profils et droits (maquette « Administration ») : ce que chaque profil peut faire,
//! et le profil de chacun.

use crate::app::ReelinApp;
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Window, div, px};
use reelin_core::droits::{Droit, GROUPES, Perimetre, Profils};
use reelin_core::prospection::Personnel;
use reelin_socle::billing as b;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, W_MEDIUM};

const COLONNE: f32 = 92.;

/// Le profil ouvert dans le tableau : son nom, à changer.
pub struct ProfilUi {
    pub id: String,
    pub nom: Entity<InputState>,
}

/// La personne dont on choisit ce qu'elle voit, et le dossier cherché.
pub struct PerimetreUi {
    personne: Personnel,
    cherche: Entity<InputState>,
}

#[derive(Default)]
pub struct ProfilsUi {
    pub ouvert: Option<ProfilUi>,
    pub perimetre: Option<PerimetreUi>,
    /// « Reprendre les profils proposés » attend sa confirmation.
    reprendre: bool,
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
    app.profils_ui.ouvert = Some(ProfilUi { id, nom: champ });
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
                                "Pour l'instant, chacun a les droits d'un chef de projet. Une fois en service, donnez son profil à chacun : qui n'en a pas ne voit aucun dossier.",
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
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .child(ui::section_title(t, "Ce que chaque profil peut faire")),
            )
            .when(regles && !depart(p), |d| d.child(reprendre(app, t, cx)))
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
        .profils_ui
        .ouvert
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
        "Contrôlé par Reelin sur chaque poste, comme les dossiers que chacun voit. Ce que le serveur garantit, lui, ce sont les espaces : la rubrique Personnes de l'organisation.",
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
                let Some(u) = this.profils_ui.ouvert.take() else {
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
                    this.profils_ui.ouvert = None;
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
                        this.profils_ui.ouvert = None;
                        this.regler_profils(|p| p.retirer(&retire), cx);
                    },
                )
                .tooltip(ui::tip("Ses personnes prennent le profil par défaut")),
            )
        })
}

/// Les profils sont ceux de départ, à leurs droits près.
fn depart(p: &Profils) -> bool {
    Profils::proposes()
        .profils
        .iter()
        .all(|x| p.profils.iter().any(|y| y.id == x.id))
}

fn reprendre(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let d = div().flex().gap(px(8.));
    if !app.profils_ui.reprendre {
        return d.child(
            clic(
                crate::app::bouton(
                    "pr-reprendre",
                    t,
                    BtnKind::Ghost,
                    "Reprendre les profils proposés",
                ),
                cx,
                |this, _, _| this.profils_ui.reprendre = true,
            )
            .tooltip(ui::tip(
                "Direction, DAF, Chef de pôle, Chef de projet et Studio",
            )),
        );
    }
    d.child(clic(
        crate::app::bouton("pr-garder", t, BtnKind::Ghost, "Annuler"),
        cx,
        |this, _, _| this.profils_ui.reprendre = false,
    ))
    .child(
        clic(
            crate::app::bouton(
                "pr-remplacer",
                t,
                BtnKind::Primary,
                "Remplacer mes profils",
            ),
            cx,
            |this, _, cx| {
                this.profils_ui = Default::default();
                this.regler_profils(Profils::reprendre, cx);
            },
        )
        .tooltip(ui::tip(
            "Vos profils et leurs cases sont remplacés ; qui avait un profil retiré est à ranger de nouveau",
        )),
    )
}

/// Le rôle de cette personne sur le serveur, quand il ne lui permet pas d'écrire.
fn role_sans_ecriture(app: &ReelinApp, id: &str, cx: &gpui_kit::App) -> Option<String> {
    let st = app.session(cx)?.org.as_ref()?.state.as_ref()?;
    let m = st.members.iter().find(|m| m.id.to_string() == id)?;
    let r = st.roles.iter().find(|r| r.id == m.role)?;
    (!r.can(cleis_core::org::Perm::Edit))
        .then(|| reelin_socle::i18n::tr_owned(r.label()).to_string())
}

fn personnes(app: &ReelinApp, p: &Profils, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let mut s = ui::section(t)
        .child(ui::section_title(t, "Le profil de chacun"))
        .child(kit::faint(
            t,
            "Les dossiers dont une personne est responsable lui restent toujours visibles.",
        ));
    let admins = app.admins(cx);
    for (i, m) in app.equipe(cx).into_iter().enumerate() {
        let q = Personnel {
            nom: m.nom,
            id: m.id,
        };
        let nom = div()
            .w(px(120.))
            .flex_none()
            .truncate()
            .child(q.nom.clone());
        let ligne = div().flex().items_center().gap(px(12.)).child(nom);
        if q.id.as_ref().is_some_and(|id| admins.contains(id)) {
            s = s.child(ligne.child(kit::faint(t, "Admin de l'organisation")));
            continue;
        }
        let mien = p.de(q.qui());
        let mut choix = div().flex_1().min_w_0().flex().flex_wrap().gap(px(4.));
        for x in &p.profils {
            let (q, id) = (q.clone(), x.id.clone());
            choix = choix.child(clic(
                kit::pastille(
                    format!("pr-p{i}-{}", x.id),
                    t,
                    mien.is_some_and(|m| m.id == x.id),
                    x.nom.clone(),
                ),
                cx,
                move |this, _, cx| this.regler_profils(|p| p.donner(&q, &id), cx),
            ));
        }
        let ouvert = app
            .profils_ui
            .perimetre
            .as_ref()
            .filter(|u| u.personne.qui().est(&q.nom, q.id.as_deref()));
        let (vu, a_choisir) = resume(p.perimetre(q.qui()));
        let (clef, on) = (q.clone(), ouvert.is_some());
        s = s.child(
            ligne.child(choix).child(
                clic(
                    crate::app::bouton(
                        &format!("pr-vu-{i}"),
                        t,
                        if on { BtnKind::Default } else { BtnKind::Ghost },
                        &vu,
                    )
                    .when(a_choisir, |d| d.text_color(t.warning_text)),
                    cx,
                    move |this, w, cx| {
                        this.profils_ui.perimetre = (!on).then(|| PerimetreUi {
                            personne: clef.clone(),
                            cherche: cx
                                .new(|cx| InputState::new(w, cx).placeholder("Ajouter un dossier")),
                        })
                    },
                )
                .tooltip(ui::tip("Les dossiers que cette personne voit")),
            ),
        );
        if let Some(role) =
            q.id.as_ref()
                .filter(|_| mien.is_some_and(|m| m.droits.iter().any(|d| d.ecrit())))
                .and_then(|id| role_sans_ecriture(app, id, cx))
        {
            s = s.child(
                div()
                    .pl(px(132.))
                    .text_size(TEXT_SM)
                    .text_color(t.warning_text)
                    .child(format!(
                        "Son rôle sur le serveur, {role}, ne lui permet pas d'écrire : à changer dans Personnes"
                    )),
            );
        }
        if let Some(u) = ouvert {
            s = s.child(perimetre(app, p, u, t, cx));
        }
    }
    s
}

/// Ce que la personne voit, en deux mots ; et s'il reste à le choisir.
fn resume(p: Option<&Perimetre>) -> (String, bool) {
    let Some(p) = p else {
        return ("Toute l'entreprise".into(), false);
    };
    let compte = |n: usize, un: &'static str, des: &'static str| {
        (n > 0).then(|| reelin_socle::i18n::plural(n, un, des))
    };
    let v: Vec<String> = [
        compte(p.marques.len(), "{} marque", "{} marques"),
        compte(p.dossiers.len(), "{} dossier", "{} dossiers"),
    ]
    .into_iter()
    .flatten()
    .collect();
    match v.is_empty() {
        true => ("Dossiers à choisir".into(), true),
        false => (v.join(", "), false),
    }
}

/// Ce que la personne voit : toute l'entreprise, des marques, des dossiers choisis.
fn perimetre(
    app: &ReelinApp,
    p: &Profils,
    u: &PerimetreUi,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let q = &u.personne;
    let actuel = p.perimetre(q.qui());
    let regler = |q: &Personnel, f: fn(&mut Perimetre, &str), id: String| {
        let q = q.clone();
        move |this: &mut ReelinApp, _: &mut Window, cx: &mut Context<ReelinApp>| {
            this.regler_profils(
                |p| {
                    p.borner(&q, |x| {
                        f(x, &id);
                        Some(())
                    })
                },
                cx,
            )
        }
    };
    let tout = q.clone();
    let mut marques = div().flex().flex_wrap().gap(px(4.)).child(clic(
        kit::pastille("pr-tout".into(), t, actuel.is_none(), "Toute l'entreprise"),
        cx,
        move |this, _, cx| this.regler_profils(|p| p.borner(&tout, |_| None), cx),
    ));
    for m in app.base.marques.values() {
        marques = marques.child(clic(
            kit::pastille(
                format!("pr-m-{}", m.id),
                t,
                actuel.is_some_and(|x| x.marques.contains(&m.id)),
                m.nom.clone(),
            ),
            cx,
            regler(q, |x, id| basculer_dans(&mut x.marques, id), m.id.clone()),
        ));
    }
    // Qui voit déjà toutes les marges, ou aucun ancien dossier, n'a rien à cocher ici.
    let a_cocher = actuel.is_none()
        && p.de(q.qui()).is_some_and(|x| {
            x.droits.contains(&Droit::VoirDossiers) && !x.droits.contains(&Droit::Marges)
        });
    let anciens = a_cocher.then(|| {
        let q = q.clone();
        clic(
            div()
                .id("pr-anciens")
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .child(ui::tick_box(
                    t,
                    reelin_core::prospection::parmi(&p.marges_anciens, q.qui()),
                ))
                .child("Voir les coûts et marges des anciens dossiers"),
            cx,
            move |this, _, cx| {
                this.regler_profils(
                    |p| reelin_core::prospection::Droits::basculer(&mut p.marges_anciens, &q),
                    cx,
                )
            },
        )
    });
    let projets = app.session(cx).map(b::projects).unwrap_or_default();
    let choisi = |id: &str| actuel.is_some_and(|x| x.dossiers.contains(id));
    let nom = |x: &b::Project| format!("{} · {}", x.no, x.name);
    let mot = reelin_core::texte::fold(u.cherche.read(cx).value().trim());
    let mut dossiers = div().flex().flex_wrap().gap(px(4.));
    let proposes = projets
        .iter()
        .filter(|x| !mot.is_empty() && !choisi(&x.page.to_string()))
        .filter(|x| reelin_core::texte::fold(&nom(x)).contains(&mot))
        .take(6);
    let mut un = false;
    for x in projets
        .iter()
        .filter(|x| choisi(&x.page.to_string()))
        .chain(proposes)
    {
        un = true;
        let id = x.page.to_string();
        dossiers = dossiers.child(clic(
            kit::pastille(format!("pr-d-{id}"), t, choisi(&id), nom(x)),
            cx,
            regler(q, |x, id| basculer_dans(&mut x.dossiers, id), id.clone()),
        ));
    }
    div()
        .ml(px(132.))
        .p(px(10.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line_strong)
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(marques)
        .children(anciens)
        .child(div().w(px(260.)).child(Input::new(&u.cherche)))
        .when(un, |d| d.child(dossiers))
}

fn basculer_dans(v: &mut std::collections::BTreeSet<String>, id: &str) {
    if !v.remove(id) {
        v.insert(id.to_owned());
    }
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
