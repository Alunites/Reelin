//! Réglages › Habillage des marques (maquette « Habillage », 19/12/2026) : pour Alunites et chaque
//! marque, le logo, la couleur des documents, la mention, le pied de page, les CGV et les polices ;
//! à droite, l'aperçu d'un devis d'exemple, à jour pendant la saisie.

use crate::app::ReelinApp;
use crate::habillage::Emplacement;
use crate::kit::{self, clic};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, ExternalPaths, SharedString, Window, div, px};
use reelin_core::facturation::{Line, LineKind, Party, Unit};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind};

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    // La couleur prise par la pipette va dans le champ (le dessin a la fenêtre, pas la pipette).
    if let Some(u) = app.habillage_ui.as_mut()
        && let Some(c) = u.pipette_prise.take()
    {
        let champ = u.couleur.clone();
        champ.update(cx, |i, cx| i.set_value(reelin_pipette::hex(c), window, cx));
    }
    let Some((marque, h)) = app.habillage_saisi(cx) else {
        return div();
    };
    let Some(ui_h) = app.habillage_ui.as_ref() else {
        return div();
    };
    let (couleur_in, mention_in, pied_in, cgv_in, propres) = (
        ui_h.couleur.clone(),
        ui_h.mention.clone(),
        ui_h.pied.clone(),
        ui_h.cgv.clone(),
        ui_h.cgv_propres,
    );
    let (pipette_vue, pipette_focus) = (ui_h.pipette_vue, ui_h.pipette_focus.clone());
    // Le champ de la couleur et sa pipette (Mac : la loupe du système ; Windows : la couleur
    // sous la souris, prise par Entrée).
    let couleur_ligne = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(div().flex_1().child(Input::new(&couleur_in)))
        .when(reelin_pipette::MODE != reelin_pipette::Mode::Aucune, |d| {
            d.child(
                clic(
                    div()
                        .id("hab-pipette")
                        .size(px(28.))
                        .flex_none()
                        .rounded(RADIUS_MD)
                        .border_1()
                        .border_color(t.line_strong)
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|d| d.bg(t.surface_hover))
                        .child(reelin_socle::ui::icon("drop", 14., t.text_muted)),
                    cx,
                    |this, window, cx| this.habillage_pipette(window, cx),
                )
                .tooltip(ui::tip(match reelin_pipette::MODE {
                    reelin_pipette::Mode::SousLaSouris => {
                        "Pipette : pointez la couleur à l'écran, puis Entrée (Échap : annuler)"
                    }
                    _ => "Pipette : prendre une couleur à l'écran",
                })),
            )
        });
    let pipette_en_cours = pipette_vue.map(|rgb| {
        let mut d = div()
            .id("hab-pipette-vue")
            .flex()
            .items_center()
            .gap(px(8.))
            .p(px(6.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(t.focus)
            .on_key_down(cx.listener(|this, e: &gpui_kit::KeyDownEvent, _, cx| {
                match e.keystroke.key.as_str() {
                    "enter" => this.habillage_pipette_fin(true, cx),
                    "escape" => this.habillage_pipette_fin(false, cx),
                    _ => {}
                }
            }))
            .child(
                div()
                    .size(px(22.))
                    .rounded(RADIUS_SM)
                    .border_1()
                    .border_color(t.line_strong)
                    .when_some(rgb, |d, c| {
                        d.bg(gpui_kit::rgb(
                            (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2]),
                        ))
                    }),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .child(rgb.map(reelin_pipette::hex).unwrap_or_else(|| "—".into())),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child("Entrée : prendre · Échap : annuler"),
            );
        if let Some(f) = &pipette_focus {
            d = d.track_focus(f);
        }
        d
    });
    // Les marques, Alunites d'abord.
    let mut marques: Vec<(String, String, String)> = app
        .base
        .marques
        .values()
        .map(|m| (m.id.clone(), m.nom.clone(), m.couleur.clone()))
        .collect();
    marques.sort_by_key(|a| a.1.to_lowercase());
    let mut puces = div().flex().flex_wrap().gap(px(6.));
    let puce = |id: Option<String>, nom: String, couleur: String, on: bool| {
        div()
            .id(SharedString::from(format!(
                "hab-m-{}",
                id.as_deref().unwrap_or("alunites")
            )))
            .h(px(28.))
            .px(px(10.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(if on { t.accent_text } else { t.line })
            .when(on, |d| d.bg(t.accent_soft))
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .child(
                div()
                    .size(px(10.))
                    .rounded_full()
                    .bg(kit::brand_color(t, &couleur)),
            )
            .child(nom)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.habillage_choisir(id.clone(), window, cx);
            }))
    };
    puces = puces.child(
        puce(
            None,
            "Par défaut".into(),
            app.base.reglages.habillage.couleur.clone(),
            marque.is_none(),
        )
        .tooltip(ui::tip(
            "Maison mère : documents sans marque, CGV par défaut",
        )),
    );
    for (id, nom, couleur) in marques {
        let on = marque.as_deref() == Some(id.as_str());
        puces = puces.child(puce(Some(id), nom, couleur, on));
    }
    // Le logo.
    let logo = h.logo.as_deref().and_then(|id| app.image(id));
    let survol = t.accent_soft;
    let vignette = div()
        .id("hab-logo-zone")
        .tooltip(ui::tip(
            "Glissez ici un logo (PNG, JPEG ou SVG) ou une police",
        ))
        .drag_over::<ExternalPaths>(move |d, _, _, _| d.bg(survol))
        .on_drop(cx.listener(|this, p: &ExternalPaths, _, cx| {
            cx.stop_propagation();
            this.habillage_glisses(p.paths().to_vec(), Emplacement::Police, cx)
        }))
        .w(px(160.))
        .h(px(80.))
        .flex_none()
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(t.line_strong)
        .bg(gpui_kit::white())
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .child(match &logo {
            Some(p) => gpui_kit::img(reelin_socle::screens::bill_apercu::image_de(p))
                .max_w(px(150.))
                .max_h(px(70.))
                .into_any_element(),
            None => div()
                .text_size(TEXT_SM)
                .text_color(gpui_kit::hsla(0., 0., 0.55, 1.))
                .child("Aucun logo")
                .into_any_element(),
        });
    let champ = |nom: &'static str, aide: &'static str, el: gpui_kit::AnyElement| {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .id(SharedString::from(format!("hab-l-{nom}")))
                    .child(kit::label(t, nom))
                    .tooltip(ui::tip(aide)),
            )
            .child(el)
    };
    let logo_boutons = boutons(Emplacement::Logo, logo.is_some(), "logo", t, cx);
    let polices = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(police(
            app,
            Emplacement::Police,
            "Texte",
            h.police.as_ref(),
            "police",
            t,
            cx,
        ))
        .child(police(
            app,
            Emplacement::PoliceTitres,
            "Titres",
            h.police_titres.as_ref(),
            "police-titres",
            t,
            cx,
        ));
    let enregistrer = clic(
        crate::app::bouton("hab-enregistrer", t, BtnKind::Primary, "Enregistrer"),
        cx,
        |this, _, cx| this.habillage_enregistrer(cx),
    );
    let cgv_choix = |propre: bool, texte: String| {
        let on = propres == propre;
        div()
            .id(SharedString::from(format!("hab-cgv-{propre}")))
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(28.))
            .cursor_pointer()
            .child(
                div()
                    .size(px(14.))
                    .rounded_full()
                    .border_1()
                    .border_color(if on { t.accent_text } else { t.line_strong })
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(on, |d| {
                        d.child(div().size(px(6.)).rounded_full().bg(t.accent_text))
                    }),
            )
            .child(texte)
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(u) = this.habillage_ui.as_mut() {
                    u.cgv_propres = propre;
                }
                cx.notify();
            }))
    };
    let nom_marque = marque
        .as_deref()
        .and_then(|id| app.base.marques.get(id))
        .map(|m| m.nom.clone());
    let mut form = div()
        .id("hab-form")
        // Un fichier glissé n'importe où sur le formulaire : rangé selon son type (19/12/2026).
        .drag_over::<ExternalPaths>(move |d, _, _, _| d.rounded(RADIUS_LG).bg(survol))
        .on_drop(cx.listener(|this, p: &ExternalPaths, _, cx| {
            this.habillage_glisses(p.paths().to_vec(), Emplacement::Police, cx)
        }))
        .w(px(470.))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(puces)
        .child(
            div()
                .flex()
                .gap(px(14.))
                .items_start()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(kit::label(t, "Logo"))
                        .child(vignette)
                        .child(logo_boutons),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(champ(
                            "Couleur des documents",
                            "#RRVVBB : filet sous l'en-tête, titres des sections ; vide : la couleur de la marque",
                            couleur_ligne.into_any_element(),
                        ))
                        .children(pipette_en_cours)
                        .child(champ(
                            "Mention",
                            "Imprimée sous le logo et en pied de page",
                            Input::new(&mention_in).into_any_element(),
                        )),
                ),
        )
        .child(champ(
            "Pied de page",
            "Après la mention, en bas de chaque page ; la ligne légale suit",
            Input::new(&pied_in).into_any_element(),
        ));
    // Les CGV : celles d'Alunites, ou celles de la marque.
    form = form.child(kit::label(t, "Conditions générales de vente"));
    if let Some(n) = &nom_marque {
        form = form
            .child(cgv_choix(false, "Celles d'Alunites".into()))
            .child(cgv_choix(true, format!("Propres à {n}")));
    }
    if marque.is_none() || propres {
        form = form.child(
            div()
                .id("hab-cgv")
                .child(Textarea::new(&cgv_in))
                .tooltip(ui::tip("Imprimées à la suite de chaque devis et facture")),
        );
    }
    form = form
        .child(kit::label(t, "Polices"))
        .child(polices)
        .child(
            div()
                .id("hab-polices-aide")
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child("Texte, puis titres et totaux. Sans elles : Geist")
                .tooltip(ui::tip("Une police sans accents, sans « € », ou dont la licence interdit de l'intégrer n'est pas employée")),
        )
        .child(
            div()
                .p(px(12.))
                .rounded(RADIUS_MD)
                .bg(t.surface_raised)
                .border_1()
                .border_color(t.line)
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().font_weight(ui::W_STRONG).child("Mentions légales d'Alunites"))
                .child(kit::faint(
                    t,
                    "Raison sociale, forme, capital, SIREN, TVA, adresse et RIB : Dossiers › Réglages de facturation › Entreprise et mentions, pour toutes les marques",
                )),
        )
        .child(div().flex().justify_end().child(enregistrer));
    // L'aperçu : un devis d'exemple avec l'habillage saisi.
    let couleur_marque = marque
        .as_deref()
        .and_then(|id| app.base.marques.get(id))
        .map(|m| m.couleur.clone())
        .unwrap_or_default();
    let mut doc = app.pour_document(&h, &couleur_marque, None);
    doc.marque = marque
        .as_deref()
        .and_then(|id| app.base.marques.get(id))
        .map(|m| m.nom.clone())
        .unwrap_or_default();
    let settings = app.cleis.as_ref().and_then(|c| match &c.read(cx).phase {
        reelin_socle::app::Phase::Main(s) => Some(reelin_socle::billing::settings(s)),
        _ => None,
    });
    reelin_socle::screens::bill_apercu::declarer(&doc.polices, cx);
    let apercu = settings.map(|st| exemple(&st, &doc, 430.));
    div()
        .flex()
        .gap(px(24.))
        .items_start()
        .child(form)
        .when_some(apercu, |d, a| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(kit::label(t, "Aperçu du devis"))
                    .child(div().rounded(px(2.)).shadow_lg().child(a)),
            )
        })
}

