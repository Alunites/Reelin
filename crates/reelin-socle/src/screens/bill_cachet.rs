//! Le cachet d'un intermittent : le dialogue, et les coefficients de « Coûts et marges ». Calcul :
//! `reelin_core::intermittents`. Un cachet ne se montre qu'à qui voit les coûts de son dossier.

use super::bill_catalogue::a_valider_case;
use super::billing::*;
use crate::app::{Session, SocleApp};
use crate::billing::{self as b, VersCleis, VersReelin};
use crate::theme::*;
use crate::ui::*;
use cleis_core::{ContactId, PageId};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, div, px};
use reelin_core::droits::Droit;
use reelin_core::facturation::*;
use reelin_core::intermittents::{self as im, Cachet, Metier};

/// Une liste du dialogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choix {
    Personne,
    Dossier,
    Activite,
}

fn montant(v: i64) -> String {
    crate::format::money_cents(v, "EUR")
}

/// Un cachet se saisit par qui voit les coûts du dossier.
pub fn permis(s: &Session, page: PageId) -> bool {
    b::peut(s, Droit::Achats) && b::sees_margin(s, page)
}

fn cachet_de(p: &mut Purchase) -> &mut Cachet {
    p.cachet.get_or_insert_with(Cachet::default)
}

/// Le cachet tel qu'il est tapé.
fn lu(s: &Session, cx: &gpui_kit::App) -> Purchase {
    let ui = &s.billing.ui;
    let mut p = ui.cachet.clone().unwrap_or_default();
    let texte = |k: &str| {
        let k = format!("dlg.ca.{k}");
        ui.boxes.map.contains_key(&k).then(|| ui.text(&k, cx))
    };
    if p.supplier.is_none()
        && let Some(v) = texte("nom")
    {
        p.supplier_name = v.trim().to_owned();
    }
    if let Some(d) = texte("date").and_then(|v| lire_jour(&v)) {
        p.date = d;
    }
    if let Some(v) = texte("objet") {
        p.description = v.trim().to_owned();
    }
    let c = cachet_de(&mut p);
    if let Some(v) = texte("brut") {
        c.brut = b::parse_cents(&v).unwrap_or(0);
    }
    if let Some(v) = texte("jours") {
        c.jours = b::parse_qty(&v).unwrap_or(0);
    }
    if let Some(v) = texte("coef") {
        c.coef = im::lire_coef(&v).unwrap_or(0);
    }
    im::reporter(&mut p);
    p
}

pub fn options(s: &Session, c: Choix) -> Vec<(String, String, Option<&'static str>, bool)> {
    let Some(p) = &s.billing.ui.cachet else {
        return vec![];
    };
    match c {
        Choix::Personne => {
            let mut v = vec![(
                String::new(),
                "Hors des contacts".to_owned(),
                Some("pen"),
                p.supplier.is_none(),
            )];
            let mut gens: Vec<_> = s
                .contacts
                .iter()
                .map(|c| {
                    let nom = b::contact_name(s, Some(c.id));
                    (!c.labels.contains(im::CATEGORIE), nom, c.id)
                })
                .collect();
            gens.sort_by_cached_key(|(autre, nom, _)| (*autre, cleis_core::text::fold(nom)));
            v.extend(gens.into_iter().map(|(_, nom, id)| {
                (
                    id.to_string(),
                    nom,
                    Some("user"),
                    p.supplier == Some(id.r()),
                )
            }));
            v
        }
        Choix::Dossier => b::projects(s)
            .into_iter()
            .filter(|x| permis(s, x.page))
            .map(|x| {
                (
                    x.page.to_string(),
                    b::project_name(s, Some(x.page)),
                    Some("folder"),
                    p.project == Some(x.page.r()),
                )
            })
            .collect(),
        Choix::Activite => {
            let mut v = vec![(
                String::new(),
                "Aucune activité".to_owned(),
                None,
                p.activity.is_none(),
            )];
            v.extend(b::rates(s).activities.iter().map(|a| {
                (
                    a.id.clone(),
                    a.name.clone(),
                    None,
                    p.activity.as_deref() == Some(&a.id),
                )
            }));
            v
        }
    }
}

fn case(l: &str, aide: &'static str, t: &Tokens, el: impl IntoElement) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .id(SharedString::from(format!("cachet-{l}")))
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(l.to_owned())
                .when(!aide.is_empty(), |d| d.tooltip(tip(aide))),
        )
        .child(el)
}

