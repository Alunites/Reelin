//! Reelin : importer et exporter le catalogue (D-75, maquettes « CatalogueImport » et
//! « CatalogueExport » validées le 21/12/2026).
//!
//! Import : le fichier est lu et comparé au catalogue ; la page montre ajouts, modifications,
//! inchangées, absentes et refus, chaque ligne cochable, avant d'écrire. Rien n'est supprimé ;
//! l'import entier s'annule par Ctrl+Z. Export : JSON complet, ou Excel ou CSV à plat.

use super::billing::*;
use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::VersCleis;
use crate::catalogue::{self as k, Catalogue};
use crate::catalogue_fichiers::{self as fx, EchangeUi, Format, ImportEnCours};
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, PathPromptOptions, SharedString, div, px};
use reelin_core::catalogue_echange::{self as ech, Changement, Choix, Sorte, Source};
use reelin_core::facturation::{Rates, uid};

fn carte(t: &Tokens) -> Div {
    div()
        .p(px(14.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface)
        .flex()
        .flex_col()
        .gap(px(8.))
}

fn petit(t: &Tokens, s: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .whitespace_normal()
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .child(s.into())
}

/// Le nom de l'entreprise montrée, pour l'origine d'un export et le nom du fichier.
fn entreprise(s: &Session) -> String {
    let n = b::settings(s).legal_name.trim().to_owned();
    match (n.is_empty(), s.essai) {
        (true, true) => "Bac à sable".into(),
        (true, false) => "Reelin".into(),
        (false, _) => n,
    }
}

/// « catalogue-bac-a-sable-2026-12-21.json ».
fn nom_fichier(s: &Session, f: Format) -> String {
    let slug: String = reelin_core::texte::fold(&entreprise(s))
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let (a, m, j) = reelin_core::jours::ymd(super::commun::today());
    format!("catalogue-{slug}-{a}-{m:02}-{j:02}.{}", f.extension())
}

fn choix(s: &Session) -> Choix {
    let e = &s.billing.ui.cat_echange;
    let dossier = s
        .billing
        .ui
        .cat_choix
        .clone()
        .filter(|d| d != k::ARCHIVES && e.seulement_dossier);
    Choix {
        dossier,
        archivees: e.archivees,
        historique: e.historique && e.format == Format::Json,
    }
}

pub fn page(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let e = &s.billing.ui.cat_echange;
    let export = e.exporter;
    let onglet = |id: &'static str, nom: &'static str, on: bool, exp: bool| {
        seg_option(id, t, on)
            .when(on, |d| d.bg(t.surface_active))
            .child(nom)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.cat_echange_maj(cx, |e| e.exporter = exp);
            }))
            .test_support()
    };
    let tete = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .text_size(TEXT_LG)
                .font_weight(W_STRONG)
                .child(if export {
                    "Exporter le catalogue"
                } else {
                    "Importer dans le catalogue"
                }),
        )
        .child(div().text_color(t.text_faint).child(entreprise(s)))
        .child(div().flex_1())
        .child(
            div()
                .p(px(2.))
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(t.line)
                .bg(t.bg)
                .flex()
                .gap(px(2.))
                .child(onglet("cat-onglet-import", "Importer", !export, false))
                .child(onglet("cat-onglet-export", "Exporter", export, true)),
        );
    let corps = if export {
        page_export(s, t, cx)
    } else {
        page_import(s, t, cx)
    };
    // Le contenu posé en absolu : ses textes longs n'élargissent pas la page.
    div().size_full().relative().child(
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .px(px(16.))
                    .pt(px(14.))
                    .pb(px(10.))
                    .child(tete),
            )
            .child(
                div()
                    .id("cat-echange")
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(16.))
                    .pb(px(16.))
                    .child(corps),
            ),
    )
}

