//! Les cartes de la connexion à l'entreprise (maquettes « ServeurInjoignable »,
//! « DeverrouillageOnglets » et « PassageServeur », validées le 21/12) : serveur injoignable,
//! onglets verrouillés par la règle de l'organisation, passage d'un poste sur le serveur.

use crate::app::{Onglet, ReelinApp, bouton};
use crate::connexion::Etat;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Hsla, SharedString, Window, div, px};
use reelin_socle::hors_disque::{Etape, HorsDisque};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, W_MEDIUM};

/// Une carte posée au centre de la scène.
fn carte(t: &Tokens, largeur: f32) -> Div {
    div()
        .w(px(largeur))
        .p(px(24.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .rounded(RADIUS_LG)
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line_strong)
}

fn au_centre(d: impl IntoElement) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(24.))
        .child(d)
}

fn texte(t: &Tokens, s: impl Into<SharedString>) -> Div {
    div()
        .text_color(t.text_muted)
        .line_height(px(20.))
        .child(s.into())
}

/// Le nom de l'onglet pour la phrase de la carte : « Dossiers et Pilotage ».
fn noms(onglets: &[Onglet]) -> String {
    let v: Vec<&str> = onglets.iter().map(|o| o.libelle()).collect();
    match v.as_slice() {
        [] => String::new(),
        [un] => (*un).to_owned(),
        [debut @ .., fin] => format!("{} et {fin}", debut.join(", ")),
    }
}

/// La scène quand l'entreprise n'est pas lisible : serveur injoignable, première lecture en
/// cours, accès bloqué. `None` : elle est lisible.
pub fn scene(app: &ReelinApp, etat: &Etat, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let adresse = app.cleis.as_ref().and_then(|c| match &c.read(cx).phase {
        reelin_socle::app::Phase::Main(s) => s.org.as_ref().map(|o| o.m.address.clone()),
        _ => None,
    });
    let corps = match etat {
        Etat::Injoignable { erreur, essai_dans } => {
            let detail = format!(
                "{} · {}",
                adresse.unwrap_or_default(),
                reelin_socle::i18n::tr_dynamic(erreur)
            );
            carte(t, 420.)
                .id("serveur-injoignable")
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(ui::icon("server", 18., t.warning_text))
                        .child(crate::kit::heading(t, "Serveur injoignable")),
                )
                .child(texte(
                    t,
                    "Reelin lit l'organisation sur le serveur, rien n'est gardé sur ce poste. \
                     Branche le réseau du bureau ou le VPN Alunites.",
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            bouton("connexion-reessayer", t, BtnKind::Primary, "Réessayer")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(c) = this.cleis.clone() {
                                        crate::connexion::reessayer(&c, cx);
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(div().text_size(TEXT_SM).text_color(t.text_faint).child(
                            if *essai_dans > 0 {
                                format!("Nouvel essai dans {essai_dans} s")
                            } else {
                                "Nouvel essai…".to_owned()
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(TEXT_SM)
                        .text_color(t.text_faint)
                        .child(
                            div()
                                .id("connexion-detail")
                                .underline()
                                .child("Détail")
                                .tooltip(ui::tip(detail)),
                        )
                        .child(
                            div()
                                .id("connexion-bac-a-sable")
                                .cursor_pointer()
                                .hover(|d| d.text_color(t.text))
                                .child("Ou ouvrir le bac à sable")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.changer_entreprise(crate::entreprise::Lieu::Essai, cx);
                                })),
                        ),
                )
        }
        Etat::Connexion => carte(t, 360.)
            .id("connexion-en-cours")
            .items_center()
            .child(ui::icon("sync", 18., t.text_faint))
            .child(texte(t, "Lecture de l'organisation sur le serveur…")),
        Etat::Bloquee => carte(t, 380.)
            .id("acces-bloque")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(ui::icon("lock", 18., t.danger_text))
                    .child(crate::kit::heading(t, "Accès bloqué")),
            )
            .child(texte(
                t,
                "Trop d'essais du code de l'organisation. Un administrateur débloque votre accès.",
            )),
        _ => return None,
    };
    Some(au_centre(corps))
}

/// La carte d'un onglet verrouillé : les onglets fermés, la carte du code de l'organisation
/// (celle du socle), et la règle en petit.
pub fn verrou(
    app: &ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> AnyElement {
    let Some(c) = app.cleis.clone() else {
        return div().into_any_element();
    };
    let fermes = crate::connexion::onglets_verrouilles(&c, cx);
    let (heures, essais) = match &c.read(cx).phase {
        reelin_socle::app::Phase::Main(s) => s
            .org
            .as_ref()
            .map(|o| (o.local.pin_hours, o.local.tries))
            .unwrap_or_default(),
        _ => (None, 0),
    };
    let regle = match (heures, essais) {
        (Some(h), e) if e > 0 => format!("Redemandé toutes les {h} h · {e} essais"),
        (Some(h), _) => format!("Redemandé toutes les {h} h"),
        (None, e) if e > 0 => format!("{e} essais"),
        _ => String::new(),
    };
    let titre = if fermes.len() == Onglet::TOUS.len() {
        "Organisation verrouillée".to_owned()
    } else if fermes.len() == 1 {
        format!("{} verrouillé", noms(&fermes))
    } else {
        format!("{} verrouillés", noms(&fermes))
    };
    let code = crate::connexion::carte_code(&c, window, cx);
    au_centre(
        div()
            .id("onglet-verrouille")
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.))
            .child(crate::kit::heading(t, titre))
            .children(code)
            .when(!regle.is_empty(), |d| {
                d.child(
                    div()
                        .id("regle-verrou")
                        .text_size(TEXT_SM)
                        .text_color(t.text_faint)
                        .child(regle)
                        .tooltip(ui::tip(
                            "Réglé par un administrateur dans Cleis, règle commune aux deux apps ; \
                             passé le nombre d'essais, un administrateur débloque",
                        )),
                )
            }),
    )
    .into_any_element()
}

