//! Les boîtes de dialogue : nouvelle piste, nouveau dossier, propositions collées ou importées,
//! réglages.

use crate::app::{ChoixClient, Dialogue, ReelinApp, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, PathPromptOptions, SharedString, Window, div, px};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM};

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    _window: &mut Window,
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
    }
    let (dx, dy) = app.dlg_decalage;
    let (titre, corps, largeur): (&str, Div, f32) = match app.dialogue.as_ref()? {
        Dialogue::NouvellePiste {
            champs,
            marque,
            erreur,
        } => {
            let mut c = div().flex().flex_col().gap(px(8.));
            for pair in champs.chunks(2) {
                let mut r = div().flex().gap(px(8.));
                for (_, st) in pair {
                    r = r.child(div().flex_1().child(Input::new(st)));
                }
                c = c.child(r);
            }
            c = c
                .child(kit::label(t, "Marque"))
                .child(choix_marque(app, t, marque.clone(), cx));
            c = c.when_some(erreur.clone(), |d, e| d.child(erreur_txt(t, e)));
            c = c.child(pied(t, cx, "Créer la piste", |this, window, cx| {
                this.creer_piste(window, cx)
            }));
            ("Nouvelle piste", c, 520.)
        }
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
                                            "Société de la prospection : elle devient cliente",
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
                .child(kit::label(t, "Projet"))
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
        Dialogue::Coller {
            texte,
            marque,
            propositions,
            rapport,
        } => {
            let mut c = div().flex().flex_col().gap(px(8.));
            c = c
                .child(kit::label(t, "Marque"))
                .child(choix_marque(app, t, marque.clone(), cx));
            if propositions.is_empty() {
                c = c
                    .child(
                        div()
                            .id("coller-aide")
                            .tooltip(ui::tip(
                                "Une ligne par personne : Prénom NOM | Poste | Société | lien LinkedIn | note. Un tableau JSON est lu aussi.",
                            ))
                            .child(kit::faint(t, "Bloc préparé par le LLM, ou fichier Excel ou CSV")),
                    )
                    .child(div().h(px(220.)).child(Textarea::new(texte)))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(clic(
                                crate::app::bouton("importer", t, BtnKind::Default, "Importer un fichier"),
                                cx,
                                |_, _, cx| choisir_fichier(cx),
                            ))
                            .child(div().flex_1())
                            .child(clic(
                                crate::app::bouton("annuler", t, BtnKind::Ghost, "Annuler"),
                                cx,
                                |this, _, _| this.dialogue = None,
                            ))
                            .child(clic(
                                crate::app::bouton("lire", t, BtnKind::Primary, "Lire le bloc"),
                                cx,
                                |this, _, cx| lire(this, None, cx),
                            )),
                    );
            } else {
                let n_ok = propositions.iter().filter(|p| p.refus.is_none()).count();
                c = c.child(kit::faint(
                    t,
                    format!(
                        "{} propositions, {} refusées par les règles. Chacune est relue avant d'entrer.",
                        propositions.len(),
                        propositions.len() - n_ok
                    ),
                ));
                let mut l = div()
                    .id("props")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(t.line)
                    .rounded(RADIUS_LG);
                for (i, p) in propositions.iter().enumerate() {
                    let refus = p.refus.clone();
                    l = l.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .px(px(12.))
                            .py(px(8.))
                            .border_b_1()
                            .border_color(t.line)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(div().font_weight(W_MEDIUM).truncate().child(format!(
                                        "{} {}",
                                        p.prenom,
                                        reelin_core::rules::nom(&p.nom)
                                    )))
                                    .child(kit::faint(
                                        t,
                                        [p.poste.as_str(), p.societe.as_str()]
                                            .into_iter()
                                            .filter(|s| !s.is_empty())
                                            .collect::<Vec<_>>()
                                            .join(" · "),
                                    )),
                            )
                            .when_some(refus.clone(), |d, r| {
                                d.child(ui::chip(t, Tone::Danger, r, false))
                            })
                            .when(refus.is_none(), |d| {
                                d.child(clic(
                                    ui::button(
                                        SharedString::from(format!("ok-{i}")),
                                        t,
                                        BtnKind::Default,
                                        true,
                                    )
                                    .child("Valider"),
                                    cx,
                                    move |this, _, cx| valider(this, i, cx),
                                ))
                                .child(clic(
                                    ui::button(
                                        SharedString::from(format!("no-{i}")),
                                        t,
                                        BtnKind::Ghost,
                                        true,
                                    )
                                    .child("Écarter"),
                                    cx,
                                    move |this, _, _| {
                                        if let Some(Dialogue::Coller { propositions, .. }) =
                                            &mut this.dialogue
                                            && i < propositions.len()
                                        {
                                            propositions.remove(i);
                                        }
                                    },
                                ))
                            }),
                    );
                }
                c = c
                    .child(l)
                    .when_some(rapport.clone(), |d, r| d.child(kit::faint(t, r)))
                    .child(div().flex().gap(px(8.)).child(div().flex_1()).child(clic(
                        crate::app::bouton("fermer", t, BtnKind::Primary, "Terminé"),
                        cx,
                        |this, _, _| this.dialogue = None,
                    )));
            }
            ("Propositions à valider", c, 620.)
        }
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
        Dialogue::Reglages { .. } => return None,
    };
    Some(
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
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
                    .w(px(largeur))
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

fn erreur_txt(t: &Tokens, e: String) -> Div {
    div().text_size(TEXT_SM).text_color(t.danger_text).child(e)
}

fn pied(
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

fn choix_marque(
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
            let base = this.base.clone();
            match &mut this.dialogue {
                Some(Dialogue::NouvellePiste { marque, .. })
                | Some(Dialogue::NouveauDossier { marque, .. }) => *marque = Some(id.clone()),
                Some(Dialogue::Coller {
                    marque,
                    propositions,
                    ..
                }) => {
                    *marque = Some(id.clone());
                    crate::import::controler(&base, &id, propositions);
                }
                _ => {}
            }
        }));
    }
    r
}

