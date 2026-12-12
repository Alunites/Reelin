//! Ventes : le registre de tous les devis, tous dossiers confondus (la création se fait dans le
//! dossier). Les factures viendront ensuite.

use crate::app::ReelinApp;
use crate::kit::{self, clic};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};
use reelin_core::EtatDevis;
use reelin_core::money::{euros, totaux};
use reelin_core::rules::date_courte;
use reelin_socle::theme::*;
use reelin_socle::ui::{self, Tone, W_MEDIUM};

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    _window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let mut devis: Vec<_> = app.base.devis.values().cloned().collect();
    devis.sort_by(|a, b| b.numero.cmp(&a.numero));
    let somme = |e: EtatDevis| -> i64 {
        devis
            .iter()
            .filter(|d| d.etat == e)
            .map(|d| totaux(d).ht)
            .sum()
    };
    let side = kit::sidebar(t)
        .child(kit::side_item(
            "v-devis",
            t,
            "Devis",
            Some(devis.len().to_string()),
            None,
            true,
        ))
        .child(kit::side_item(
            "v-factures",
            t,
            "Factures",
            Some("bientôt".into()),
            None,
            false,
        ))
        .child(kit::side_item(
            "v-avoirs",
            t,
            "Avoirs",
            Some("bientôt".into()),
            None,
            false,
        ))
        .child(kit::side_item(
            "v-encaiss",
            t,
            "Encaissements",
            Some("bientôt".into()),
            None,
            false,
        ))
        .child(kit::side_title(t, "Facturation électronique"))
        .child(
            div()
                .id("pa")
                .tooltip(ui::tip(
                    "Plateforme agréée à choisir ; Reelin s'y branchera par son API",
                ))
                .child(kit::side_item(
                    "v-pa",
                    t,
                    "Plateforme agréée",
                    Some("à choisir".into()),
                    Some(t.warning_text),
                    false,
                )),
        );
    let mut table = div()
        .id("ventes-table")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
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
                .child(div().w(px(120.)).child("Numéro"))
                .child(div().w(px(70.)).child("Dossier"))
                .child(div().flex_1().child("Objet"))
                .child(div().w(px(180.)).child("Client"))
                .child(div().w(px(80.)).child("Date"))
                .child(div().w(px(110.)).flex().justify_end().child("Montant HT"))
                .child(div().w(px(90.)).child("État")),
        );
    for d in &devis {
        let dossier = app.base.dossiers.get(&d.dossier);
        let ton = match d.etat {
            EtatDevis::Signe => Tone::Ok,
            EtatDevis::Envoye => Tone::Set,
            EtatDevis::Refuse => Tone::Danger,
            _ => Tone::Neutral,
        };
        let did = d.dossier.clone();
        let row = div()
            .id(SharedString::from(format!("vd-{}", d.id)))
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(36.))
            .px(px(14.))
            .border_t_1()
            .border_color(t.line)
            .hover(|x| x.bg(t.surface_hover))
            .child(div().w(px(120.)).child(d.numero.clone()))
            .child(
                div()
                    .w(px(70.))
                    .text_color(t.text_muted)
                    .child(dossier.map(|x| x.numero.to_string()).unwrap_or_default()),
            )
            .child(div().flex_1().min_w_0().truncate().child(d.objet.clone()))
            .child(
                div().w(px(180.)).truncate().text_color(t.text_muted).child(
                    dossier
                        .map(|x| app.base.nom_societe(x.societe.as_deref()))
                        .unwrap_or_default(),
                ),
            )
            .child(
                div()
                    .w(px(80.))
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(date_courte(&d.date, app.annee)),
            )
            .child(
                div()
                    .w(px(110.))
                    .flex()
                    .justify_end()
                    .child(euros(totaux(d).ht)),
            )
            .child(
                div()
                    .w(px(90.))
                    .flex()
                    .child(ui::chip(t, ton, d.etat.libelle(), false)),
            );
        table = table.child(clic(row, cx, move |this, _, _| {
            this.onglet = crate::app::Onglet::Dossiers;
            this.dossier = Some(did.clone());
            this.editeur = None;
        }));
    }
    div().size_full().flex().child(side).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(16.))
            .px(px(24.))
            .py(px(20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(kit::heading(t, "Devis"))
                    .child(ui::chip(
                        t,
                        Tone::Set,
                        format!("Envoyés {}", euros(somme(EtatDevis::Envoye))),
                        false,
                    ))
                    .child(ui::chip(
                        t,
                        Tone::Ok,
                        format!("Signés {}", euros(somme(EtatDevis::Signe))),
                        false,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .border_1()
                    .border_color(t.line)
                    .rounded(RADIUS_LG)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(table),
            ),
    )
}
