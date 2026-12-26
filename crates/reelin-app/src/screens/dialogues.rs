//! Les boîtes de dialogue : leur cadre, et le nouveau dossier.

use crate::app::{ChoixClient, Dialogue, ReelinApp};
use crate::kit::{self, clic};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, Window, div, px};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM};

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Option<AnyElement> {
    // Les clients proposés, calculés avant de lire la boîte (ils demandent la facturation).
    let proposes = match &app.dialogue {
        Some(Dialogue::NouveauDossier {
            recherche,
            client: None,
            ..
        }) => {
            let q = recherche.read(cx).value().to_string();
            app.clients_proposes(&q, cx)
        }
        _ => vec![],
    };
    let numero = match &app.dialogue {
        Some(Dialogue::NouveauDossier { .. }) => app.numero_suivant(cx),
        _ => None,
    };
    if app.dialogue.is_none() {
        app.dlg_decalage = (0., 0.);
        app.dlg_geste = None;
        app.calendrier = app.calendrier.take().filter(|_| app.piste.is_some());
    }
    let (dx, dy) = app.dlg_decalage;
    let (titre, corps, largeur): (&str, Div, f32) = match app.dialogue.as_ref()? {
        Dialogue::NouveauDossier {
            recherche,
            client,
            titre,
            marque,
            etape,
            piste,
            erreur,
        } => {
            let sous = piste
                .as_ref()
                .and_then(|p| app.base.pistes.get(p))
                .map(|l| format!("Depuis la piste de {}", app.base.nom_personne(&l.personne)));
            let mut c = div().flex().flex_col().gap(px(8.));
            if let Some(s) = sous {
                c = c.child(kit::faint(t, s));
            }
            c = c.child(kit::label(t, "Client"));
            match client {
                Some(ch) => {
                    let (nom, prospect) = match ch {
                        ChoixClient::Facturation(_, n) => (n.clone(), false),
                        ChoixClient::Prospection(n) => (n.clone(), true),
                    };
                    c = c.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .h(px(32.))
                            .px(px(10.))
                            .rounded(RADIUS_MD)
                            .border_1()
                            .border_color(t.focus)
                            .bg(t.accent_soft)
                            .child(div().flex_1().font_weight(W_MEDIUM).child(nom))
                            .when(prospect, |d| {
                                d.child(
                                    div()
                                        .id("devient-client")
                                        .tooltip(ui::tip(
                                            "Société de la prospection : elle deviendra cliente à son premier devis signé",
                                        ))
                                        .child(ui::chip(t, Tone::Auto, "prospection", false)),
                                )
                            })
                            .child(clic(
                                ui::icon_button("client-x", t, "x", true),
                                cx,
                                |this, _, _| {
                                    if let Some(Dialogue::NouveauDossier { client, .. }) =
                                        &mut this.dialogue
                                    {
                                        *client = None;
                                    }
                                },
                            )),
                    );
                }
                None => {
                    c = c.child(Input::new(recherche));
                    let mut l = div()
                        .flex()
                        .flex_col()
                        .border_1()
                        .border_color(t.line)
                        .rounded(RADIUS_LG)
                        .overflow_hidden();
                    let q = recherche.read(cx).value().trim().to_string();
                    for (i, (ch, deja)) in proposes.iter().enumerate() {
                        let (nom, prospect) = match ch {
                            ChoixClient::Facturation(_, n) => (n.clone(), false),
                            ChoixClient::Prospection(n) => (n.clone(), true),
                        };
                        let ch2 = ch.clone();
                        let el = div()
                            .id(SharedString::from(format!("cl-{i}")))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .h(px(32.))
                            .px(px(10.))
                            .border_b_1()
                            .border_color(t.line)
                            .hover(|d| d.bg(t.surface_hover))
                            .child(div().flex_1().truncate().child(nom))
                            .when(*deja, |d| d.child(ui::chip(t, Tone::Ok, "client", false)))
                            .when(prospect, |d| {
                                d.child(ui::chip(t, Tone::Auto, "prospection", false))
                            });
                        l = l.child(clic(el, cx, move |this, window, cx| {
                            if let Some(Dialogue::NouveauDossier { client, titre, .. }) =
                                &mut this.dialogue
                            {
                                *client = Some(ch2.clone());
                                titre.update(cx, |s, cx| s.focus(window, cx));
                            }
                        }));
                    }
                    if !q.is_empty()
                        && !proposes.iter().any(|(c, _)| {
                            cleis_core::text::fold(c.nom()) == cleis_core::text::fold(&q)
                        })
                    {
                        let nom = q.clone();
                        let el = div()
                            .id("cl-nouveau")
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .h(px(32.))
                            .px(px(10.))
                            .hover(|d| d.bg(t.surface_hover))
                            .text_color(t.accent_text)
                            .child(format!("Nouveau client : {q}"));
                        l = l.child(clic(el, cx, move |this, window, cx| {
                            if let Some(Dialogue::NouveauDossier { client, titre, .. }) =
                                &mut this.dialogue
                            {
                                *client = Some(ChoixClient::Prospection(nom.clone()));
                                titre.update(cx, |s, cx| s.focus(window, cx));
                            }
                        }));
                    }
                    c = c.child(l);
                }
            }
            let etape = *etape;
            let mut choix = div()
                .flex()
                .gap(px(2.))
                .p(px(2.))
                .bg(t.bg)
                .border_1()
                .border_color(t.line_strong)
                .rounded(RADIUS_MD);
            for (i, e) in [
                reelin_core::Etape::AvantVente,
                reelin_core::Etape::AppelOffres,
                reelin_core::Etape::Production,
            ]
            .into_iter()
            .enumerate()
            {
                let on = e == etape;
                choix = choix.child(clic(
                    div()
                        .id(SharedString::from(format!("etape-{i}")))
                        .h(px(22.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .rounded(RADIUS_SM)
                        .text_color(if on { t.text } else { t.text_muted })
                        .when(on, |d| d.bg(t.surface_active))
                        .child(e.libelle()),
                    cx,
                    move |this, _, _| {
                        if let Some(Dialogue::NouveauDossier { etape, .. }) = &mut this.dialogue {
                            *etape = e;
                        }
                    },
                ));
            }
            let action = match numero {
                Some(n) => format!("Créer le dossier {n}"),
                None => "Créer le dossier".to_owned(),
            };
            c = c
                .child(kit::label(t, "Nom du dossier"))
                .child(Input::new(titre))
                .child(kit::label(t, "Étape"))
                .child(div().flex().child(choix))
                .child(kit::label(t, "Marque"))
                .child(choix_marque(app, t, marque.clone(), cx))
                .when_some(erreur.clone(), |d, e| d.child(erreur_txt(t, e)))
                .child(pied(t, cx, &action, |this, window, cx| {
                    this.creer_dossier(window, cx)
                }));
            let mut tete = div().flex().items_center().gap(px(10.));
            if let Some(n) = numero {
                tete = tete
                    .child(
                        div()
                            .id("dlg-numero")
                            .h(px(36.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .rounded(RADIUS_MD)
                            .bg(t.surface_active)
                            .text_size(px(22.))
                            .font_weight(ui::W_STRONG)
                            .child(n.to_string())
                            .tooltip(ui::tip(
                                "Numéro suivant du compteur unique ; il ne changera plus",
                            )),
                    )
                    .child(kit::faint(t, "Numéro de dossier"));
            }
            (
                "Créer un dossier",
                div().flex().flex_col().gap(px(12.)).child(tete).child(c),
                480.,
            )
        }
        Dialogue::Ajouter(ui) => super::ajouter::corps(app, ui, t, cx),
        Dialogue::Rejointe { id, nom, habituel } => {
            let id = id.clone();
            let c = div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(ui::icon("check", 16., t.success_text))
                        .child(div().font_weight(ui::W_STRONG).child(nom.clone())),
                )
                .child(div().text_color(t.text_muted).child(if *habituel {
                    "Reelin redémarre pour l'ouvrir, avec votre mot de passe habituel. Rien de cette organisation ne reste sur ce poste."
                } else {
                    "Reelin redémarre pour l'ouvrir : vous choisirez alors un mot de passe. Rien de cette organisation ne reste sur ce poste."
                }))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(div().flex_1())
                        .child(
                            clic(
                                crate::app::bouton("rejointe-tard", t, BtnKind::Ghost, "Plus tard"),
                                cx,
                                |this, _, _| this.dialogue = None,
                            )
                            .tooltip(ui::tip(
                                "Elle attend dans Organisations et connexions ; le code d'invitation expire",
                            )),
                        )
                        .child(clic(
                            crate::app::bouton(
                                "rejointe-ouvrir",
                                t,
                                BtnKind::Primary,
                                "Ouvrir maintenant",
                            ),
                            cx,
                            move |this, _, cx| this.ouvrir_coffre(&id, cx),
                        )),
                );
            ("Invitation acceptée", c, 420.)
        }
        Dialogue::Objectif(ui) => super::objectifs::corps(app, ui, t, cx),
        Dialogue::Suite(ui) => super::suites::suite(app, ui, t, cx),
        Dialogue::Courriel(ui) => super::courriel::corps(app, ui, t, cx),
        Dialogue::Raconter(ui) => super::raconter::corps(app, ui, t, cx),
        Dialogue::PlusTard(ui) => super::relations::plus_tard_corps(app, ui, t, cx),
        Dialogue::Rappel(ui) => super::relations::rappel_corps(app, ui, t, cx),
        Dialogue::Exclure(ui) => super::suites::exclure(app, ui, t, cx),
        Dialogue::Effacer(ids) => super::suites::effacer(app, ids, t, cx),
        Dialogue::Lot(ui) => super::suites::lot(app, ui, t, cx),
        Dialogue::Reglages { .. } => return None,
    };
    Some(
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            // Ses pages n'ont pas la même hauteur : le haut ne bouge pas en passant de l'une à
            // l'autre.
            .when_else(
                matches!(app.dialogue, Some(Dialogue::Ajouter(_))),
                |d| d.items_start().pt(px(90.)),
                |d| d.items_center(),
            )
            .child(
                ui::scrim(t)
                    .on_mouse_move(cx.listener(glisser))
                    .on_mouse_up(gpui_kit::MouseButton::Left, cx.listener(lacher)),
            )
            .child(
                ui::dialog_box(t)
                    .on_mouse_move(cx.listener(glisser))
                    .on_mouse_up(gpui_kit::MouseButton::Left, cx.listener(lacher))
                    .relative()
                    .left(px(dx))
                    .top(px(dy))
                    .w(px(largeur).min(window.viewport_size().width - px(32.)))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .p(px(20.))
                    .child(
                        div()
                            .id("dlg-barre")
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .cursor_grab()
                            .tooltip(ui::tip("Glisser pour déplacer la fenêtre"))
                            .on_mouse_down(
                                gpui_kit::MouseButton::Left,
                                cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, _| {
                                    let (dx, dy) = this.dlg_decalage;
                                    this.dlg_geste = Some((
                                        f32::from(ev.position.x) - dx,
                                        f32::from(ev.position.y) - dy,
                                    ));
                                }),
                            )
                            .child(ui::icon("grip", 14., t.text_faint))
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(W_MEDIUM)
                                    .text_size(TEXT_LG)
                                    .child(titre),
                            )
                            .child(clic(
                                ui::icon_button("dlg-x", t, "x", true),
                                cx,
                                |this, _, _| this.dialogue = None,
                            )),
                    )
                    .child(corps),
            )
            .into_any_element(),
    )
}

