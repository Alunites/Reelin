//! Dossiers : la liste par étape à gauche, le dossier ouvert avec ses pièces et ses devis.

use crate::app::{ReelinApp, maintenant};
use crate::kit::{self, clic};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};
use reelin_core::money::{acompte, euros, totaux};
use reelin_core::rules::date_courte;
use reelin_core::{Dossier, Etape, EtatDevis};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM, W_STRONG};

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let mut side = kit::sidebar(t).id("dossiers-side").overflow_y_scroll();
    for (titre, etapes) in [
        ("Avant-vente", vec![Etape::AvantVente]),
        (
            "Signés et en production",
            vec![Etape::Signe, Etape::Production],
        ),
        ("Facturés", vec![Etape::Facture]),
        ("Terminés", vec![Etape::Paye, Etape::Perdu]),
    ] {
        let mut ds: Vec<&Dossier> = app
            .base
            .dossiers
            .values()
            .filter(|d| etapes.contains(&d.etape))
            .collect();
        if ds.is_empty() {
            continue;
        }
        ds.sort_by_key(|d| std::cmp::Reverse(d.numero));
        side = side.child(kit::side_title(t, titre));
        for d in ds {
            let active = app.dossier.as_deref() == Some(d.id.as_str());
            let compte = match d.etape {
                Etape::AvantVente => Some(format!("{} %", d.probabilite)),
                Etape::Paye => Some("payé".to_owned()),
                Etape::Perdu => Some("perdu".to_owned()),
                _ => None,
            };
            let item = kit::side_item(
                format!("d-{}", d.id),
                t,
                format!("{}  {}", d.numero, d.titre),
                compte,
                None,
                active,
            );
            let id = d.id.clone();
            side = side.child(clic(item, cx, move |this, _, _| {
                this.dossier = Some(id.clone());
                this.editeur = None;
            }));
        }
    }

    let Some(did) = app
        .dossier
        .clone()
        .filter(|d| app.base.dossiers.contains_key(d))
    else {
        return div().size_full().flex().child(side).child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .child(kit::faint(t, "Aucun dossier ouvert"))
                .child(clic(
                    crate::app::bouton("d-new0", t, BtnKind::Primary, "Nouveau dossier"),
                    cx,
                    |this, window, cx| this.dialogue_nouveau_dossier(None, window, cx),
                )),
        );
    };
    let d = app.base.dossiers[&did].clone();
    let marque = d
        .marque
        .as_ref()
        .and_then(|m| app.base.marques.get(m))
        .cloned();
    let devis: Vec<reelin_core::Devis> = app
        .base
        .devis_du_dossier(&did)
        .into_iter()
        .cloned()
        .collect();
    let courant = devis
        .iter()
        .find(|v| v.etat == EtatDevis::Signe)
        .or_else(|| devis.iter().find(|v| v.etat == EtatDevis::Envoye))
        .or_else(|| devis.iter().find(|v| v.etat == EtatDevis::Brouillon))
        .cloned();
    let vendu = courant.as_ref().map(|v| totaux(v).ht).unwrap_or(0);

    // En-tête.
    let did_signe = did.clone();
    let did_devis = did.clone();
    let header = div()
        .flex()
        .items_start()
        .gap(px(12.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(kit::faint(
                    t,
                    format!(
                        "Dossier {}{}",
                        d.numero,
                        marque
                            .as_ref()
                            .map(|m| format!(" · {}", m.nom))
                            .unwrap_or_default()
                    ),
                ))
                .child(kit::heading(
                    t,
                    format!(
                        "{}{}",
                        d.titre,
                        d.societe
                            .as_deref()
                            .map(|s| format!(" · {}", app.base.nom_societe(Some(s))))
                            .unwrap_or_default()
                    ),
                )),
        )
        .child(
            div()
                .id("cleis")
                .tooltip(ui::tip(
                    "Ouvrir le même dossier dans Cleis (après le branchement au serveur)",
                ))
                .child(crate::app::bouton(
                    "d-cleis",
                    t,
                    BtnKind::Ghost,
                    "Ouvrir dans Cleis",
                )),
        )
        .child(clic(
            crate::app::bouton("d-devis", t, BtnKind::Default, "Nouveau devis"),
            cx,
            move |this, window, cx| match this.base.nouveau_devis(&did_devis, maintenant()) {
                Ok(v) => {
                    this.enregistrer();
                    this.ouvrir_editeur(&v, window, cx);
                }
                Err(e) => this.toast = Some(e.to_string()),
            },
        ))
        .when(d.etape == Etape::AvantVente, |h| {
            h.child(
                clic(
                    crate::app::bouton("d-signe", t, BtnKind::Primary, "Marquer signé"),
                    cx,
                    move |this, _, cx| {
                        let envoye = this
                            .base
                            .devis_du_dossier(&did_signe)
                            .into_iter()
                            .find(|v| v.etat == EtatDevis::Envoye)
                            .map(|v| v.id.clone());
                        match envoye {
                            Some(v) => {
                                let r = this.base.changer_etat_devis(
                                    &v,
                                    EtatDevis::Signe,
                                    maintenant(),
                                );
                                this.apres(r, cx);
                            }
                            None => this.toast = Some("Aucun devis envoyé à signer.".into()),
                        }
                    },
                )
                .tooltip(ui::tip(
                    "Le devis envoyé devient signé ; le dossier passe en production",
                )),
            )
        });

    // Étapes.
    let mut etapes = div().flex().gap(px(8.));
    let rang = Etape::SUITE.iter().position(|e| *e == d.etape);
    for (i, e) in Etape::SUITE.iter().enumerate() {
        let faite = rang.is_some_and(|r| i <= r);
        let did_e = did.clone();
        let e = *e;
        let el = div()
            .id(SharedString::from(format!("etape-{i}")))
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(6.))
            .text_size(TEXT_SM)
            .text_color(if faite { t.text } else { t.text_muted })
            .child(div().h(px(3.)).rounded(px(2.)).bg(if faite {
                t.focus
            } else {
                t.surface_active
            }))
            .child(e.libelle());
        etapes = etapes.child(clic(el, cx, move |this, _, cx| {
            if let Some(mut d) = this.base.dossiers.get(&did_e).cloned() {
                d.etape = e;
                let r = this.base.modifier_dossier(d, maintenant());
                this.apres(r, cx);
            }
        }));
    }

    // Pièces.
    let mut pieces = div()
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(32.))
                .px(px(14.))
                .bg(t.surface_active)
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(div().w(px(44.)).child("Pièce"))
                .child(div().flex_1().child("Objet"))
                .child(div().w(px(70.)).child("Date"))
                .child(div().w(px(110.)).flex().justify_end().child("Montant HT"))
                .child(div().w(px(90.)).child("État"))
                .child(div().w(px(240.))),
        );
    for v in &devis {
        let ht = totaux(v).ht;
        let ton = match v.etat {
            EtatDevis::Signe => Tone::Ok,
            EtatDevis::Envoye => Tone::Set,
            EtatDevis::Refuse => Tone::Danger,
            _ => Tone::Neutral,
        };
        let vid = v.id.clone();
        let mut actions = div().w(px(240.)).flex().justify_end().gap(px(4.));
        let petit = |id: String, label: &str, kind: BtnKind| {
            ui::button(SharedString::from(id), t, kind, true).child(label.to_owned())
        };
        match v.etat {
            EtatDevis::Brouillon => {
                let (a, b) = (vid.clone(), vid.clone());
                actions = actions
                    .child(clic(
                        petit(format!("m-{vid}"), "Modifier", BtnKind::Ghost),
                        cx,
                        move |this, window, cx| this.ouvrir_editeur(&a, window, cx),
                    ))
                    .child(clic(
                        petit(format!("e-{vid}"), "Marquer envoyé", BtnKind::Default),
                        cx,
                        move |this, _, cx| {
                            if this.editeur.as_ref().is_some_and(|e| e.devis == b)
                                && !this.enregistrer_devis(cx)
                            {
                                return;
                            }
                            this.editeur = None;
                            let r =
                                this.base
                                    .changer_etat_devis(&b, EtatDevis::Envoye, maintenant());
                            this.apres(r, cx);
                        },
                    ));
            }
            EtatDevis::Envoye => {
                let (a, b) = (vid.clone(), vid.clone());
                actions = actions
                    .child(clic(
                        petit(format!("s-{vid}"), "Signé", BtnKind::Default),
                        cx,
                        move |this, _, cx| {
                            let r =
                                this.base
                                    .changer_etat_devis(&a, EtatDevis::Signe, maintenant());
                            this.apres(r, cx);
                        },
                    ))
                    .child(clic(
                        petit(format!("r-{vid}"), "Refusé", BtnKind::Ghost),
                        cx,
                        move |this, _, cx| {
                            let r =
                                this.base
                                    .changer_etat_devis(&b, EtatDevis::Refuse, maintenant());
                            this.apres(r, cx);
                        },
                    ));
            }
            _ => {}
        }
        let p = vid.clone();
        actions = actions.child(
            clic(
                ui::icon_button(SharedString::from(format!("pdf-{vid}")), t, "printer", true),
                cx,
                move |this, _, cx| match crate::devis_pdf::enregistrer(&this.base, &p) {
                    Ok(chemin) => {
                        this.toast = Some(format!("PDF enregistré : {}", chemin.display()));
                        cx.open_url(&format!("file://{}", chemin.display()));
                    }
                    Err(e) => this.toast = Some(format!("PDF impossible : {e}")),
                },
            )
            .tooltip(ui::tip("Devis en PDF")),
        );
        let fade = matches!(v.etat, EtatDevis::Remplace | EtatDevis::Refuse);
        pieces = pieces.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(40.))
                .px(px(14.))
                .border_t_1()
                .border_color(t.line)
                .text_color(if fade { t.text_muted } else { t.text })
                .child(
                    div()
                        .id(SharedString::from(format!("k-{vid}")))
                        .w(px(44.))
                        .text_size(TEXT_XS)
                        .font_weight(W_STRONG)
                        .text_color(t.set_text)
                        .tooltip(ui::tip("Devis"))
                        .child("Dev"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(format!("{} · {}", v.numero, v.objet)),
                )
                .child(
                    div()
                        .w(px(70.))
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(date_courte(&v.date, app.annee)),
                )
                .child(div().w(px(110.)).flex().justify_end().child(euros(ht)))
                .child(
                    div()
                        .w(px(90.))
                        .flex()
                        .child(ui::chip(t, ton, v.etat.libelle(), false)),
                )
                .child(actions),
        );
    }
    for (k, texte, info) in [
        ("Cmd", "Commandes fournisseurs", "Commande fournisseur"),
        ("FcA", "Facture d'acompte", "Facture d'acompte"),
        ("FcV", "Factures de vente", "Facture de vente"),
        ("Frs", "Factures fournisseurs reçues", "Facture fournisseur"),
    ] {
        pieces = pieces.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(36.))
                .px(px(14.))
                .border_t_1()
                .border_color(t.line)
                .text_color(t.text_faint)
                .child(
                    div()
                        .id(SharedString::from(format!("k-{k}")))
                        .w(px(44.))
                        .text_size(TEXT_XS)
                        .font_weight(W_STRONG)
                        .tooltip(ui::tip(info))
                        .child(k),
                )
                .child(div().flex_1().child(format!("{texte} : prochaine version"))),
        );
    }

    // Chiffres.
    let pondere = vendu * d.probabilite as i64 / 100;
    let ac = courant.as_ref().map(acompte).unwrap_or(0);
    let chiffre = |label: &str, valeur: String, sous: String, c: Option<gpui_kit::Hsla>| {
        div()
            .flex_1()
            .p(px(14.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(t.line)
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(kit::label(t, label.to_owned()))
            .child(
                div()
                    .text_size(TEXT_XL)
                    .font_weight(W_STRONG)
                    .text_color(c.unwrap_or(t.text))
                    .child(valeur),
            )
            .child(kit::faint(t, sous))
    };
    let chiffres = div()
        .flex()
        .gap(px(12.))
        .child(chiffre(
            "Vendu",
            euros(vendu),
            courant
                .as_ref()
                .map(|v| format!("HT · {} {}", v.numero, v.etat.libelle().to_lowercase()))
                .unwrap_or_else(|| "aucun devis".into()),
            None,
        ))
        .child(chiffre(
            "Pondéré",
            euros(pondere),
            format!("{} % de probabilité", d.probabilite),
            None,
        ))
        .child(chiffre(
            "Acompte à la signature",
            euros(ac),
            courant
                .as_ref()
                .map(|v| format!("TTC · {} %", v.acompte))
                .unwrap_or_default(),
            Some(t.success_text),
        ));

    let mut center = div()
        .id("dossier-scroll")
        .flex_1()
        .min_w_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(16.))
        .px(px(24.))
        .py(px(20.))
        .child(header)
        .child(etapes);
    if let Some(ed) = editeur(app, t, cx) {
        center = center.child(ed);
    }
    center = center.child(pieces).child(chiffres);

    div()
        .size_full()
        .flex()
        .child(side)
        .child(center)
        .child(suivi(app, t, &d, window, cx))
}