pub fn corps(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let base = s.billing.ui.cachet.clone().unwrap_or_default();
    let p = lu(s, cx);
    let c0 = base.cachet.clone().unwrap_or_default();
    let boite = |k: &str, v: &str, ph: &'static str, droite: bool| {
        field_box(s, format!("dlg.ca.{k}"), v, ph, t, droite)
    };
    let rang = || div().flex().gap(px(10.));
    let metiers = Metier::TOUS
        .into_iter()
        .enumerate()
        .map(|(n, m)| {
            seg_option(
                SharedString::from(format!("cachet-m-{n}")),
                t,
                c0.metier == m,
            )
            .px(px(10.))
            .child(m.nom())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.bill_cachet_regler(
                    move |s, p| {
                        let coef = m.coef(&b::settings(s));
                        let c = cachet_de(p);
                        (c.metier, c.coef) = (m, coef);
                    },
                    cx,
                )
            }))
            .test_support()
            .into_any_element()
        })
        .collect();
    let brut = if c0.brut == 0 {
        String::new()
    } else {
        montant(c0.brut)
    };
    let connu = base.supplier.is_some();
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            rang()
                .child(case(
                    "Personne",
                    "",
                    t,
                    select(
                        "cachet-personne",
                        s,
                        t,
                        if connu {
                            base.supplier_name.clone()
                        } else {
                            "Hors des contacts".into()
                        },
                        Field::Cachet(Choix::Personne),
                        cx,
                    ),
                ))
                .when(!connu, |d| {
                    d.child(case(
                        "Nom",
                        "",
                        t,
                        boite("nom", &base.supplier_name, "Prénom et nom", false),
                    ))
                })
                .child(
                    case(
                        "Métier",
                        "",
                        t,
                        div().flex().child(slide_seg(
                            "cachet-metier",
                            t,
                            c0.metier as usize,
                            metiers,
                        )),
                    )
                    .flex_none(),
                ),
        )
        .child(
            rang()
                .child(case(
                    "Dossier",
                    "",
                    t,
                    select(
                        "cachet-dossier",
                        s,
                        t,
                        b::project_name(s, base.project.c()),
                        Field::Cachet(Choix::Dossier),
                        cx,
                    ),
                ))
                .child(case(
                    "Activité",
                    "Le coût se compare à ce qui est vendu pour cette activité",
                    t,
                    select(
                        "cachet-activite",
                        s,
                        t,
                        base.activity
                            .as_deref()
                            .and_then(|a| b::rates(s).activity(a).map(|a| a.name.clone()))
                            .unwrap_or_else(|| "Aucune activité".into()),
                        Field::Cachet(Choix::Activite),
                        cx,
                    ),
                )),
        )
        .child(
            rang()
                .child(case(
                    "Premier jour",
                    "",
                    t,
                    date_box(s, "dlg.ca.date", base.date, t, cx),
                ))
                .child(case(
                    "Cachet par jour",
                    "Le brut de la personne, sans les charges",
                    t,
                    boite("brut", &brut, "300 €", true),
                ))
                .child(case(
                    "Jours",
                    "",
                    t,
                    boite("jours", &b::qty_text(c0.jours), "1", true),
                ))
                .child(case(
                    "Coefficient",
                    "Du cachet au coût pour l'entreprise. Réglé dans Coûts et marges, modifiable ici",
                    t,
                    boite("coef", &im::coef_texte(c0.coef), "1,7", true),
                )),
        )
        .child(case(
            "Objet",
            "",
            t,
            boite(
                "objet",
                &base.description,
                "Tournage, montage… (facultatif)",
                false,
            ),
        ))
        .child(
            div()
                .p(px(10.))
                .rounded(RADIUS_MD)
                .bg(t.chrome)
                .flex()
                .justify_between()
                .font_weight(W_STRONG)
                .child("Coût pour l'entreprise")
                .child(montant(p.excl)),
        )
}

/// Le résumé d'un cachet dans le panneau des achats.
pub fn resume(s: &Session, p: &Purchase, t: &Tokens, cx: &mut Context<SocleApp>) -> Option<Div> {
    let c = p.cachet.as_ref()?;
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
        .child(l("Premier jour", b::short_day(p.date)))
        .child(l("Métier", c.metier.nom().into()))
        .child(l("Dossier", b::project_name(s, p.project.c())))
        .child(l(
            "Cachet",
            format!("{} × {} j", montant(c.brut), b::qty_text(c.jours)),
        ))
        .child(l("Coefficient", im::coef_texte(c.coef)))
        .child(l("Coût pour l'entreprise", montant(p.excl)));
    if !p.description.is_empty() {
        d = d.child(l("Objet", p.description.clone()));
    }
    if p.status != PurchaseStatus::Paid {
        d = d.child(
            button("cachet-modifier", t, BtnKind::Default, true)
                .justify_center()
                .child(icon("pen", 14., t.text_muted))
                .child("Modifier le cachet")
                .on_click(cx.listener(move |this, _, _, cx| this.bill_cachet(Some(id), None, cx)))
                .test_support(),
        );
    }
    Some(d)
}

/// Les coefficients, dans « Coûts et marges ».
pub fn reglages(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let st = b::settings(s);
    let mut d = card(t).child(card_head(
        "cm-inter",
        t,
        "users",
        "Intermittents",
        Some("Du cachet au coût pour l'entreprise, charges comprises. Une estimation : la comptabilité donne la bonne valeur"),
    ));
    for m in Metier::TOUS {
        let v = im::coef_texte(m.coef(&st));
        let cle = format!("coefi.{}", m as usize);
        let el: AnyElement = if b::is_admin(s) {
            let boite = field_box(s, cle.clone(), &v, "1,7", t, true);
            a_valider_case(s, cle, boite, t, cx).into_any_element()
        } else {
            div().flex().justify_end().child(v).into_any_element()
        };
        d = d.child(
            div()
                .min_h(px(38.))
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(t.line)
                .child(m.nom())
                .child(div().w(px(110.)).child(el)),
        );
    }
    d
}