fn coche(
    id: impl Into<SharedString>,
    t: &Tokens,
    on: bool,
    texte: impl Into<SharedString>,
    actif: bool,
) -> gpui_kit::Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(px(8.))
        .when(actif, |d| d.cursor_pointer())
        .when(!actif, |d| d.opacity(0.5))
        .child(tick_box(t, on))
        .child(texte.into())
}

fn page_export(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let e = &s.billing.ui.cat_echange;
    let r = b::rates(s);
    let c = k::catalogue(s);
    let dossier = s
        .billing
        .ui
        .cat_choix
        .clone()
        .filter(|d| d != k::ARCHIVES)
        .and_then(|d| c.dossier(&d).map(|x| x.nom.clone()));
    let format_carte = |id: &'static str,
                        f: Format,
                        titre: &'static str,
                        texte: &'static str,
                        note: &'static str,
                        cx: &mut Context<SocleApp>| {
        let on = e.format == f || f == Format::Excel && e.format == Format::Csv;
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .p(px(14.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(if on { t.focus } else { t.line })
            .bg(if on { t.accent_soft } else { t.surface })
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(tick_box(t, on))
                    .child(div().font_weight(W_STRONG).child(titre))
                    .when(f == Format::Excel, |d| {
                        d.child(div().flex_1()).child(
                            div()
                                .p(px(2.))
                                .rounded(RADIUS_MD)
                                .border_1()
                                .border_color(t.line)
                                .bg(t.bg)
                                .flex()
                                .gap(px(2.))
                                .child(
                                    seg_option("cat-exp-xlsx", t, e.format == Format::Excel)
                                        .when(e.format == Format::Excel, |d| d.bg(t.surface_active))
                                        .child("Excel")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.cat_echange_maj(cx, |e| e.format = Format::Excel)
                                        })),
                                )
                                .child(
                                    seg_option("cat-exp-csv", t, e.format == Format::Csv)
                                        .when(e.format == Format::Csv, |d| d.bg(t.surface_active))
                                        .child("CSV")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.cat_echange_maj(cx, |e| e.format = Format::Csv)
                                        })),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .w_full()
                    .whitespace_normal()
                    .text_color(t.text)
                    .child(texte),
            )
            .child(petit(t, note).w_full().whitespace_normal())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.cat_echange_maj(cx, |e| {
                    if !(f == Format::Excel && e.format == Format::Csv) {
                        e.format = f
                    }
                })
            }))
            .test_support()
    };
    let total = r.activities.len();
    let json = e.format == Format::Json;
    let contenu = carte(t)
        .child(
            div()
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_faint)
                .child("Contenu"),
        )
        .child(
            coche(
                "cat-exp-tout",
                t,
                !e.seulement_dossier || dossier.is_none(),
                format!(
                    "Tout le catalogue · {total} activité{}, {} dossier{}",
                    if total > 1 { "s" } else { "" },
                    c.dossiers.len(),
                    if c.dossiers.len() > 1 { "s" } else { "" }
                ),
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.cat_echange_maj(cx, |e| e.seulement_dossier = false)
            })),
        )
        .child(
            coche(
                "cat-exp-dossier",
                t,
                e.seulement_dossier && dossier.is_some(),
                match &dossier {
                    Some(d) => format!("Seulement le dossier ouvert ({d})"),
                    None => "Seulement le dossier ouvert (aucun dossier choisi)".into(),
                },
                dossier.is_some(),
            )
            .when(dossier.is_some(), |d| {
                d.on_click(cx.listener(|this, _, _, cx| {
                    this.cat_echange_maj(cx, |e| e.seulement_dossier = true)
                }))
            }),
        )
        .child(div().h(px(4.)))
        .child(
            coche(
                "cat-exp-archivees",
                t,
                e.archivees,
                "Avec les activités archivées",
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.cat_echange_maj(cx, |e| e.archivees = !e.archivees)
            })),
        )
        .child(
            coche(
                "cat-exp-historique",
                t,
                e.historique && json,
                "Avec l'historique des prix",
                json,
            )
            .when(json, |d| {
                d.on_click(cx.listener(|this, _, _, cx| {
                    this.cat_echange_maj(cx, |e| e.historique = !e.historique)
                }))
            }),
        )
        .child(petit(
            t,
            "Le coût des personnes n'est pas exporté ici (réservé aux administrateurs). Le fichier \
             ne contient ni client, ni dossier, ni devis.",
        ));
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .w_full()
                .flex()
                .gap(px(12.))
                .child(format_carte(
                    "cat-exp-json",
                    Format::Json,
                    "JSON, complet",
                    "Tout le catalogue, fidèle : dossiers et sous-dossiers, activités, codes, prix \
                     et coûts objectifs, textes FR et EN, marques, archivées.",
                    "Pour passer d'une organisation à l'autre (bac à sable vers la vraie), puis les \
                     mises à jour.",
                    cx,
                ))
                .child(format_carte(
                    "cat-exp-tableau",
                    Format::Excel,
                    "Tableau",
                    "Une ligne par activité : code, dossier, nom, unité, prix HT, coût objectif, \
                     nom EN, texte du devis. Pour retoucher les prix à la main, puis réimporter.",
                    "Les marques, les textes anglais des devis et l'historique ne passent que par \
                     le JSON.",
                    cx,
                )),
        )
        .child(contenu)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(petit(t, nom_fichier(s, e.format)))
                .child(div().flex_1())
                .child(
                    button("cat-exp-enregistrer", t, BtnKind::Primary, false)
                        .child(icon("download", 14., t.primary_ink))
                        .child("Enregistrer sous…")
                        .on_click(cx.listener(|this, _, _, cx| this.cat_exporter(cx)))
                        .test_support(),
                ),
        )
}