/// Fenêtre déplacée à la souris (D-41) : sur le voile et sur la fenêtre, qui reçoivent les
/// mouvements (le voile arrête tout ce qui est dessous).
fn glisser(
    this: &mut ReelinApp,
    ev: &gpui_kit::MouseMoveEvent,
    _: &mut Window,
    cx: &mut Context<ReelinApp>,
) {
    if let Some((x0, y0)) = this.dlg_geste {
        this.dlg_decalage = (f32::from(ev.position.x) - x0, f32::from(ev.position.y) - y0);
        cx.notify();
    }
}

fn lacher(
    this: &mut ReelinApp,
    _: &gpui_kit::MouseUpEvent,
    _: &mut Window,
    _: &mut Context<ReelinApp>,
) {
    this.dlg_geste = None;
}

pub fn erreur_txt(t: &Tokens, e: String) -> Div {
    div().text_size(TEXT_SM).text_color(t.danger_text).child(e)
}

pub fn pied(
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
    action: &str,
    f: impl Fn(&mut ReelinApp, &mut Window, &mut Context<ReelinApp>) + 'static,
) -> Div {
    div()
        .flex()
        .gap(px(8.))
        .pt(px(4.))
        .child(div().flex_1())
        .child(clic(
            crate::app::bouton("dlg-annuler", t, BtnKind::Ghost, "Annuler"),
            cx,
            |this, _, _| this.dialogue = None,
        ))
        .child(clic(
            crate::app::bouton("dlg-ok", t, BtnKind::Primary, action),
            cx,
            f,
        ))
}

