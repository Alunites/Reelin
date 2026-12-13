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
            c = c
                .child(kit::label(t, "Projet"))
                .child(Input::new(titre))
                .child(kit::label(t, "Marque"))
                .child(choix_marque(app, t, marque.clone(), cx))
                .when_some(erreur.clone(), |d, e| d.child(erreur_txt(t, e)))
                .child(pied(t, cx, "Ouvrir le dossier", |this, _, cx| {
                    this.creer_dossier(cx)
                }));
            ("Nouveau dossier", c, 480.)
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
        Dialogue::Societe { champs, erreur, .. } => {
            let mut c = div().flex().flex_col().gap(px(8.));
            for (k, e) in champs {
                let lib = match *k {
                    "nom" => "Nom",
                    "ville" => "Ville",
                    "secteur" => "Secteur",
                    "siren" => "SIREN",
                    "site" => "Site",
                    _ => "Note",
                };
                c = c.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .w(px(90.))
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .child(lib),
                        )
                        .child(div().flex_1().child(Input::new(e))),
                );
            }
            c = c
                .when_some(erreur.clone(), |d, e| d.child(erreur_txt(t, e)))
                .child(pied(t, cx, "Enregistrer", |this, _, cx| {
                    this.enregistrer_societe(cx)
                }));
            ("Société", c, 460.)
        }
        Dialogue::Reglages {
            premier,
            dormant,
            moi,
            marques,
            nouvelle,
            erreur,
            reinit,
        } => {
            let reinit = *reinit;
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
                .child(
                    clic(
                        crate::app::bouton("rg-fact", t, BtnKind::Ghost, "Réglages de facturation"),
                        cx,
                        |this, _, cx| {
                            this.dialogue = None;
                            this.onglet = crate::app::Onglet::Ventes;
                            if let Some(c) = this.cleis.clone() {
                                c.update(cx, |app, cx| {
                                    if let Some(s) = app.session() {
                                        s.tab = reelin_socle::app::Tab::Settings;
                                        s.settings_page = "Billing";
                                    }
                                    cx.notify();
                                });
                            }
                        },
                    )
                    .tooltip(ui::tip(
                        "Entreprise, SIREN, TVA, IBAN, numérotation des pièces, mentions",
                    )),
                )
                .child(kit::label(t, "Version"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .child(format!("Reelin {}", env!("CARGO_PKG_VERSION"))),
                        )
                        .child(clic(
                            crate::app::bouton("rg-maj", t, BtnKind::Default, "Rechercher une mise à jour"),
                            cx,
                            |this, _, cx| this.rechercher_version(cx),
                        )),
                )
                .child(kit::label(t, "Données de test"))
                .child(if reinit {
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
                                if let Some(Dialogue::Reglages { reinit, .. }) = &mut this.dialogue {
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
                                if let Some(Dialogue::Reglages { reinit, .. }) = &mut this.dialogue {
                                    *reinit = true;
                                }
                            },
                        )
                        .tooltip(ui::tip(
                            "Pistes, contacts, dossiers, devis et factures de ce poste : effacés, puis remplacés par les données fictives",
                        )),
                    )
                })
                .when_some(erreur.clone(), |d, e| d.child(erreur_txt(t, e)))
                .child(pied(t, cx, "Enregistrer", |this, _, cx| {
                    this.enregistrer_reglages(cx)
                }));
            ("Réglages", c, 480.)
        }
    };
    Some(
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(ui::scrim(t))
            .child(
                ui::dialog_box(t)
                    .w(px(largeur))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .p(px(20.))
                    .child(
                        div()
                            .flex()
                            .items_center()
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