/// Un coefficient validé dans « Coûts et marges ».
pub fn commit_coef(s: &mut Session, m: &str, v: &str) -> Result<(), String> {
    if !b::is_admin(s) {
        return Err("Réservé aux administrateurs de la facturation".into());
    }
    let c = im::lire_coef(v).ok_or("Un coefficient entre 1 et 5, par exemple 1,7")?;
    let mut st = b::settings(s);
    if let Some(sp) = b::space(s) {
        st.space = sp.r();
    }
    match m {
        "0" => st.coef_technicien = c,
        _ => st.coef_artiste = c,
    }
    b::save(s, st, "Coefficient des intermittents")
}

impl SocleApp {
    /// Ouvre un cachet : celui de `id`, ou un neuf dans `dossier`.
    pub fn bill_cachet(
        &mut self,
        id: Option<DocId>,
        dossier: Option<PageId>,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let Some(sp) = b::space(s) else { return };
        let p = match id {
            Some(id) => match b::purchase(s, id).cloned() {
                Some(p) => p,
                None => return,
            },
            None => Purchase {
                id: doc_id(),
                space: sp.r(),
                date: super::commun::today(),
                project: dossier.r(),
                category: im::CATEGORIE.into(),
                created: cleis_core::now(),
                cachet: Some(Cachet {
                    jours: 1000,
                    coef: Metier::default().coef(&b::settings(s)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        };
        s.billing.ui.cachet = Some(p);
        s.billing
            .ui
            .boxes
            .map
            .retain(|k, _| !k.starts_with("dlg.ca."));
        self.bill_dialog(Some(Dialog::Cachet), cx);
    }

    fn bill_cachet_regler(
        &mut self,
        f: impl FnOnce(&Session, &mut Purchase),
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let mut p = lu(s, cx);
        f(s, &mut p);
        s.billing.ui.cachet = Some(p);
        s.billing
            .ui
            .boxes
            .map
            .retain(|k, _| !k.starts_with("dlg.ca."));
        cx.notify();
    }

    pub fn bill_cachet_choix(&mut self, c: Choix, k: &str, cx: &mut Context<Self>) {
        let k = k.to_owned();
        self.bill_cachet_regler(
            move |s, p| match c {
                Choix::Personne => {
                    let qui: Option<ContactId> = serde_json::from_str(&format!("\"{k}\"")).ok();
                    p.supplier = qui.r();
                    p.supplier_name = match qui {
                        Some(_) => b::contact_name(s, qui),
                        None => String::new(),
                    };
                    // Son dernier cachet, s'il y en a un.
                    let dernier = b::purchases(s)
                        .into_iter()
                        .filter(|x| x.supplier.is_some() && x.supplier == p.supplier)
                        .max_by_key(|x| (x.date, x.created))
                        .and_then(|x| x.cachet.clone());
                    let x = cachet_de(p);
                    if x.brut == 0
                        && let Some(d) = dernier
                    {
                        x.brut = d.brut;
                        x.metier = d.metier;
                        x.coef = d.metier.coef(&b::settings(s));
                    }
                }
                Choix::Dossier => p.project = serde_json::from_str(&format!("\"{k}\"")).ok(),
                Choix::Activite => p.activity = (!k.is_empty()).then_some(k),
            },
            cx,
        );
    }

    /// « Enregistrer ».
    pub fn bill_cachet_ok(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let mut p = lu(s, cx);
        let c = p.cachet.clone().unwrap_or_default();
        let manque = if p.supplier_name.is_empty() {
            Some("Il manque le nom de la personne")
        } else if c.brut <= 0 {
            Some("Il manque le cachet")
        } else if c.jours <= 0 {
            Some("Il manque le nombre de jours")
        } else if c.coef == 0 {
            Some("Le coefficient va de 1 à 5, par exemple 1,7")
        } else if !p.project.c().is_some_and(|d| permis(s, d)) {
            Some("Votre profil ne permet pas de saisir un cachet dans ce dossier")
        } else {
            None
        };
        if let Some(m) = manque {
            self.toast(m, cx);
            return;
        }
        // Un cachet validé qui change de coût repasse à la validation.
        if b::purchase(s, p.id)
            .is_some_and(|a| a.status == PurchaseStatus::Approved && a.excl != p.excl)
        {
            p.status = PurchaseStatus::Received;
        }
        s.billing.ui.dialog = None;
        s.billing.ui.cachet = None;
        s.billing.ui.boxes.map.retain(|k, _| !k.starts_with("dlg."));
        self.billing_do(cx, move |s| {
            let quoi = format!("Cachet {}", p.supplier_name);
            b::save(s, p, &quoi)
        });
    }
}
