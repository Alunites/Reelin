//! Reelin : « Coûts et marges » (L-05, L-12), sous-page du catalogue.
//!
//! Une seule valeur de coût pour les personnes, la moyenne d'une journée interne ; la part du prix
//! visée en coût, par dossier du catalogue ; la remise accordée sans demander ; et qui voit quoi.
//! Aucun salaire n'est saisi ni gardé.

use super::bill_catalogue::a_valider_case;
use super::billing::*;
use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::VersReelin;
use crate::catalogue as k;
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, div, px};
use reelin_core::facturation::Who;

/// Un pour cent dans une case (validée par ✓), ou en lecture seule.
fn pct_case(
    s: &Session,
    key: &str,
    v: Option<String>,
    defaut: String,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> AnyElement {
    if !b::is_admin(s) {
        return div()
            .flex()
            .justify_end()
            .child(v.unwrap_or(defaut))
            .into_any_element();
    }
    let boite = field_box(s, key.to_owned(), &v.unwrap_or_default(), "—", t, true);
    a_valider_case(s, key.to_owned(), boite, t, cx).into_any_element()
}

/// Une ligne de réglage : son nom, son aide au survol, sa valeur à droite.
fn ligne(
    t: &Tokens,
    id: &str,
    nom: impl IntoElement,
    aide: &'static str,
    v: impl IntoElement,
) -> Div {
    div()
        .min_h(px(38.))
        .flex()
        .items_center()
        .gap(px(10.))
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .id(SharedString::from(id.to_owned()))
                .flex_1()
                .min_w_0()
                .child(nom)
                .tooltip(tip(aide)),
        )
        .child(v)
}

pub fn page(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(t, title(t, "Coûts et marges"), div(), cx))
        .child(crate::scroll::area(
            "bill-couts",
            &s.scrolls,
            div()
                .id("bill-couts")
                .flex_1()
                .overflow_y_scroll()
                .p(px(16.))
                .flex()
                .gap(px(16.))
                .child(div().flex_1().min_w_0().child(objectifs(s, t, cx)))
                .child(
                    div()
                        .w(px(420.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .when(b::is_admin(s), |d| d.child(journee(s, t, cx)))
                        .child(super::bill_cachet::reglages(s, t, cx))
                        .child(remise(s, t, cx))
                        .child(qui_voit_quoi(s, t, cx)),
                ),
            t,
            cx,
        ))
}

/// L'objectif de coût de chaque dossier du catalogue, en part du prix vendu.
fn objectifs(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let c = k::catalogue(s);
    let mut d = card(t).child(card_head(
        "cm-obj",
        t,
        "pie",
        "Objectif de coût, en part du prix",
        Some("Vendu 100, objectif 75 : le dossier doit coûter 75 au plus. Une activité qui a un coût dans le catalogue garde le sien"),
    ));
    d = d.child(ligne(
        t,
        "cm-defaut",
        div().font_weight(W_MEDIUM).child("Par défaut"),
        "Pour les dossiers du catalogue sans objectif",
        div().w(px(110.)).child(pct_case(
            s,
            "marge.defaut",
            Some(format!("{} %", c.part_defaut())),
            String::new(),
            t,
            cx,
        )),
    ));
    for (x, sous) in c.arbre() {
        let vise = c.part_de(Some(&x.id));
        let propre = x.part.map(|p| format!("{p} %"));
        let note = if propre.is_some() {
            String::new()
        } else if vise == 100 {
            "100 % proposé : sans marge".to_owned()
        } else {
            format!("{vise} %")
        };
        d = d.child(ligne(
            t,
            &format!("cm-d-{}", x.id),
            div()
                .when(sous, |d| d.pl(px(20.)))
                .text_color(if sous { t.text_muted } else { t.text })
                .child(x.nom.clone()),
            "Vide : la part proposée, celle du dossier parent, ou celle par défaut",
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_faint)
                        .child(note),
                )
                .child(div().w(px(110.)).child(pct_case(
                    s,
                    &format!("marge.{}", x.id),
                    propre,
                    format!("{vise} %"),
                    t,
                    cx,
                ))),
        ));
    }
    d
}

