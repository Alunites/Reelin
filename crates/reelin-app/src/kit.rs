//! Petits éléments communs aux écrans, dans la charte de Cleis.

use crate::app::ReelinApp;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{ClickEvent, Context, Div, Hsla, SharedString, Stateful, Window, div, px};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, W_MEDIUM, W_STRONG};

pub type Clic = Box<dyn Fn(&mut ReelinApp, &mut Window, &mut Context<ReelinApp>) + 'static>;

/// Un clic qui agit sur l'app puis redessine. L'élément est vu des essais automatiques (sans
/// effet dans l'app livrée).
pub fn clic<F: Fn(&mut ReelinApp, &mut Window, &mut Context<ReelinApp>) + 'static>(
    el: Stateful<Div>,
    cx: &mut Context<ReelinApp>,
    f: F,
) -> impl StatefulInteractiveElement + Styled + ParentElement + FluentBuilder + IntoElement + use<F>
{
    el.cursor_pointer()
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            f(this, window, cx);
            cx.notify();
        }))
        .test_support()
}

/// Ligne de la barre latérale : libellé, compteur à droite.
pub fn side_item(
    id: impl Into<SharedString>,
    t: &Tokens,
    label: impl Into<SharedString>,
    count: Option<String>,
    count_color: Option<Hsla>,
    active: bool,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(28.))
        .px(px(10.))
        .rounded(RADIUS_MD)
        .text_size(TEXT_MD)
        .text_color(if active { t.accent_text } else { t.text_muted })
        .when(active, |d| d.bg(t.accent_soft))
        .when(!active, |d| {
            d.hover(|s| s.bg(t.surface_hover).text_color(t.text))
        })
        .child(div().flex_1().min_w_0().truncate().child(label.into()))
        .when_some(count, |d, c| {
            d.child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(count_color.unwrap_or(t.text_faint))
                    .child(c),
            )
        })
}

pub fn side_title(t: &Tokens, label: &str) -> Div {
    div()
        .mt(px(16.))
        .mb(px(4.))
        .px(px(10.))
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_faint)
        .child(label.to_owned())
}

/// La barre latérale d'un onglet.
pub fn sidebar(t: &Tokens) -> Div {
    div()
        .flex_none()
        .w(px(232.))
        .h_full()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(8.))
        .pt(px(12.))
        .border_r_1()
        .border_color(t.line)
        .bg(t.surface)
}

/// Le panneau de droite (fiche ouverte).
pub fn panel(t: &Tokens, w: f32) -> Div {
    div()
        .flex_none()
        .w(px(w))
        .h_full()
        .flex()
        .flex_col()
        .gap(px(12.))
        .p(px(16.))
        .border_l_1()
        .border_color(t.line)
        .bg(t.surface)
}

pub fn heading(t: &Tokens, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(TEXT_XL)
        .line_height(px(26.))
        .font_weight(W_STRONG)
        .text_color(t.text)
        .child(text.into())
}

pub fn label(t: &Tokens, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_muted)
        .child(text.into())
}

pub fn faint(t: &Tokens, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .child(text.into())
}

/// Grille « libellé : valeur » d'une fiche.
pub fn facts(t: &Tokens, rows: Vec<(&str, String, Option<Hsla>)>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .children(rows.into_iter().map(|(k, v, c)| {
            div()
                .flex()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .child(
                    div()
                        .flex_none()
                        .w(px(104.))
                        .text_color(t.text_muted)
                        .child(k.to_owned()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(c.unwrap_or(t.text))
                        .child(if v.is_empty() { "—".to_owned() } else { v }),
                )
        }))
}

/// Couleur d'une marque (`#rrggbb`), ou le texte atténué.
pub fn brand_color(t: &Tokens, hex: &str) -> Hsla {
    parse_hex(hex).map(Hsla::from).unwrap_or(t.text_muted)
}

/// Pastille de marque : point de couleur et nom.
pub fn brand_chip(t: &Tokens, name: &str, hex: &str) -> Div {
    let c = brand_color(t, hex);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .h(px(20.))
        .px(px(8.))
        .rounded(RADIUS_SM)
        .bg(t.surface_active)
        .text_color(t.text_muted)
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .whitespace_nowrap()
        .child(div().size(px(6.)).rounded_full().bg(c))
        .child(name.to_owned())
}

/// Montant aligné à droite, chiffres tabulaires.
pub fn amount(t: &Tokens, text: String) -> Div {
    div().text_color(t.text).whitespace_nowrap().child(text)
}

/// Un choix parmi quelques-uns.
pub fn pastille(id: String, t: &Tokens, on: bool, texte: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .h(px(24.))
        .px(px(8.))
        .flex()
        .flex_none()
        .items_center()
        .rounded(RADIUS_SM)
        .border_1()
        .border_color(if on { t.focus } else { t.line_strong })
        .text_size(TEXT_SM)
        .text_color(if on { t.accent_text } else { t.text_muted })
        .when(on, |d| d.bg(t.accent_soft))
        .when(!on, |d| d.hover(|h| h.bg(t.surface_hover)))
        .child(texte.into())
}

/// Une case d'une fiche, son nom à gauche.
pub fn champ(t: &Tokens, label: &str, el: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .flex_none()
                .w(px(120.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(label.to_owned()),
        )
        .child(div().flex_1().min_w_0().child(el))
}

/// Un cadre d'une fiche.
pub fn bloc(t: &Tokens) -> Div {
    div()
        .p(px(16.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface)
        .flex()
        .flex_col()
        .gap(px(10.))
}

/// L'adresse d'une page, ouverte dans le navigateur ; l'adresse entière est dans l'info-bulle.
pub fn lien(
    id: impl Into<SharedString>,
    t: &Tokens,
    url: &str,
    texte: &str,
    cx: &mut Context<ReelinApp>,
) -> Option<gpui_kit::AnyElement> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return None;
    }
    let site = url.split('/').nth(2).unwrap_or(url);
    let site = site.strip_prefix("www.").unwrap_or(site);
    let (nom, adresse) = (
        if texte.is_empty() {
            site.to_owned()
        } else {
            format!("{site}, {texte}")
        },
        url.to_owned(),
    );
    let el = div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .text_size(TEXT_XS)
        .text_color(t.accent_text)
        .child(ui::icon("external", 12., t.accent_text))
        .child(nom);
    Some(
        clic(el, cx, {
            let adresse = adresse.clone();
            move |_, _, cx| cx.open_url(&adresse)
        })
        .tooltip(ui::tip(adresse))
        .into_any_element(),
    )
}

/// Un titre et ce qui l'accompagne, en haut d'un écran.
pub fn entete(t: &Tokens, titre: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .px(px(20.))
        .pt(px(16.))
        .pb(px(12.))
        .child(heading(t, titre))
}