fn page_import(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let e = &s.billing.ui.cat_echange;
    let cur = b::settings(s).currency;
    let money = |v: Option<i64>| v.map(|x| b::exact(x, &cur)).unwrap_or_else(|| "—".into());
    let choisir = |id: &'static str, texte: &'static str, primaire: bool| {
        button(
            id,
            t,
            if primaire {
                BtnKind::Primary
            } else {
                BtnKind::Ghost
            },
            !primaire,
        )
        .child(icon(
            "upload",
            14.,
            if primaire {
                t.primary_ink
            } else {
                t.text_muted
            },
        ))
        .child(texte)
        .on_click(cx.listener(|this, _, _, cx| this.cat_choisir_import(cx)))
        .test_support()
    };
    let Some(im) = &e.import else {
        return div().flex().flex_col().gap(px(12.)).child(
            carte(t)
                .child(div().font_weight(W_STRONG).child("Choisir un fichier"))
                .child(div().child(
                    "Un catalogue exporté par Reelin (JSON), ou un tableau Excel ou CSV avec au \
                     moins les colonnes Code et Nom.",
                ))
                .child(petit(
                    t,
                    "Rien n'est écrit avant « Importer » : vous voyez d'abord les ajouts, les \
                     modifications et les refus. L'import ne supprime rien.",
                ))
                .child(
                    div()
                        .flex()
                        .child(choisir("cat-imp-choisir", "Choisir un fichier…", true)),
                ),
        );
    };
    let p = &im.plan;
    let n_ajouts = p.compte(|s| *s == Sorte::Ajout);
    let n_modifs = p.compte(|s| matches!(s, Sorte::Modification(_)));
    let n_inch = p.compte(|s| *s == Sorte::Inchangee);
    let n_refus = p.compte(|s| matches!(s, Sorte::Refusee(_)));
    let n_dossiers = p.nouveaux_dossiers.len();
    let stat = |n: usize, titre: &'static str, sous: &'static str, couleur| {
        div()
            .flex_1()
            .p(px(12.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(t.line)
            .bg(t.surface)
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .text_size(TEXT_LG)
                    .font_weight(W_STRONG)
                    .text_color(couleur)
                    .child(n.to_string()),
            )
            .child(div().font_weight(W_MEDIUM).child(titre))
            .child(petit(t, sous))
    };
    let stats = div()
        .flex()
        .gap(px(10.))
        .child(stat(
            n_ajouts,
            "Ajouts",
            if im.source == Some(Source::Json) {
                "code repris du fichier, sinon donné par Reelin"
            } else {
                "code donné par Reelin à l'import"
            },
            t.success_text,
        ))
        .child(stat(
            n_modifs,
            "Modifications",
            "retrouvées par leur code",
            t.accent_text,
        ))
        .child(stat(n_inch, "Inchangées", "rien n'est écrit", t.text))
        .child(stat(
            p.absentes,
            "Absentes du fichier",
            "gardées : l'import ne supprime rien",
            t.text_muted,
        ))
        .child(stat(
            n_refus,
            if n_refus > 1 {
                "Lignes refusées"
            } else {
                "Ligne refusée"
            },
            "à corriger dans le fichier",
            if n_refus > 0 {
                t.danger_text
            } else {
                t.text_muted
            },
        ));
    let filtre = e.filtre;
    let ftab = |cle: &'static str, nom: String| {
        seg_option(
            SharedString::from(format!("cat-imp-f-{cle}")),
            t,
            filtre == cle,
        )
        .when(filtre == cle, |d| d.bg(t.surface_active))
        .child(nom)
        .on_click(cx.listener(move |this, _, _, cx| this.cat_echange_maj(cx, |e| e.filtre = cle)))
        .test_support()
    };
    let filtres = div().flex().child(
        div()
            .p(px(2.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(t.line)
            .bg(t.bg)
            .flex()
            .gap(px(2.))
            .child(ftab("modif", format!("Modifications {n_modifs}")))
            .child(ftab("ajout", format!("Ajouts {n_ajouts}")))
            .child(ftab("dossiers", format!("Dossiers {n_dossiers} nouveaux")))
            .child(ftab("refus", format!("Refusées {n_refus}")))
            .child(ftab("inchangee", format!("Inchangées {n_inch}"))),
    );
    let cols = [
        col(34.),
        col(100.),
        FILL,
        num(170.),
        num(150.),
        num(70.),
        col(230.),
    ];
    let mut liste = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &[
            "",
            "Code",
            "Activité",
            "Prix HT",
            "Coût objectif",
            "Marge",
            "Aussi",
        ],
    ));
    let fleche = |avant: Option<i64>, apres: Option<i64>| -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(div().text_color(t.text_faint).child(money(avant)))
            .child(div().text_color(t.text_faint).child("→"))
            .child(div().font_weight(W_MEDIUM).child(money(apres)))
    };
    if filtre == "dossiers" {
        for d in &p.nouveaux_dossiers {
            liste = liste.child(
                div()
                    .h(px(36.))
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(t.line)
                    .child(cell(cols[0], icon("folderPlus", 14., t.success_text)))
                    .child(cell(FILL, d.clone())),
            );
        }
        if p.nouveaux_dossiers.is_empty() {
            liste = liste.child(div().py(px(12.)).child(petit(t, "Aucun dossier à créer.")));
        }
    }
    let mut montrees = 0;
    for (i, l) in p.lignes.iter().enumerate() {
        let dans = matches!(
            (&l.sorte, filtre),
            (Sorte::Modification(_), "modif")
                | (Sorte::Ajout, "ajout")
                | (Sorte::Refusee(_), "refus")
                | (Sorte::Inchangee, "inchangee")
        );
        if !dans {
            continue;
        }
        montrees += 1;
        if let Sorte::Refusee(raison) = &l.sorte {
            let quoi = if l.source.nom.is_empty() {
                String::new()
            } else {
                format!("« {} » ", l.source.nom)
            };
            liste = liste.child(
                div()
                    .my(px(4.))
                    .p(px(10.))
                    .rounded(RADIUS_MD)
                    .bg(t.danger_bg)
                    .flex()
                    .gap(px(8.))
                    .child(icon("warn", 14., t.danger_text))
                    .child(
                        div()
                            .flex_1()
                            .text_color(t.danger_text)
                            .child(format!("Ligne {} {quoi}refusée : {raison}.", l.ligne)),
                    ),
            );
            continue;
        }
        let a = &l.source;
        let (mut prix_el, mut cout_el): (Div, Div) =
            (div().child(money(a.prix())), div().child(money(a.cout)));
        let mut aussi: Vec<String> = vec![];
        let mut chemin = a.dossier.clone();
        if let Sorte::Modification(ch) = &l.sorte {
            for x in ch {
                match x {
                    Changement::Prix(av, ap) => prix_el = fleche(*av, *ap),
                    Changement::Cout(av, ap) => cout_el = fleche(*av, *ap),
                    Changement::Nom(av, _) => aussi.push(format!("Renommée (avant : {av})")),
                    Changement::Dossier(av, ap) => {
                        chemin = format!(
                            "{} → {}",
                            if av.is_empty() { "Sans dossier" } else { av },
                            if ap.is_empty() { "Sans dossier" } else { ap }
                        );
                        aussi.push("Change de dossier".into());
                    }
                    Changement::Unite(_, u) => {
                        aussi.push(format!("Unité : {}", ech::unite_texte(*u)))
                    }
                    Changement::Texte => aussi.push("Texte du devis modifié".into()),
                    Changement::Anglais => aussi.push("Textes anglais modifiés".into()),
                    Changement::Fourchette => aussi.push("Fourchette de prix modifiée".into()),
                    Changement::Options => aussi.push("Options modifiées".into()),
                    Changement::Marques => aussi.push("Marques modifiées".into()),
                    Changement::Archivee(true) => aussi.push("Archivée".into()),
                    Changement::Archivee(false) => aussi.push("Restaurée".into()),
                }
            }
            let devis = im.devis.get(i).copied().unwrap_or(0);
            if devis > 0 && ch.iter().any(|x| matches!(x, Changement::Prix(..))) {
                aussi.push(format!(
                    "{devis} devis en cours garde{} l'ancien prix",
                    if devis > 1 { "nt" } else { "" }
                ));
            }
        }
        if l.sous_le_cout {
            aussi.insert(0, "Sous le coût · décochée".into());
        }
        let mg = ech::marge_ligne(a);
        let coche = im.cochees.get(i).copied().unwrap_or(false);
        let gris = !coche || l.sorte == Sorte::Inchangee;
        liste = liste.child(
            div()
                .id(SharedString::from(format!("cat-imp-l-{i}")))
                .min_h(px(44.))
                .py(px(4.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .when(gris, |d| d.text_color(t.text_muted))
                .child(cell(
                    cols[0],
                    div().id(SharedString::from(format!("cat-imp-c-{i}"))).when(
                        l.sorte != Sorte::Inchangee,
                        |d| {
                            d.cursor_pointer()
                                .child(tick_box(t, coche))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.cat_echange_maj(cx, |e| {
                                        if let Some(c) =
                                            e.import.as_mut().and_then(|im| im.cochees.get_mut(i))
                                        {
                                            *c = !*c;
                                        }
                                    })
                                }))
                        },
                    ),
                ))
                .child(cell(
                    cols[1],
                    div().text_color(t.text_muted).child(l.code.clone()),
                ))
                .child(
                    cell(
                        cols[2],
                        div()
                            .flex()
                            .flex_col()
                            .child(div().font_weight(W_MEDIUM).child(a.nom.clone()))
                            .child(div().text_size(TEXT_XS).text_color(t.text_faint).child(
                                if chemin.is_empty() {
                                    "Sans dossier".to_owned()
                                } else {
                                    chemin
                                },
                            )),
                    )
                    .whitespace_normal(),
                )
                .child(cell(cols[3], prix_el))
                .child(cell(cols[4], cout_el))
                .child(cell(
                    cols[5],
                    div()
                        .text_color(match mg {
                            Some(m) if m < 0 => t.danger_text,
                            Some(_) => t.success_text,
                            None => t.text_faint,
                        })
                        .child(mg.map(|m| format!("{m} %")).unwrap_or_else(|| "—".into())),
                ))
                .child(
                    cell(
                        cols[6],
                        div()
                            .flex()
                            .flex_col()
                            .text_size(TEXT_XS)
                            .children(aussi.into_iter().map(|x| {
                                let rouge = x.starts_with("Sous le coût");
                                div()
                                    .when(rouge, |d| d.text_color(t.danger_text))
                                    .when(!rouge, |d| d.text_color(t.warning_text))
                                    .child(x)
                            })),
                    )
                    .whitespace_normal(),
                ),
        );
    }
    if montrees == 0 && filtre != "dossiers" {
        liste = liste.child(div().py(px(12.)).child(petit(t, "Aucune ligne.")));
    }
    let a_ecrire = p
        .lignes
        .iter()
        .zip(&im.cochees)
        .filter(|(l, c)| **c && matches!(l.sorte, Sorte::Ajout | Sorte::Modification(_)))
        .count();
    let possibles = n_ajouts + n_modifs;
    let pied = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(petit(
            t,
            format!(
                "{a_ecrire} changement{} coché{} sur {possibles}. Historique des prix tenu pour \
                 chaque prix changé. Annulable par Ctrl+Z.",
                if a_ecrire > 1 { "s" } else { "" },
                if a_ecrire > 1 { "s" } else { "" },
            ),
        ))
        .child(div().flex_1())
        .child(
            button("cat-imp-annuler", t, BtnKind::Ghost, false)
                .child("Annuler")
                .on_click(
                    cx.listener(|this, _, _, cx| this.cat_echange_maj(cx, |e| e.import = None)),
                )
                .test_support(),
        )
        .child(
            button("cat-imp-importer", t, BtnKind::Primary, false)
                .when(a_ecrire == 0 && n_dossiers == 0, |d| d.opacity(0.5))
                .child(format!(
                    "Importer {a_ecrire} changement{}",
                    if a_ecrire > 1 { "s" } else { "" }
                ))
                .on_click(cx.listener(|this, _, _, cx| this.cat_importer(cx)))
                .test_support(),
        );
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            carte(t).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(icon("file", 16., t.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(div().font_weight(W_MEDIUM).child(im.fichier.clone()))
                            .child(petit(t, im.resume.clone())),
                    )
                    .child(choisir("cat-imp-autre", "Choisir un autre fichier…", false)),
            ),
        )
        .child(stats)
        .child(filtres)
        .child(liste)
        .child(pied)
}