pub fn choix_marque(
    app: &ReelinApp,
    t: &Tokens,
    actuelle: Option<String>,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let mut r = div().flex().flex_wrap().gap(px(6.));
    // Une organisation neuve n'a pas encore de marque (D-55) : on la crée dans les Réglages.
    if app.base.marques.is_empty() {
        return r.child(
            clic(
                crate::app::bouton("cm-ajouter", t, BtnKind::Default, "Ajouter une marque"),
                cx,
                |this, window, cx| {
                    this.dialogue = None;
                    this.ouvrir_page_reglages(crate::screens::reglages::MARQUES, window, cx);
                },
            )
            .tooltip(ui::tip("Réglages › Marques")),
        );
    }
    for m in app.base.marques.values() {
        let on = actuelle.as_deref() == Some(m.id.as_str());
        let id = m.id.clone();
        let el = div()
            .id(SharedString::from(format!("cm-{}", m.id)))
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(28.))
            .px(px(10.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(if on { t.focus } else { t.line_strong })
            .when(on, |d| d.bg(t.accent_soft).text_color(t.accent_text))
            .child(
                div()
                    .size(px(8.))
                    .rounded_full()
                    .bg(kit::brand_color(t, &m.couleur)),
            )
            .child(m.nom.clone());
        r = r.child(clic(el, cx, move |this, _, _| {
            super::ajouter::choisir_marque(this, &id);
            if let Some(Dialogue::NouveauDossier { marque, .. }) = &mut this.dialogue {
                *marque = Some(id.clone());
            }
        }));
    }
    r
}
