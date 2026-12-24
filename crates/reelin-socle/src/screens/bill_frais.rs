//! Notes de frais : le dialogue (justificatif, qui a payé, ventilation de la TVA), les frais d'un
//! dossier face à la provision du devis, et le remboursement. Calculs : `reelin_core::frais`.

use super::billing::*;
use crate::app::{Session, SocleApp};
use crate::billing::{self as b, VersCleis, VersReelin};
use crate::theme::*;
use crate::ui::*;
use cleis_core::PageId;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, ExternalPaths, SharedString, div, px};
use reelin_core::facturation::*;
use reelin_core::frais::{self, Frais, LigneFrais, Recup};

/// Une liste du dialogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choix {
    PayePar,
    Categorie,
    Dossier,
    Taux(usize),
    Recup(usize),
}

/// La note en cours de saisie ; rien n'est écrit avant « Enregistrer ».
#[derive(Clone, Debug, Default)]
pub struct Saisie {
    pub note: Purchase,
    /// Les montants se tapent hors taxes.
    pub ht: bool,
    /// Le justificatif choisi, pas encore rangé.
    pub fichier: Option<(String, Vec<u8>)>,
}

const TAUX: [(&str, Option<u32>); 6] = [
    ("20 %", Some(2000)),
    ("10 %", Some(1000)),
    ("5,5 %", Some(550)),
    ("2,1 %", Some(210)),
    ("Aucune", Some(0)),
    ("Je ne sais pas", None),
];

fn nom_taux(t: Option<u32>) -> String {
    TAUX.iter()
        .find(|x| x.1 == t)
        .map(|x| x.0.to_owned())
        .unwrap_or_else(|| b::pct_text(t.unwrap_or(0)))
}

fn montant(v: i64) -> String {
    crate::format::money_cents(v, "EUR")
}

/// Le nom de qui a payé.
pub fn payeur(s: &Session, f: &Frais) -> String {
    match f.paye_par {
        Some(m) => b::member(s, m.c()).0,
        None => "L'entreprise".into(),
    }
}

fn lignes_de(p: &mut Purchase) -> &mut Vec<LigneFrais> {
    &mut p.frais.get_or_insert_with(Frais::default).lignes
}

/// La note telle qu'elle est tapée.
fn lu(s: &Session, cx: &gpui_kit::App) -> Saisie {
    let ui = &s.billing.ui;
    let mut x = ui.frais.clone().unwrap_or_default();
    let texte = |k: &str| {
        let k = format!("dlg.fr.{k}");
        ui.boxes.map.contains_key(&k).then(|| ui.text(&k, cx))
    };
    if let Some(v) = texte("fournisseur") {
        x.note.supplier_name = v.trim().to_owned();
    }
    if let Some(v) = texte("numero") {
        x.note.number = v.trim().to_owned();
    }
    if let Some(d) = texte("date").and_then(|v| lire_jour(&v)) {
        x.note.date = d;
    }
    if let (Some(v), Some(f)) = (texte("marge"), x.note.frais.as_mut()) {
        f.marge = b::parse_pct(&v).unwrap_or(0);
    }
    let categorie = x.note.category.clone();
    let ht = x.ht;
    for (i, l) in lignes_de(&mut x.note).iter_mut().enumerate() {
        if let Some(v) = texte(&format!("l.{i}.libelle")) {
            let v = v.trim();
            if v != l.libelle {
                l.libelle = v.to_owned();
                frais::suivre_libelle(l, &categorie);
            }
        }
        if let Some(v) = texte(&format!("l.{i}.montant")) {
            let n = b::parse_cents(&v).unwrap_or(0);
            let montre = if ht { l.ht() } else { l.ttc };
            if n != montre {
                l.ttc = if ht { frais::ttc_de(n, l.taux) } else { n };
            }
        }
    }
    frais::reporter(&mut x.note);
    x
}