/// « Choisir… » et « Retirer » d'un emplacement.
fn boutons(e: Emplacement, a: bool, id: &str, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    div()
        .flex()
        .gap(px(6.))
        .child(
            clic(
                crate::app::bouton(
                    &format!("hab-{id}-choisir"),
                    t,
                    BtnKind::Default,
                    "Choisir…",
                ),
                cx,
                move |this, _, cx| this.habillage_deposer(e, cx),
            )
            .tooltip(ui::tip(match e {
                Emplacement::Logo => "PNG, JPEG ou SVG, 4 Mo au plus",
                _ => "TrueType ou OpenType ; sa licence doit permettre de l'intégrer dans un PDF",
            })),
        )
        .when(a, |d| {
            d.child(clic(
                crate::app::bouton(&format!("hab-{id}-retirer"), t, BtnKind::Ghost, "Retirer"),
                cx,
                move |this, _, cx| this.habillage_retirer(e, cx),
            ))
        })
}

/// Une police : son nom, ce que dit sa licence, et ses boutons.
fn police(
    app: &ReelinApp,
    e: Emplacement,
    nom: &'static str,
    id: Option<&String>,
    cle: &str,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> impl IntoElement {
    let f = id.and_then(|i| app.base.fichiers.get(i));
    let etat = match f.map(|f| f.integrable) {
        None => None,
        Some(Some(false)) => Some(("Licence : intégration interdite", t.danger_text)),
        Some(_) => Some(("Intégrable", t.success_text)),
    };
    let nom_fichier = f.map(|f| f.nom.clone()).unwrap_or_else(|| "Geist".into());
    let survol = t.accent_soft;
    div()
        .id(SharedString::from(format!("hab-{cle}-zone")))
        .px(px(6.))
        .mx(px(-6.))
        .rounded(RADIUS_MD)
        // Une police glissée sur sa ligne va à cet emplacement (19/12/2026).
        .drag_over::<ExternalPaths>(move |d, _, _, _| d.bg(survol))
        .on_drop(cx.listener(move |this, p: &ExternalPaths, _, cx| {
            cx.stop_propagation();
            this.habillage_glisses(p.paths().to_vec(), e, cx)
        }))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(div().w(px(60.)).text_color(t.text_muted).child(nom))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(nom_fichier),
        )
        .when_some(etat, |d, (txt, c)| {
            d.child(div().text_size(TEXT_SM).text_color(c).child(txt))
        })
        .child(boutons(e, f.is_some(), cle, t, cx))
}