fn editeur(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let e = app.editeur.as_ref()?;
    let v = app.base.devis.get(&e.devis)?;
    let tt = totaux(v);
    let mut lignes = div().flex().flex_col().gap(px(6.)).child(
        div()
            .flex()
            .gap(px(8.))
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(div().flex_1().child("Prestation"))
            .child(div().w(px(70.)).child("Quantité"))
            .child(div().w(px(110.)).child("Prix unitaire HT"))
            .child(div().w(px(60.)).child("TVA %"))
            .child(div().w(px(28.))),
    );
    for (i, [lib, q, p, tva]) in e.lignes.iter().enumerate() {
        lignes = lignes.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().child(Input::new(lib)))
                .child(div().w(px(70.)).child(Input::new(q)))
                .child(div().w(px(110.)).child(Input::new(p)))
                .child(div().w(px(60.)).child(Input::new(tva)))
                .child(clic(
                    ui::icon_button(SharedString::from(format!("del-l-{i}")), t, "x", true),
                    cx,
                    move |this, _, _| {
                        if let Some(e) = &mut this.editeur
                            && i < e.lignes.len()
                        {
                            e.lignes.remove(i);
                        }
                    },
                )),
        );
    }
    Some(
        div()
            .p(px(16.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(t.focus)
            .bg(t.surface)
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_weight(W_MEDIUM)
                            .child(format!("Devis {}", v.numero)),
                    )
                    .child(ui::chip(t, Tone::Neutral, "Brouillon", false))
                    .child(div().flex_1())
                    .child(kit::faint(
                        t,
                        format!("{} HT · {} TTC", euros(tt.ht), euros(tt.ttc)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(div().flex_1().child(Input::new(&e.objet)))
                    .child(
                        div()
                            .id("acompte")
                            .w(px(140.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .tooltip(ui::tip("Acompte demandé à la signature, en %"))
                            .child(kit::faint(t, "Acompte"))
                            .child(Input::new(&e.acompte)),
                    ),
            )
            .child(lignes)
            .when_some(e.erreur.clone(), |d, err| {
                d.child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.danger_text)
                        .child(err),
                )
            })
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(clic(
                        crate::app::bouton("ed-ligne", t, BtnKind::Ghost, "Ajouter une ligne"),
                        cx,
                        |this, window, cx| this.ajouter_ligne(window, cx),
                    ))
                    .child(div().flex_1())
                    .child(clic(
                        crate::app::bouton("ed-fermer", t, BtnKind::Ghost, "Fermer"),
                        cx,
                        |this, _, _| this.editeur = None,
                    ))
                    .child(clic(
                        crate::app::bouton("ed-ok", t, BtnKind::Primary, "Enregistrer"),
                        cx,
                        |this, _, cx| {
                            if this.enregistrer_devis(cx) {
                                this.toast = Some("Devis enregistré".into());
                            }
                        },
                    )),
            ),
    )
}

fn suivi(
    app: &ReelinApp,
    t: &Tokens,
    d: &Dossier,
    _window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> impl IntoElement {
    let contact = d
        .contact
        .as_deref()
        .map(|c| app.base.nom_personne(c))
        .unwrap_or_default();
    let mut proba = div().flex().items_center().gap(px(4.));
    for delta in [-10i16, 10] {
        let did = d.id.clone();
        proba = proba.child(clic(
            ui::button(
                SharedString::from(format!("p{delta}")),
                t,
                BtnKind::Ghost,
                true,
            )
            .child(if delta < 0 { "−" } else { "+" }),
            cx,
            move |this, _, cx| {
                if let Some(mut d) = this.base.dossiers.get(&did).cloned() {
                    d.probabilite = (d.probabilite as i16 + delta).clamp(0, 100) as u8;
                    let r = this.base.modifier_dossier(d, maintenant());
                    this.apres(r, cx);
                }
            },
        ));
    }
    let did = d.id.clone();
    let mut col = kit::panel(t, 300.)
        .child(kit::label(t, "Suivi commercial"))
        .child(kit::facts(
            t,
            vec![
                ("Client", app.base.nom_societe(d.societe.as_deref()), None),
                ("Contact", contact, None),
                ("Responsable", d.responsable.clone(), None),
                (
                    "Signature visée",
                    d.signature_visee
                        .as_deref()
                        .map(|s| date_courte(s, app.annee))
                        .unwrap_or_default(),
                    None,
                ),
                (
                    "Prochaine action",
                    match &d.echeance {
                        Some(e) => format!("{}, {}", d.action, date_courte(e, app.annee)),
                        None => d.action.clone(),
                    },
                    d.echeance
                        .as_ref()
                        .filter(|e| e.as_str() <= app.aujourdhui.as_str())
                        .map(|_| t.warning_text),
                ),
            ],
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .child(
                    div()
                        .w(px(104.))
                        .text_color(t.text_muted)
                        .child("Probabilité"),
                )
                .child(div().w(px(40.)).child(format!("{} %", d.probabilite)))
                .child(proba),
        )
        .child(kit::label(t, "Historique"));
    let mut h = div().flex().flex_col().gap(px(8.));
    for e in app
        .base
        .historique(|e| e.dossier.as_deref() == Some(did.as_str()))
        .into_iter()
        .take(14)
    {
        h = h.child(
            div()
                .flex()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .child(div().flex_none().child(date_courte(&e.date, app.annee)))
                .child(div().text_color(t.text_muted).child(e.texte.clone())),
        );
    }
    col = col.child(h);
    col
}