/// Où en est une étape du passage : 0 à venir, 1 en cours, 2 faite, 3 arrêtée.
fn etat_etape(h: &HorsDisque, rang: u8) -> u8 {
    let ou = match h.etape {
        Etape::Comparaison => 0,
        Etape::Envoi => 1,
        Etape::Effacement => 2,
        Etape::Relecture => 3,
        Etape::Fini => 4,
        Etape::Injoignable => {
            return match rang {
                0 => 2,
                1 => 3,
                _ => 0,
            };
        }
    };
    match rang.cmp(&ou) {
        std::cmp::Ordering::Less => 2,
        std::cmp::Ordering::Equal => 1,
        std::cmp::Ordering::Greater => 0,
    }
}

fn etape(t: &Tokens, e: u8, titre: &str, detail: String) -> Div {
    let (ico, couleur): (&str, Hsla) = match e {
        2 => ("check", t.success_text),
        1 => ("sync", t.text),
        3 => ("warn", t.warning_text),
        _ => ("dot", t.text_faint),
    };
    div()
        .flex()
        .gap(px(10.))
        .child(div().pt(px(2.)).child(ui::icon(ico, 14., couleur)))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(W_MEDIUM)
                        .text_color(if e == 0 { t.text_faint } else { t.text })
                        .child(titre.to_owned()),
                )
                .when(!detail.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_faint)
                            .child(detail),
                    )
                }),
        )
}

/// La carte du passage de ce poste sur le serveur, posée au-dessus de la scène.
pub fn passage(h: &HorsDisque, t: &Tokens, cx: &mut Context<ReelinApp>) -> Div {
    let coupe = h.etape == Etape::Injoignable;
    let fini = crate::connexion::passage_fini(h);
    let (titre, phrase) = if coupe {
        (
            "Passage interrompu".to_owned(),
            "Le serveur n'a pas répondu. Rien n'a été effacé de ce poste ; Reelin reprend dès \
             que le serveur répond."
                .to_owned(),
        )
    } else if fini {
        (
            format!("{} est sur le serveur", h.nom),
            "Plus rien de l'organisation ne reste sur ce poste.".to_owned(),
        )
    } else {
        (
            format!("{} passe sur le serveur", h.nom),
            "Une seule fois : ensuite rien de l'organisation ne reste sur ce poste.".to_owned(),
        )
    };
    let etapes = [
        (
            "Comparaison avec le serveur",
            format!("{} fiches sur ce poste", h.sur_disque),
        ),
        (
            "Envoi de ce qui manque",
            if coupe {
                "Serveur injoignable : réseau du bureau ou VPN".to_owned()
            } else if h.envoyees > 0 {
                format!("{} fiches envoyées", h.envoyees)
            } else {
                String::new()
            },
        ),
        (
            "Effacement de ce poste",
            if coupe {
                "Attend que tout soit chez le serveur".to_owned()
            } else {
                format!("Plus rien de {} dans le fichier", h.nom)
            },
        ),
        (
            "Relecture depuis le serveur",
            if coupe {
                String::new()
            } else {
                "Dossiers, devis, factures, prospection".to_owned()
            },
        ),
    ];
    let mut c = carte(t, 420.)
        .id("passage-serveur")
        .child(crate::kit::heading(t, titre))
        .child(texte(t, phrase));
    for (i, (titre, detail)) in etapes.into_iter().enumerate() {
        c = c.child(etape(t, etat_etape(h, i as u8), titre, detail));
    }
    let fermer = bouton("passage-fermer", t, BtnKind::Default, "Fermer").on_click(cx.listener(
        |this, _, _, cx| {
            if let Some(c) = this.cleis.clone() {
                crate::connexion::fermer_passage(&c, cx);
            }
            cx.notify();
        },
    ));
    let mut pied = div().flex().justify_end().gap(px(10.)).child(fermer);
    if coupe {
        pied = pied.child(
            bouton("passage-reessayer", t, BtnKind::Primary, "Réessayer").on_click(cx.listener(
                |this, _, _, cx| {
                    if let Some(c) = this.cleis.clone() {
                        crate::connexion::reessayer(&c, cx);
                    }
                    cx.notify();
                },
            )),
        );
    }
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui_kit::hsla(0., 0., 0., 0.35))
        .child(c.child(pied))
}