/// Un devis d'exemple, sa première page, avec l'habillage `h`.
fn exemple(
    st: &reelin_core::facturation::Settings,
    h: &reelin_socle::screens::billing::Habillage,
    largeur: f32,
) -> Div {
    let client = Party {
        name: "Client Exemple SA".into(),
        person: "Claire MORAND".into(),
        address: "4 rue de l'Exemple\n75002 Paris".into(),
        ..Default::default()
    };
    let ligne = |kind: LineKind, d: &str, q: i64, p: i64, u: Unit| Line {
        kind,
        description: d.into(),
        qty: q,
        price: p,
        unit: u,
        vat: st.vat_rate,
        ..Default::default()
    };
    let lignes = vec![
        ligne(LineKind::Section, "Tournage", 0, 0, Unit::Day),
        ligne(LineKind::Text, "Réalisation", 2000, 95_000, Unit::Day),
        ligne(LineKind::Text, "Chef opérateur", 2000, 75_000, Unit::Day),
        ligne(LineKind::Section, "Post-production", 0, 0, Unit::Day),
        ligne(LineKind::Text, "Montage", 4000, 60_000, Unit::Day),
    ];
    let money = |c: i64| reelin_socle::format::money_cents(c, &st.currency);
    let qty = |q: i64| reelin_socle::billing::qty_text(q);
    let unit = |u: Unit| {
        match u {
            Unit::Day => "jour",
            Unit::Hour => "heure",
            Unit::Flat => "forfait",
        }
        .to_owned()
    };
    let pct = |p: u32| reelin_socle::billing::pct_text(p);
    let pied = [h.mention.as_str(), h.pied.as_str()]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let p = reelin_docs::facture::Printed {
        title: "Devis".into(),
        number: "D-2027-0001",
        date: "2 janv. 2027".into(),
        when: "Valable jusqu'au 1 févr. 2027".into(),
        company: st,
        client: &client,
        lines: &lignes,
        labels: reelin_docs::facture::Labels {
            client: "Client".into(),
            description: "Description".into(),
            unit: "Unité".into(),
            qty: "Qté".into(),
            price: "Prix unitaire".into(),
            discount: "Remise".into(),
            total: "Total HT".into(),
            excl: "Total HT".into(),
            vat: "TVA".into(),
            incl: "Total TTC".into(),
            page: "Page".into(),
            siren: "SIREN".into(),
            vat_number: "Numéro de TVA".into(),
            iban: "IBAN".into(),
            remise: "Remise commerciale".into(),
            apres_remise: "Total HT après remise".into(),
            options: "Options non comprises".into(),
            offert: "Offert".into(),
            sous_total: "Sous-total".into(),
            en_option: "en option".into(),
            excl_court: "HT".into(),
        },
        notes: "",
        mentions: vec![],
        currency: &st.currency,
        money: &money,
        qty: &qty,
        unit: &unit,
        pct: &pct,
        en_tete: Some(reelin_docs::facture::EnTete {
            logo: h.logo.clone(),
            polices: [h.polices[0].as_deref(), h.polices[1].as_deref()],
            mention: &h.mention,
            couleur: h.couleur,
            dossier: "Dossier 6010 · Responsable : Sam".into(),
            pied,
            legal: [
                st.legal_name.clone(),
                st.legal_form.clone(),
                if st.siren.is_empty() {
                    String::new()
                } else {
                    format!("SIREN {}", st.siren)
                },
            ]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
            cgv: "",
            emetteur: "Émetteur".into(),
            cgv_titre: "Conditions générales de vente".into(),
            marque_de: reelin_socle::screens::bill_docs::marque_de(st, &h.marque, true),
            capital: String::new(),
            rcs: if st.rcs.is_empty() {
                String::new()
            } else {
                format!("RCS {}", st.rcs)
            },
        }),
        remise: 0,
        objet: "",
        introduction: "",
    };
    let pages = reelin_docs::facture::pages(&p);
    reelin_socle::screens::bill_apercu::page(&pages, 0, largeur)
}