pub fn options(s: &Session, c: Choix) -> Vec<(String, String, Option<&'static str>, bool)> {
    let Some(x) = &s.billing.ui.frais else {
        return vec![];
    };
    let f = x.note.frais.clone().unwrap_or_default();
    match c {
        Choix::PayePar => {
            let mut v = vec![(
                String::new(),
                "L'entreprise (carte, virement)".to_owned(),
                Some("briefcase"),
                f.paye_par.is_none(),
            )];
            if let Some(etat) = s.org.as_ref().and_then(|o| o.state.as_ref()) {
                v.extend(etat.members.iter().map(|m| {
                    (
                        m.id.to_string(),
                        m.name.clone(),
                        Some("user"),
                        f.paye_par == Some(m.id.r()),
                    )
                }));
            }
            v
        }
        Choix::Categorie => frais::CATEGORIES
            .iter()
            .map(|c| {
                (
                    c.nom.to_owned(),
                    c.nom.to_owned(),
                    None,
                    x.note.category == c.nom,
                )
            })
            .collect(),
        Choix::Dossier => {
            let mut v = vec![(
                String::new(),
                "Frais généraux".to_owned(),
                None,
                x.note.project.is_none(),
            )];
            v.extend(b::projects(s).into_iter().map(|p| {
                (
                    p.page.to_string(),
                    if p.no.is_empty() {
                        p.name.clone()
                    } else {
                        format!("{} · {}", p.no, p.name)
                    },
                    None,
                    x.note.project == Some(p.page.r()),
                )
            }));
            v
        }
        Choix::Taux(i) => TAUX
            .iter()
            .enumerate()
            .map(|(n, (nom, t))| {
                (
                    n.to_string(),
                    (*nom).to_owned(),
                    None,
                    f.lignes.get(i).is_some_and(|l| l.taux == *t),
                )
            })
            .collect(),
        Choix::Recup(i) => Recup::TOUS
            .iter()
            .enumerate()
            .map(|(n, r)| {
                (
                    n.to_string(),
                    r.nom().to_owned(),
                    None,
                    f.lignes.get(i).is_some_and(|l| l.recup == *r),
                )
            })
            .collect(),
    }
}

fn case(l: &str, t: &Tokens, el: AnyElement) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(l.to_owned()),
        )
        .child(el)
}

fn depot(x: &Saisie, t: &Tokens, cx: &mut Context<SocleApp>) -> AnyElement {
    let nom = x
        .fichier
        .as_ref()
        .map(|f| f.0.clone())
        .or_else(|| x.note.file.as_ref().map(|f| f.1.clone()));
    let bg = t.accent_soft;
    let vide = nom.is_none();
    div()
        .id("frais-justificatif")
        .h(px(56.))
        .px(px(12.))
        .rounded(RADIUS_MD)
        .border_1()
        .when(vide, |d| d.border_dashed())
        .border_color(t.line_strong)
        .flex()
        .items_center()
        .gap(px(8.))
        .text_color(if vide { t.text_muted } else { t.text })
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(icon(
            if vide { "upload" } else { "file" },
            16.,
            t.text_muted,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .child(nom.unwrap_or_else(|| "Justificatif : photo, PDF ou e-mail".into())),
        )
        .when(!vide, |d| {
            d.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child("Remplacer"),
            )
        })
        .tooltip(tip("Glissez le fichier ici, ou cliquez pour le choisir"))
        .drag_over::<ExternalPaths>(move |d, _, _, _| d.bg(bg))
        .on_drop(cx.listener(|this, p: &ExternalPaths, _, cx| {
            if let Some(p) = p.paths().first() {
                this.bill_frais_fichier(p.clone(), cx);
            }
        }))
        .on_click(cx.listener(|this, _, _, cx| this.bill_frais_choisir(cx)))
        .test_support()
        .into_any_element()
}