impl SocleApp {
    /// Change l'état de l'écran « Importer, exporter ».
    pub fn cat_echange_maj(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut EchangeUi)) {
        if let Some(s) = self.session() {
            f(&mut s.billing.ui.cat_echange);
        }
        cx.notify();
    }

    /// Demande où enregistrer, puis exporte.
    pub fn cat_exporter(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else {
            return;
        };
        let format = s.billing.ui.cat_echange.format;
        let e = ech::exporter(
            &b::rates(s),
            &k::catalogue(s),
            &choix(s),
            &entreprise(s),
            cleis_core::now(),
        );
        let nom = nom_fichier(s, format);
        if let Err(e) = self.exporter("catalogue".into(), cx) {
            self.toast(e, cx);
            return;
        }
        let dir = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(|d| d.to_path_buf()))
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(&nom));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(chemin))) = rx.await {
                this.update(cx, |this, cx| {
                    let msg = match fx::ecrire(&e, format, &chemin) {
                        Ok(n) => format!(
                            "{n} activité{} exportée{} : {}",
                            if n > 1 { "s" } else { "" },
                            if n > 1 { "s" } else { "" },
                            chemin.display()
                        ),
                        Err(e) => format!("Export impossible : {e}"),
                    };
                    this.toast(msg, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    /// Choisit le fichier à importer, le lit et montre le plan.
    pub fn cat_choisir_import(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Importer dans le catalogue".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.cat_lire_import(&p, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Lit un fichier et prépare son plan (aussi pour les essais).
    pub fn cat_lire_import(&mut self, chemin: &std::path::Path, cx: &mut Context<Self>) {
        let lu = match fx::lire(chemin) {
            Ok(l) => l,
            Err(e) => {
                self.toast(format!("Fichier illisible : {e}"), cx);
                return;
            }
        };
        let Some(s) = self.session() else {
            return;
        };
        let r = b::rates(s);
        let c = k::catalogue(s);
        let plan = ech::planifier(&r, &c, &lu.activites, &lu.dossiers, lu.source);
        let devis = plan
            .lignes
            .iter()
            .map(|l| {
                l.id.as_deref()
                    .map(|id| k::devis_en_cours(s, id))
                    .unwrap_or(0)
            })
            .collect();
        let filtre = if plan.compte(|s| matches!(s, Sorte::Modification(_))) > 0 {
            "modif"
        } else if plan.compte(|s| *s == Sorte::Ajout) > 0 {
            "ajout"
        } else if plan.compte(|s| matches!(s, Sorte::Refusee(_))) > 0 {
            "refus"
        } else {
            "inchangee"
        };
        let e = &mut s.billing.ui.cat_echange;
        e.exporter = false;
        e.filtre = filtre;
        e.import = Some(ImportEnCours {
            fichier: chemin
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            resume: lu.resume,
            source: Some(lu.source),
            cochees: plan.lignes.iter().map(|l| l.cochee).collect(),
            devis,
            plan,
        });
        cx.notify();
    }

    /// Écrit les lignes cochées (un pas de Ctrl+Z).
    pub fn cat_importer(&mut self, cx: &mut Context<Self>) {
        let Some(im) = self
            .session()
            .and_then(|s| s.billing.ui.cat_echange.import.clone())
        else {
            return;
        };
        let mut bilan = None;
        self.billing_do(cx, |s| {
            let mut r = b::rates(s);
            let mut c = k::catalogue(s);
            let qui = k::qui(s);
            let bi = ech::appliquer(
                &mut r,
                &mut c,
                &im.plan,
                &im.cochees,
                cleis_core::now(),
                &qui,
                &mut uid,
            );
            if bi.ajouts + bi.modifications + bi.dossiers == 0 {
                bilan = Some(bi);
                return Ok(());
            }
            let quoi = format!("Import de {}", im.fichier);
            b::save_all(
                s,
                |s, ws| {
                    ws.push(b::was::<Rates>(s, "main", r.space.c()));
                    b::write(s, r)?;
                    ws.push(b::was::<Catalogue>(s, "main", c.space.c()));
                    b::write(s, c)
                },
                &quoi,
            )?;
            bilan = Some(bi);
            Ok(())
        });
        let Some(bi) = bilan else {
            return;
        };
        let pl = |n: usize| if n > 1 { "s" } else { "" };
        let mut v = vec![];
        if bi.ajouts > 0 {
            v.push(format!("{} ajout{}", bi.ajouts, pl(bi.ajouts)));
        }
        if bi.modifications > 0 {
            v.push(format!(
                "{} modification{}",
                bi.modifications,
                pl(bi.modifications)
            ));
        }
        if bi.dossiers > 0 {
            v.push(format!(
                "{} dossier{} créé{}",
                bi.dossiers,
                pl(bi.dossiers),
                pl(bi.dossiers)
            ));
        }
        let msg = if v.is_empty() {
            "Rien à importer".to_owned()
        } else {
            format!("Catalogue importé : {}. Ctrl+Z pour annuler.", v.join(", "))
        };
        if let Some(s) = self.session() {
            s.billing.ui.cat_echange.import = None;
        }
        self.toast(msg, cx);
        self.bill_go(View::Rates, cx);
    }
}