/// Le coût moyen d'une journée interne, et les membres dont le temps est déjà dans les achats.
fn journee(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let cur = b::settings(s).currency;
    let c = b::cout_interne(s).unwrap_or_default();
    let montant = c.jour.map(|j| b::exact(j, &cur)).unwrap_or_default();
    let boite = field_box(s, "coutj".to_owned(), &montant, "À fixer", t, true);
    let mut d = card(t)
        .child(card_head(
            "cm-jour",
            t,
            "lock",
            "Temps interne",
            Some("Visible des administrateurs seulement"),
        ))
        .child(ligne(
            t,
            "cm-jour-l",
            "Coût moyen d'une journée",
            "Une moyenne chargée, la même pour tout le monde : aucun salaire n'est saisi. Sans elle, la marge réelle ne se calcule pas",
            div()
                .w(px(130.))
                .child(a_valider_case(s, "coutj".to_owned(), boite, t, cx)),
        ));
    let membres = s
        .org
        .as_ref()
        .and_then(|o| o.state.as_ref())
        .map(|st| {
            st.members
                .iter()
                .filter(|m| !m.revoked)
                .map(|m| (m.id, m.name.clone()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if !membres.is_empty() {
        d = d.child(
            div()
                .id("cm-facture-t")
                .pt(px(10.))
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_faint)
                .child("Payés sur facture")
                .tooltip(tip(
                    "Leur temps n'est pas compté en plus : leur facture est déjà dans les achats du dossier",
                )),
        );
    }
    for (i, (id, nom)) in membres.into_iter().enumerate() {
        let on = !c.interne(id.r());
        d = d.child(
            div()
                .min_h(px(32.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(avatar(t, &crate::org::initials(&nom), 20.))
                .child(div().flex_1().min_w_0().child(nom))
                .child(
                    switch(SharedString::from(format!("cm-facture-{i}")), t, on)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.assurer_espace_admin(cx);
                            this.billing_do(cx, |s| {
                                crate::couts::changer(s, |c| {
                                    let m = id.r();
                                    if on {
                                        c.sur_facture.retain(|x| *x != m);
                                    } else {
                                        c.sur_facture.push(m);
                                    }
                                })
                            })
                        }))
                        .test_support(),
                ),
        );
    }
    d
}

/// La remise accordée sans demander.
fn remise(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let c = k::catalogue(s);
    card(t)
        .child(card_head("cm-rem", t, "tag", "Remises", None))
        .child(ligne(
            t,
            "cm-remise",
            "Sans accord, jusqu'à",
            "Au-delà, le devis part après l'accord d'un responsable. Les lignes offertes comptent dans le total des remises",
            div().w(px(110.)).child(pct_case(
                s,
                "marge.remise",
                Some(b::pct_text(c.remise_max())),
                String::new(),
                t,
                cx,
            )),
        ))
}

/// Qui voit le temps et les marges, et ce qui compte comme temps passé (70i).
fn qui_voit_quoi(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let v = b::rates(s).visibility;
    let admin = b::is_admin(s);
    let choix = |key: &'static str, nom: &str, opts: &[&str], sel: usize| {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .mt(px(8.))
            .child(crate::i18n::tr_owned(nom))
            .child(
                div().flex().child(slide_seg(
                    &format!("bw-{key}"),
                    t,
                    sel,
                    opts.iter()
                        .enumerate()
                        .map(|(n, l)| {
                            seg_option(SharedString::from(format!("bw-{key}-{n}")), t, n == sel)
                                .px(px(8.))
                                .child(crate::i18n::tr_owned(l))
                                .when(admin, |d| {
                                    d.on_click(cx.listener(move |this, _, _, cx| {
                                        this.bill_visibility(key, n, cx)
                                    }))
                                })
                                .test_support()
                                .into_any_element()
                        })
                        .collect(),
                )),
            )
    };
    let rang = |w: Who| match w {
        Who::Admins => 0,
        Who::Some => 1,
        Who::Everyone => 2,
    };
    let temps = choix(
        "time",
        "Time per person",
        &["Admins", "The person too", "Everyone"],
        rang(v.time),
    );
    let marges = choix(
        "margins",
        "Project margins",
        &["Admins", "Leads too", "Everyone"],
        rang(v.margins),
    );
    let compte = choix(
        "done",
        "Count time from",
        &["Planned tasks", "Tasks marked done"],
        usize::from(v.done_only),
    );
    card(t)
        .child(card_head("bw", t, "eye", tr("Who sees what"), None))
        .child(temps)
        .child(marges)
        .child(compte)
}

impl SocleApp {
    /// L'espace des administrateurs, fait au premier usage (comme pour la boîte aux lettres).
    pub fn assurer_espace_admin(&mut self, cx: &mut Context<Self>) {
        if self
            .session()
            .is_some_and(|s| b::is_admin(s) && b::admin_space(s).is_none())
            && let Some(sp) = self.org_new_admin_space(cx)
            && let Some(o) = self.session().and_then(|s| s.org.as_mut())
        {
            o.hidden.insert(sp);
        }
    }
}