/// Le contenu du dialogue.
pub fn corps(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let base = s.billing.ui.frais.clone().unwrap_or_default();
    let x = lu(s, cx);
    let f = x.note.frais.clone().unwrap_or_default();
    let boite = |k: String, v: &str, ph: &'static str, droite: bool| {
        field_box(s, format!("dlg.fr.{k}"), v, ph, t, droite)
    };
    let rang = || div().flex().gap(px(10.));
    let regle = frais::categorie(&x.note.category).map_or("", |c| c.regle);
    let mut saisie = vec![];
    for (n, nom) in ["Je saisis le TTC", "Je saisis le HT"]
        .into_iter()
        .enumerate()
    {
        let on = x.ht == (n == 1);
        saisie.push(
            seg_option(SharedString::from(format!("frais-s-{n}")), t, on)
                .px(px(10.))
                .child(nom)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.bill_frais_regler(move |x| x.ht = n == 1, cx)
                }))
                .test_support()
                .into_any_element(),
        );
    }
    let col = |w: f32| div().w(px(w)).flex_none();
    let tete = |d: Div, l: &'static str| d.text_size(TEXT_XS).text_color(t.text_muted).child(l);
    let mut table = div().flex().flex_col().gap(px(6.)).child(
        rang()
            .child(tete(div().flex_1(), "Ligne"))
            .child(tete(col(96.), if x.ht { "HT" } else { "TTC" }))
            .child(tete(col(112.), "Taux"))
            .child(tete(col(70.), "TVA"))
            .child(tete(col(150.), "TVA récupérable"))
            .child(col(24.)),
    );
    let seule = f.lignes.len() == 1;
    for (i, l) in f.lignes.iter().enumerate() {
        let tape = base
            .note
            .frais
            .as_ref()
            .and_then(|f| f.lignes.get(i))
            .cloned()
            .unwrap_or_default();
        let v = if base.ht { tape.ht() } else { tape.ttc };
        let v = if v == 0 { String::new() } else { montant(v) };
        table = table.child(
            rang()
                .items_center()
                .child(div().flex_1().min_w_0().child(boite(
                    format!("l.{i}.libelle"),
                    &tape.libelle,
                    if x.note.category == "Hébergement" {
                        "Chambre, petit-déjeuner…"
                    } else {
                        "Libellé"
                    },
                    false,
                )))
                .child(col(96.).child(boite(format!("l.{i}.montant"), &v, "0,00", true)))
                .child(col(112.).child(select(
                    format!("frais-taux-{i}"),
                    s,
                    t,
                    nom_taux(l.taux),
                    Field::Frais(Choix::Taux(i)),
                    cx,
                )))
                .child(col(70.).text_right().child(montant(l.tva())))
                .child(col(150.).child(if l.tva() == 0 && l.taux.is_some() {
                    div()
                        .text_color(t.text_muted)
                        .child("Sans TVA")
                        .into_any_element()
                } else {
                    select(
                        format!("frais-recup-{i}"),
                        s,
                        t,
                        if l.a_verifier() {
                            Recup::Doute.nom().to_owned()
                        } else {
                            l.recup.nom().to_owned()
                        },
                        Field::Frais(Choix::Recup(i)),
                        cx,
                    )
                }))
                .child(col(24.).when(!seule, |d| {
                    d.child(
                        icon_button(SharedString::from(format!("frais-l-x-{i}")), t, "x", true)
                            .tooltip(tip("Retirer la ligne"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.bill_frais_regler(
                                    move |x| {
                                        lignes_de(&mut x.note).remove(i);
                                    },
                                    cx,
                                )
                            }))
                            .test_support(),
                    )
                })),
        );
    }
    let resume = |l: &str, v: String, fort: bool| {
        div()
            .flex()
            .justify_between()
            .when(fort, |d| d.font_weight(W_STRONG))
            .when(!fort, |d| d.text_color(t.text_muted))
            .child(l.to_owned())
            .child(v)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(depot(&x, t, cx))
        .child(
            rang()
                .child(case(
                    "Fournisseur",
                    t,
                    boite(
                        "fournisseur".into(),
                        &base.note.supplier_name,
                        "Hôtel, restaurant, loueur…",
                        false,
                    ),
                ))
                .child(case(
                    "Date",
                    t,
                    date_box(s, "dlg.fr.date", base.note.date, t, cx),
                ))
                .child(case(
                    "N° du justificatif",
                    t,
                    boite("numero".into(), &base.note.number, "Facultatif", false),
                )),
        )
        .child(
            rang()
                .child(case(
                    "Payé par",
                    t,
                    select(
                        "frais-paye-par",
                        s,
                        t,
                        payeur(s, &f),
                        Field::Frais(Choix::PayePar),
                        cx,
                    ),
                ))
                .child(case(
                    "Catégorie",
                    t,
                    select(
                        "frais-categorie",
                        s,
                        t,
                        x.note.category.clone(),
                        Field::Frais(Choix::Categorie),
                        cx,
                    ),
                ))
                .child(case(
                    "Dossier",
                    t,
                    select(
                        "frais-dossier",
                        s,
                        t,
                        if x.note.project.is_some() {
                            b::project_name(s, x.note.project.c())
                        } else {
                            "Frais généraux".into()
                        },
                        Field::Frais(Choix::Dossier),
                        cx,
                    ),
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(
                    div()
                        .flex_1()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .whitespace_normal()
                        .child(regle),
                )
                .child(slide_seg("frais-saisie", t, usize::from(x.ht), saisie)),
        )
        .child(table)
        .child(
            div().flex().child(
                button("frais-l-plus", t, BtnKind::Ghost, true)
                    .child(icon("plus", 14., t.text_muted))
                    .child("Un autre taux")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.bill_frais_regler(
                            |x| {
                                let l = frais::ligne_de(&x.note.category);
                                lignes_de(&mut x.note).push(l);
                            },
                            cx,
                        )
                    }))
                    .test_support(),
            ),
        )
        .child(
            div()
                .p(px(10.))
                .rounded(RADIUS_MD)
                .bg(t.chrome)
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(resume("Total TTC", montant(f.ttc()), true))
                .child(resume("TVA récupérable", montant(f.recuperable()), false))
                .child(resume("Coût pour le dossier", montant(x.note.excl), false))
                .when(f.a_verifier(), |d| {
                    d.child(
                        div()
                            .id("frais-a-verifier")
                            .mt(px(4.))
                            .child(chip(t, Tone::Warn, "TVA à vérifier", false))
                            .tooltip(tip(
                                "Comptée comme non récupérable, et signalée dans l'export des achats",
                            )),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    switch("frais-refacturer", t, x.note.rebill)
                        .flex_none()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.bill_frais_regler(|x| x.note.rebill = !x.note.rebill, cx)
                        }))
                        .test_support(),
                )
                .child(div().flex_1().child("Refacturer au client"))
                .when(x.note.rebill, |d| {
                    d.child(
                        div()
                            .text_color(t.text_muted)
                            .child(format!("soit {} HT", montant(frais::prix_refacture(&x.note)))),
                    )
                    .child(div().text_color(t.text_muted).child("Marge"))
                    .child(div().w(px(70.)).child(boite(
                        "marge".into(),
                        &b::pct_text(base.note.frais.as_ref().map_or(0, |f| f.marge)),
                        "0 %",
                        true,
                    )))
                }),
        )
}