fn lire(this: &mut ReelinApp, fichier: Option<std::path::PathBuf>, cx: &mut Context<ReelinApp>) {
    let base = this.base.clone();
    let Some(Dialogue::Coller {
        texte,
        marque,
        propositions,
        rapport,
    }) = &mut this.dialogue
    else {
        return;
    };
    let mut props = match fichier {
        Some(f) => match crate::import::lire_fichier(&f) {
            Ok(p) => p,
            Err(e) => {
                *rapport = Some(format!("Fichier illisible : {e}"));
                return;
            }
        },
        None => crate::import::lire_bloc(&texte.read(cx).value()),
    };
    if props.is_empty() {
        this.toast = Some("Aucune personne reconnue.".into());
        return;
    }
    if let Some(m) = marque.as_deref() {
        crate::import::controler(&base, m, &mut props);
    }
    *propositions = props;
    *rapport = None;
}

fn valider(this: &mut ReelinApp, i: usize, cx: &mut Context<ReelinApp>) {
    let Some(Dialogue::Coller {
        marque,
        propositions,
        ..
    }) = &this.dialogue
    else {
        return;
    };
    let (Some(m), Some(p)) = (marque.clone(), propositions.get(i).cloned()) else {
        return;
    };
    let moi = this.base.moi.clone();
    let today = this.aujourdhui.clone();
    let r = crate::import::valider(&mut this.base, &p, &m, &moi, &today, maintenant());
    this.enregistrer();
    let base = this.base.clone();
    if let Some(Dialogue::Coller {
        propositions,
        rapport,
        ..
    }) = &mut this.dialogue
    {
        match r {
            Ok(_) => {
                propositions.remove(i);
                *rapport = Some(format!(
                    "{} {} ajoutée en piste.",
                    p.prenom,
                    reelin_core::rules::nom(&p.nom)
                ));
            }
            Err(e) => *rapport = Some(e.to_string()),
        }
        crate::import::controler(&base, &m, propositions);
    }
    cx.notify();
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
            this.update(cx, |this, cx| {
                lire(this, Some(p), cx);
                cx.notify();
            })
            .ok();
        }
    })
    .detach();
}