/// Le résumé d'une note dans le panneau des achats.
pub fn resume(s: &Session, p: &Purchase, t: &Tokens, cx: &mut Context<SocleApp>) -> Option<Div> {
    let f = p.frais.as_ref()?;
    let id = p.id;
    let l = |a: &str, v: String| {
        div()
            .flex()
            .justify_between()
            .gap(px(8.))
            .child(div().text_color(t.text_muted).child(a.to_owned()))
            .child(div().min_w_0().overflow_hidden().text_ellipsis().child(v))
    };
    let mut d = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(l("Date", b::short_day(p.date)))
        .child(l("Payé par", payeur(s, f)))
        .child(l(
            "Dossier",
            if p.project.is_some() {
                b::project_name(s, p.project.c())
            } else {
                "Frais généraux".into()
            },
        ))
        .child(l("Total TTC", montant(f.ttc())))
        .child(l("TVA récupérable", montant(p.vat)));
    if f.lignes.len() > 1 {
        for x in &f.lignes {
            d = d.child(
                div()
                    .pl(px(10.))
                    .text_size(TEXT_SM)
                    .child(l(&x.libelle, montant(x.ttc))),
            );
        }
    }
    if p.rebill {
        d = d.child(l("Refacturé au client", montant(frais::prix_refacture(p))));
    }
    if f.a_verifier() {
        d = d.child(
            div()
                .flex()
                .child(chip(t, Tone::Warn, "TVA à vérifier", false)),
        );
    }
    if p.status != PurchaseStatus::Paid {
        d = d.child(
            button("frais-modifier", t, BtnKind::Default, true)
                .justify_center()
                .child(icon("pen", 14., t.text_muted))
                .child("Modifier la note")
                .on_click(cx.listener(move |this, _, _, cx| this.bill_frais(Some(id), None, cx)))
                .test_support(),
        );
    }
    Some(d)
}

/// La provision vendue et les frais réels d'un dossier.
pub fn ecart_de(s: &Session, page: PageId) -> frais::Ecart {
    let devis: Vec<&Quote> = b::quotes(s)
        .into_iter()
        .filter(|q| q.project == Some(page.r()))
        .collect();
    frais::ecart(
        page.r(),
        main_quote(&devis),
        &b::invoices(s),
        &b::purchases(s),
    )
}

/// Les frais d'un dossier, au-dessus de ses achats.
pub fn carte(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<SocleApp>) -> Option<Div> {
    let notes: Vec<&Purchase> = b::purchases(s)
        .into_iter()
        .filter(|p| p.project == Some(page.r()) && p.counts() && p.frais.is_some())
        .collect();
    let e = ecart_de(s, page);
    if notes.is_empty() && e.provision == 0 {
        return None;
    }
    let ttc: i64 = notes.iter().map(|p| p.excl + p.vat).sum();
    let tva: i64 = notes.iter().map(|p| p.vat).sum();
    let refact: i64 = notes
        .iter()
        .filter(|p| p.rebill && p.rebilled_on.is_none())
        .map(|p| frais::prix_refacture(p))
        .sum();
    let tuile = |l: &str, v: i64, alerte: bool| {
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_muted)
                    .child(l.to_owned()),
            )
            .child(
                div()
                    .font_weight(W_MEDIUM)
                    .when(alerte, |d| d.text_color(t.warning_text))
                    .child(montant(v)),
            )
    };
    Some(
        card(t).gap(px(10.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(24.))
                .child(tuile("Frais TTC", ttc, false))
                .child(tuile("TVA récupérable", tva, false))
                .when(refact != 0, |d| d.child(tuile("À refacturer", refact, false)))
                .when(e.provision != 0, |d| {
                    d.child(tuile("Provision vendue", e.provision, false))
                        .child(tuile("Frais réels", e.reel, e.a_refacturer()))
                })
                .child(div().flex_1())
                .when(e.a_refacturer(), |d| {
                    d.child(
                        button("frais-ecart", t, BtnKind::Default, true)
                            .child(format!("Refacturer l'écart · {}", montant(e.ecart())))
                            .tooltip(tip(
                                "Les frais dépassent la provision de plus de 10 % : une facture en brouillon",
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.bill_frais_ecart(page, cx)
                            }))
                            .test_support(),
                    )
                }),
        ),
    )
}

impl SocleApp {
    /// Ouvre une note : celle de `id`, ou une neuve dans `dossier`.
    pub fn bill_frais(
        &mut self,
        id: Option<DocId>,
        dossier: Option<PageId>,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let Some(sp) = b::space(s) else { return };
        let note = match id {
            Some(id) => match b::purchase(s, id).cloned() {
                Some(p) => p,
                None => return,
            },
            None => {
                let c = &frais::CATEGORIES[1];
                Purchase {
                    id: doc_id(),
                    space: sp.r(),
                    date: super::commun::today(),
                    project: dossier.r(),
                    category: c.nom.into(),
                    status: PurchaseStatus::Received,
                    created: cleis_core::now(),
                    frais: Some(Frais {
                        paye_par: b::me(s).r(),
                        lignes: vec![frais::ligne_de(c.nom)],
                        marge: 0,
                    }),
                    ..Default::default()
                }
            }
        };
        s.billing.ui.frais = Some(Saisie {
            note,
            ..Default::default()
        });
        s.billing
            .ui
            .boxes
            .map
            .retain(|k, _| !k.starts_with("dlg.fr."));
        self.bill_dialog(Some(Dialog::Frais), cx);
    }

    fn bill_frais_regler(&mut self, f: impl FnOnce(&mut Saisie), cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let mut x = lu(s, cx);
        f(&mut x);
        s.billing.ui.frais = Some(x);
        // Les cases suivent les lignes et le mode de saisie.
        s.billing
            .ui
            .boxes
            .map
            .retain(|k, _| !k.starts_with("dlg.fr.l."));
        cx.notify();
    }

    pub fn bill_frais_choix(&mut self, c: Choix, k: &str, cx: &mut Context<Self>) {
        let k = k.to_owned();
        self.bill_frais_regler(
            move |x| match c {
                Choix::PayePar => {
                    if let Some(f) = &mut x.note.frais {
                        f.paye_par = serde_json::from_str(&format!("\"{k}\"")).ok();
                    }
                }
                Choix::Dossier => {
                    x.note.project = serde_json::from_str(&format!("\"{k}\"")).ok();
                }
                Choix::Categorie => {
                    let neuve = frais::ligne_de(&k);
                    for l in lignes_de(&mut x.note) {
                        (l.taux, l.recup) = (neuve.taux, neuve.recup);
                        frais::suivre_libelle(l, &k);
                    }
                    x.note.category = k;
                }
                Choix::Taux(i) => {
                    if let (Some(l), Some(t)) = (
                        lignes_de(&mut x.note).get_mut(i),
                        k.parse::<usize>().ok().and_then(|n| TAUX.get(n)),
                    ) {
                        // Ce qui a été tapé reste : le HT si l'on saisit le HT.
                        let ht = l.ht();
                        l.taux = t.1;
                        if x.ht {
                            l.ttc = frais::ttc_de(ht, l.taux);
                        }
                    }
                }
                Choix::Recup(i) => {
                    if let (Some(l), Some(r)) = (
                        lignes_de(&mut x.note).get_mut(i),
                        k.parse::<usize>().ok().and_then(|n| Recup::TOUS.get(n)),
                    ) {
                        l.recup = *r;
                    }
                }
            },
            cx,
        );
    }

    pub fn bill_frais_fichier(&mut self, chemin: std::path::PathBuf, cx: &mut Context<Self>) {
        let nom = chemin
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match crate::pieces::lire(&chemin) {
            Ok(octets) => self.bill_frais_regler(move |x| x.fichier = Some((nom, octets)), cx),
            Err(e) => self.toast(format!("{nom} : {e}"), cx),
        }
    }

    fn bill_frais_choisir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choisir le justificatif".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(p))) = rx.await
                && let Some(p) = p.into_iter().next()
            {
                this.update(cx, |this, cx| this.bill_frais_fichier(p, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// « Enregistrer ».
    pub fn bill_frais_ok(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let x = lu(s, cx);
        let mut p = x.note;
        if p.excl + p.vat <= 0 {
            self.toast("Il manque le montant de la note", cx);
            return;
        }
        if p.supplier_name.is_empty() {
            p.supplier_name = p.category.clone();
        }
        p.description = p.frais.as_ref().map_or(String::new(), |f| {
            f.lignes
                .iter()
                .map(|l| l.libelle.as_str())
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        });
        // Une note validée qui change de montant repasse à la validation.
        if b::purchase(s, p.id).is_some_and(|a| {
            a.status == PurchaseStatus::Approved && (a.excl, a.vat) != (p.excl, p.vat)
        }) {
            p.status = PurchaseStatus::Received;
        }
        s.billing.ui.dialog = None;
        s.billing.ui.frais = None;
        s.billing.ui.boxes.map.retain(|k, _| !k.starts_with("dlg."));
        self.billing_do(cx, move |s| {
            if let Some((nom, octets)) = &x.fichier {
                p.file = Some(super::bill_docs::ranger_fichier(
                    s,
                    p.space.c(),
                    nom,
                    octets,
                )?);
            }
            let quoi = format!("Note de frais {}", p.supplier_name);
            b::save(s, p, &quoi)
        });
    }

    /// Une facture en brouillon pour ce qui dépasse la provision.
    fn bill_frais_ecart(&mut self, page: PageId, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let e = ecart_de(s, page);
            if !e.a_refacturer() {
                return Ok(());
            }
            let Some(id) = super::bill_docs::new_invoice_for(s, page, "")? else {
                return Ok(());
            };
            let Some(mut i) = b::invoice(s, id).cloned() else {
                return Ok(());
            };
            let mut l = frais::ligne_ecart(
                e,
                b::settings(s).charged_rate(),
                uuid::Uuid::new_v4().to_string(),
            );
            // À part du devis : le solde se calcule sans elle.
            i.quote = None;
            l.vat = reelin_core::devises::taux_de(&i.client, l.vat);
            if i.cours > 0 && !i.devise.is_empty() {
                l.price = reelin_core::devises::vers_devise(l.price, i.cours);
            }
            i.lines = vec![l];
            i.title = format!("{} · frais de déplacement", i.title);
            let quoi = i.title.clone();
            b::save(s, i, &quoi)?;
            s.billing.ui.invoice = Some(id);
            s.billing.ui.view = View::Invoices;
            Ok(())
        });
    }
}
