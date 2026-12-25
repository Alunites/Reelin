//! Reelin : le catalogue des activités (D-43, D-44, maquettes du 13/12/2026).
//!
//! Sous-page de Dossiers (navigation B) : sa colonne donne « ‹ Dossiers », l'arbre des dossiers
//! d'activités, puis les réglages de facturation. La page montre la liste (recherche, tri, prix
//! modifiables sur place, sélection et actions en lot) et la fiche de l'activité ouverte.

use super::billing::*;
use super::contacts::side_item;
use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::VersCleis;
use crate::catalogue::{self as k, ARCHIVES, Catalogue, DossierCat, Rangee, SouciCode};
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::Textarea;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Stateful, Window, div, px};
use reelin_core::droits::Droit;
use reelin_core::facturation::{Activity, Unit, uid};

/// Une case du catalogue à valider : Échap annule ; tant que la valeur diffère de celle
/// enregistrée, un cadre et deux boutons ✓ (Entrée) et ✕ (Échap) s'affichent (14/12/2026).
pub fn a_valider_case(
    s: &Session,
    key: String,
    el: gpui_kit::AnyElement,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let attente = en_attente(s, &key, cx);
    let k1 = key.clone();
    let k2 = key.clone();
    let k3 = key.clone();
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(4.))
        .capture_key_down(
            cx.listener(move |this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" && en_attente_app(this, &k1, cx) {
                    cx.stop_propagation();
                    this.bill_annuler(&k1, window, cx);
                }
            }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .rounded(RADIUS_SM)
                .when(attente, |d| d.border_1().border_color(t.focus))
                .child(el),
        )
        // Retour du 21/12/2026 : ✓ et ✕ flottent à droite de la case, par-dessus la colonne
        // suivante, au lieu de prendre sa largeur (dans une colonne étroite, le texte tapé ne se
        // voyait plus).
        .relative()
        .when(attente, |d| {
            let boutons = div()
                .flex()
                .gap(px(4.))
                .p(px(2.))
                .rounded(RADIUS_SM)
                .bg(t.surface)
                .child(
                    bouton_validation(format!("ok-{key}"), "check", t.primary, t.primary_ink, t)
                        .tooltip(tip("Valider (Entrée)"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.bill_valider(&k2, window, cx)
                        })),
                )
                .child(
                    bouton_validation(format!("no-{key}"), "x", t.surface_raised, t.text_muted, t)
                        .tooltip(tip("Annuler (Échap)"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.bill_annuler(&k3, window, cx)
                        })),
                );
            d.child(
                div().absolute().top_0().right_0().w(px(0.)).h_full().child(
                    gpui_kit::deferred(
                        gpui_kit::anchored()
                            .position_mode(gpui_kit::AnchoredPositionMode::Local)
                            .anchor(gpui_kit::Anchor::TopLeft)
                            .offset(gpui_kit::point(px(2.), px(-1.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(boutons),
                    )
                    .with_priority(2),
                ),
            )
        })
}

fn bouton_validation(
    id: String,
    nom: &str,
    fond: gpui_kit::Hsla,
    encre: gpui_kit::Hsla,
    t: &Tokens,
) -> Stateful<Div> {
    let survol = t.surface_hover;
    div()
        .id(SharedString::from(id))
        .flex_none()
        .size(px(22.))
        .rounded(RADIUS_SM)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(fond)
        .hover(move |d| d.bg(survol))
        .child(icon(nom, 12., encre))
}

/// Sous le prix modifié : ancien et nouveau prix, marge, devis en cours qui gardent l'ancien.
fn apercu_prix(
    s: &Session,
    a: &Activity,
    key: &str,
    cout: Option<i64>,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let cur = b::settings(s).currency;
    let tape = s
        .billing
        .ui
        .boxes
        .map
        .get(key)
        .map(|b| b.input.read(cx).value().to_string())
        .unwrap_or_default();
    let neuf = b::parse_cents(tape.trim());
    let avant = k::prix(a);
    let en_cours = k::devis_en_cours(s, &a.id);
    let mg = k::marge(neuf, cout);
    div()
        .w(px(280.))
        .p(px(10.))
        .rounded(RADIUS_MD)
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line_strong)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .gap(px(6.))
                .child(div().text_color(t.text_muted).child(
                    format!("{} →", avant.map(|v| b::exact(v, &cur)).unwrap_or_else(|| "—".into())),
                ))
                .child(
                    div().font_weight(W_STRONG).child(
                        neuf.map(|v| b::exact(v, &cur))
                            .unwrap_or_else(|| "illisible".into()),
                    ),
                )
                .when_some(mg, |d, m| {
                    d.child(
                        div()
                            .ml(px(6.))
                            .text_color(if m < 0 { t.danger_text } else { t.success_text })
                            .child(format!("marge {m} %")),
                    )
                }),
        )
        .child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(match en_cours {
                    0 => "Dès la validation. Les devis déjà faits gardent leur prix.".to_owned(),
                    1 => "Dès la validation. 1 devis en cours garde l'ancien prix.".to_owned(),
                    n => format!("Dès la validation. {n} devis en cours gardent l'ancien prix."),
                }),
        )
}

fn en_attente_app(app: &mut SocleApp, key: &str, cx: &gpui_kit::App) -> bool {
    app.session().is_some_and(|s| en_attente(s, key, cx))
}

/// Le clic droit sur un dossier du catalogue.
pub(crate) fn menu_dossier(
    s: &Session,
    i: usize,
    r: &mut super::ctx::Rows<'_>,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Option<()> {
    use super::ctx::{act, item};
    if !b::peut(s, Droit::Catalogue) {
        return None;
    }
    let c = k::catalogue(s);
    let d = c.dossiers.get(i)?.clone();
    let id = d.id.clone();
    let racine = d.parent.is_none();
    let freres: Vec<&DossierCat> = c.dossiers.iter().filter(|x| x.parent == d.parent).collect();
    let rang = freres.iter().position(|x| x.id == id).unwrap_or(0);
    let (i1, i2, i3, i4, i5, i6, i7) = (
        id.clone(),
        id.clone(),
        id.clone(),
        id.clone(),
        id.clone(),
        id.clone(),
        id.clone(),
    );
    r.row(act(
        item("cx-cd-renommer", t, "pen", "Renommer", None, false),
        cx,
        move |this, _, cx| this.cat_renommer(i1.clone(), cx),
    ));
    if racine {
        r.row(act(
            item(
                "cx-cd-sous",
                t,
                "folderPlus",
                "Nouveau sous-dossier",
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.cat_nouveau_dossier(Some(i2.clone()), cx),
        ));
    }
    r.row(act(
        item(
            "cx-cd-activite",
            t,
            "plus",
            "Nouvelle activité ici",
            None,
            false,
        ),
        cx,
        move |this, _, cx| {
            if let Some(s) = this.session() {
                s.billing.ui.cat_choix = Some(i3.clone());
            }
            this.cat_nouvelle_activite(cx)
        },
    ));
    r.sep();
    if rang > 0 {
        r.row(act(
            item("cx-cd-monter", t, "arrowU", "Monter", None, false),
            cx,
            move |this, _, cx| this.cat_ranger_dossier(i4.clone(), -1, cx),
        ));
    }
    if rang + 1 < freres.len() {
        r.row(act(
            item("cx-cd-descendre", t, "arrowD", "Descendre", None, false),
            cx,
            move |this, _, cx| this.cat_ranger_dossier(i5.clone(), 1, cx),
        ));
    }
    // D-51 : ranger le dossier dans un autre (un seul niveau de sous-dossiers), ou l'en sortir.
    let a_des_sous = c.dossiers.iter().any(|x| x.parent.as_ref() == Some(&id));
    let mut cibles: Vec<(Option<String>, String)> = vec![];
    if !racine {
        cibles.push((None, "Sortir au premier niveau".into()));
    }
    if !a_des_sous {
        cibles.extend(
            c.dossiers
                .iter()
                .filter(|x| x.parent.is_none() && x.id != id && d.parent.as_ref() != Some(&x.id))
                .take(12)
                .map(|x| (Some(x.id.clone()), format!("Déplacer dans {}", x.nom))),
        );
    }
    if !cibles.is_empty() {
        r.sep();
    }
    for (n, (vers, nom)) in cibles.into_iter().enumerate() {
        let i = id.clone();
        r.row(act(
            item(format!("cx-cd-vers-{n}"), t, "folder", nom, None, false),
            cx,
            move |this, _, cx| this.cat_deplacer_dossier(i.clone(), vers.clone(), cx),
        ));
    }
    r.sep();
    let i8 = id.clone();
    r.row(act(
        item(
            "cx-cd-exporter",
            t,
            "download",
            "Exporter le dossier…",
            None,
            false,
        ),
        cx,
        move |this, _, cx| {
            let avant = this.session().map(|s| {
                let ui = &mut s.billing.ui;
                ui.cat_choix = Some(i8.clone());
                std::mem::replace(&mut ui.cat_echange.seulement_dossier, true)
            });
            this.cat_exporter(cx);
            if let (Some(s), Some(avant)) = (this.session(), avant) {
                s.billing.ui.cat_echange.seulement_dossier = avant;
            }
        },
    ));
    r.row(act(
        item(
            "cx-cd-archiver",
            t,
            "archive",
            "Archiver ses activités",
            None,
            false,
        ),
        cx,
        move |this, _, cx| {
            let ids = this
                .session()
                .map(|s| {
                    let c = k::catalogue(s);
                    let tous = c.sous_arbre(&i6);
                    c.fiches
                        .iter()
                        .filter(|f| f.dossier.as_ref().is_some_and(|d| tous.contains(d)))
                        .map(|f| f.id.clone())
                        .collect()
                })
                .unwrap_or_default();
            this.cat_archiver(ids, true, cx)
        },
    ));
    r.row(act(
        item(
            "cx-cd-supprimer",
            t,
            "trash",
            "Supprimer le dossier",
            None,
            true,
        ),
        cx,
        move |this, _, cx| this.cat_supprimer_dossier(i7.clone(), cx),
    ));
    Some(())
}

/// Des activités tirées vers un dossier de la colonne (14/12/2026).
#[derive(Clone)]
pub struct ActivitesGlissees {
    pub ids: Vec<String>,
    pub noms: Vec<String>,
}

/// Ce qui suit la souris pendant le glisser : le nombre et les premiers noms.
pub struct FantomeActivites(ActivitesGlissees, gpui_kit::Point<gpui_kit::Pixels>);

impl gpui_kit::Render for FantomeActivites {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::tokens(cx);
        let n = self.0.ids.len();
        let titre = if n == 1 {
            self.0.noms.first().cloned().unwrap_or_default()
        } else {
            format!("{n} activités")
        };
        let detail = if n > 1 {
            let mut v = self
                .0
                .noms
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            if n > 2 {
                v.push('…');
            }
            v
        } else {
            String::new()
        };
        // GPUI place la vue au point saisi : on la décale pour qu'elle suive la pointe.
        let decalage = self.1;
        div()
            .pl(decalage.x + px(14.))
            .pt(decalage.y + px(10.))
            .child(
                div()
                    .h(px(30.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(RADIUS_MD)
                    .bg(t.surface_raised)
                    .border_1()
                    .border_color(t.focus)
                    .shadow_lg()
                    .opacity(0.95)
                    .text_size(TEXT_MD)
                    .font_weight(W_MEDIUM)
                    .text_color(t.text)
                    .child(icon("grip", 12., t.text_muted))
                    .child(titre)
                    .when(!detail.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(TEXT_XS)
                                .font_weight(W_REGULAR)
                                .text_color(t.text_faint)
                                .child(detail),
                        )
                    }),
            )
    }
}

/// La colonne de la sous-page : retour, catalogue, réglages de facturation.
pub fn sidebar(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Stateful<Div> {
    let v = s.billing.ui.view;
    let choix = s.billing.ui.cat_choix.clone();
    let r = b::rates(s);
    let c = k::catalogue(s);
    let admin = b::peut(s, Droit::Catalogue);
    let sur_catalogue = v == View::Rates;
    let total = r.activities.iter().filter(|a| !c.archivee(&a.id)).count();
    let archivees = r.activities.iter().filter(|a| c.archivee(&a.id)).count();
    let choisir = |ch: Option<String>| {
        move |this: &mut SocleApp,
              _: &gpui_kit::ClickEvent,
              window: &mut Window,
              cx: &mut Context<SocleApp>| {
            this.bill_focus(window, cx);
            if let Some(s) = this.session() {
                s.billing.ui.cat_choix = ch.clone();
                s.billing.ui.cat_sel.clear();
            }
            this.bill_go(View::Rates, cx)
        }
    };
    let mut liste = div()
        .id("cat-side-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            side_item("cat-retour", t, Some("chevronL"), "Dossiers", None, false)
                .tooltip(tip("Revenir aux dossiers"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.bill_focus(window, cx);
                    this.bill_go(View::Projects(Pick::All), cx)
                }))
                .test_support(),
        )
        .child(div().h(px(6.)))
        .child(section_titre(t, "Catalogue"))
        .child(
            side_item(
                "cat-tout",
                t,
                Some("tag"),
                "Toutes les activités",
                Some(total),
                sur_catalogue && choix.is_none(),
            )
            .on_click(cx.listener(choisir(None)))
            .test_support(),
        );
    let renomme = s.billing.ui.cat_renomme.clone();
    for (d, sous) in c.arbre() {
        let n = k::compte(&r, &c, &d.id);
        let rang = c.dossiers.iter().position(|x| x.id == d.id).unwrap_or(0);
        let on = sur_catalogue && choix.as_deref() == Some(d.id.as_str());
        // Sous-dossiers dépliables, un niveau (19/12/2026) : ouverts par leur chevron, ou quand
        // le dossier (ou l'un de ses sous-dossiers) est choisi.
        let ouvert = |id: &str| {
            s.prefs
                .folded_sections
                .contains(&format!("cat-ouvert:{id}"))
                || choix.as_deref().is_some_and(|x| {
                    x == id || c.dossier(x).and_then(|y| y.parent.as_deref()) == Some(id)
                })
        };
        if sous && !d.parent.as_deref().is_some_and(ouvert) {
            continue;
        }
        let a_des_sous = !sous
            && c.dossiers
                .iter()
                .any(|x| x.parent.as_deref() == Some(&d.id));
        if admin && renomme.as_deref() == Some(d.id.as_str()) {
            let key = format!("catd.{}.side.nom", d.id);
            liste = liste.child(
                div()
                    .pl(px(if sous { 32. } else { 16. }))
                    .h(CONTROL_MD)
                    .px(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(RADIUS_MD)
                    .bg(t.surface_active)
                    .child(icon("folder", 14., t.text_muted))
                    .child(a_valider_case(
                        s,
                        key.clone(),
                        field_box(s, key, &d.nom, "Nom du dossier", t, false),
                        t,
                        cx,
                    )),
            );
            continue;
        }
        let item = side_item(
            SharedString::from(format!("cat-d-{}", d.id)),
            t,
            Some("folder"),
            d.nom.clone(),
            Some(n),
            on,
        )
        .on_click(cx.listener(choisir(Some(d.id.clone()))))
        .when(admin, |e| {
            let lit = t.accent_soft;
            let bord = t.focus;
            let cible = d.id.clone();
            e.on_mouse_down(
                gpui_kit::MouseButton::Right,
                on_right(BillTarget::CatDossier(rang), cx),
            )
            .drag_over::<ActivitesGlissees>(move |d, _, _, _| {
                d.bg(lit).border_1().border_color(bord)
            })
            .on_drop(cx.listener(move |this, g: &ActivitesGlissees, _, cx| {
                this.cat_deplacer(g.ids.clone(), Some(cible.clone()), cx)
            }))
        })
        .test_support();
        let cle = format!("cat-ouvert:{}", d.id);
        let ouvre = ouvert(&d.id);
        let chevron = div()
            .id(SharedString::from(format!("cat-chev-{}", d.id)))
            .flex_none()
            .w(px(16.))
            .h(CONTROL_MD)
            .flex()
            .items_center()
            .justify_center()
            .when(a_des_sous, |e| {
                e.cursor_pointer()
                    .rounded(RADIUS_SM)
                    .hover(|e| e.bg(t.surface_hover))
                    .child(icon(
                        if ouvre { "chevron" } else { "chevronR" },
                        12.,
                        t.text_muted,
                    ))
                    .tooltip(tip(if ouvre {
                        "Replier les sous-dossiers"
                    } else {
                        "Déplier les sous-dossiers"
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let k = cle.clone();
                        this.update_prefs(
                            |p| {
                                if !p.folded_sections.remove(&k) {
                                    p.folded_sections.insert(k);
                                }
                            },
                            cx,
                        );
                    }))
            });
        liste = liste.child(
            div()
                .flex()
                .items_center()
                .when(sous, |e| e.pl(px(32.)))
                .when(!sous, |e| e.child(chevron))
                .child(div().flex_1().min_w_0().child(item)),
        );
    }
    if admin {
        liste = liste.child(
            div()
                .id("cat-nouveau-dossier")
                .h(CONTROL_MD)
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .text_color(t.text_faint)
                .hover(|d| d.bg(t.surface_hover).text_color(t.text_muted))
                .child(icon("plus", 16., t.text_faint))
                .child("Nouveau dossier")
                .on_click(cx.listener(|this, _, _, cx| this.cat_nouveau_dossier(None, cx)))
                .test_support(),
        );
    }
    liste = liste.child(
        side_item(
            "cat-archives",
            t,
            Some("archive"),
            "Archivées",
            Some(archivees),
            sur_catalogue && choix.as_deref() == Some(ARCHIVES),
        )
        .tooltip(tip("Retirées du catalogue, gardées pour les anciens devis"))
        .on_click(cx.listener(choisir(Some(ARCHIVES.to_owned()))))
        .test_support(),
    );
    if admin {
        // D-75 (maquettes « CatalogueImport » et « CatalogueExport »).
        liste = liste.child(
            side_item(
                "cat-echange",
                t,
                Some("upload"),
                "Importer, exporter",
                None,
                v == View::CatEchange,
            )
            .tooltip(tip(
                "Passer le catalogue d'une organisation à l'autre, ou retoucher les prix dans Excel",
            ))
            .on_click(cx.listener(|this, _, window, cx| {
                this.bill_focus(window, cx);
                this.bill_go(View::CatEchange, cx)
            }))
            .test_support(),
        );
    }
    if admin {
        liste = liste
            .child(div().h(px(6.)))
            .child(
                div()
                    .id("cat-titre-reglages")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(section_titre(t, "Réglages de facturation"))
                    .child(icon("lock", 12., t.text_faint))
                    .tooltip(tip("Visible avec le droit Facturation")),
            )
            .child(
                side_item(
                    "cat-couts",
                    t,
                    Some("pie"),
                    "Coûts et marges",
                    None,
                    v == View::Costs,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.bill_focus(window, cx);
                    this.bill_go(View::Costs, cx)
                }))
                .test_support(),
            )
            .child(
                side_item(
                    "cat-modeles",
                    t,
                    Some("file"),
                    "Modèles de devis",
                    Some(b::modeles(s).len()),
                    v == View::Modeles,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.bill_focus(window, cx);
                    this.bill_go(View::Modeles, cx)
                }))
                .test_support(),
            )
            .child(
                side_item(
                    "cat-habillage",
                    t,
                    Some("palette"),
                    "Habillage des marques",
                    None,
                    false,
                )
                .tooltip(tip(
                    "Logo, couleur, mention, pied de page, CGV et polices de chaque marque",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.reelin_demande = Some(crate::reelin::Demande::Habillage);
                    }
                    cx.notify();
                })),
            )
            .child(
                side_item(
                    "cat-entreprise",
                    t,
                    Some("gear"),
                    "Entreprise et mentions",
                    None,
                    false,
                )
                .tooltip(tip(
                    "Raison sociale, SIREN, TVA, numérotation, paiement, banque",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.tab = crate::app::Tab::Settings;
                        s.settings_page = "Billing";
                    }
                    cx.notify();
                }))
                .test_support(),
            );
    }
    div()
        .id("billing-sidebar")
        .w(crate::ui::panel_width(s, "billing-side", SIDEBAR_W))
        .flex_none()
        .h_full()
        .map(|d| crate::ui::side_bg(d, "billing", s, t))
        .border_r_1()
        .border_color(t.line)
        .p(px(8.))
        .flex()
        .flex_col()
        .child(liste)
}

fn section_titre(t: &Tokens, s: &str) -> Div {
    div()
        .px(px(8.))
        .pt(px(8.))
        .pb(px(2.))
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_faint)
        .child(s.to_owned())
}

/// Les colonnes de la liste : (clé de tri, largeur, titre, info-bulle).
const COLS: [(&str, Col, &str, &str); 8] = [
    ("", col(34.), "", ""),
    ("code", col(104.), "Code", ""),
    (
        "nom",
        FILL,
        "Activité",
        "Trier par nom ; un troisième clic revient à l'ordre du catalogue",
    ),
    ("unite", col(76.), "Unité", ""),
    (
        "prix",
        num(124.),
        "Prix HT",
        "Prix de vente par unité ; un devis garde le prix du jour où la ligne est ajoutée",
    ),
    (
        "cout",
        num(100.),
        "Coût",
        "Coût de revient par unité, visible avec le droit Facturation",
    ),
    ("marge", num(70.), "Marge", ""),
    ("marques", col(86.), "Marques", ""),
];

fn unite(u: Unit) -> &'static str {
    match u {
        Unit::Day => "Jour",
        Unit::Hour => "Heure",
        Unit::Flat => "Forfait",
    }
}

/// La page du catalogue.
pub fn page(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let ui = &s.billing.ui;
    let cur = b::settings(s).currency;
    let admin = b::peut(s, Droit::Catalogue);
    let r = b::rates(s);
    let c = k::catalogue(s);
    let choix = ui.cat_choix.clone();
    let q = query(s, "cat", cx);
    let mut acts = k::montrees(&r, &c, choix.as_deref(), &q);
    // Sans tri : l'ordre du catalogue, rangé à la main (25/12/2026).
    let (cle, desc) = ui.cat_tri.unwrap_or_default();
    c.ordonner(&mut acts);
    acts.sort_by(|a, z| {
        let fa = c.fiche(&a.id);
        let fz = c.fiche(&z.id);
        let o = match cle {
            "code" => fa
                .map(|f| f.code.as_str())
                .unwrap_or("")
                .cmp(fz.map(|f| f.code.as_str()).unwrap_or("")),
            "prix" => k::prix(a).cmp(&k::prix(z)),
            "cout" => fa.and_then(|f| f.cout).cmp(&fz.and_then(|f| f.cout)),
            "marge" => k::marge(k::prix(a), fa.and_then(|f| f.cout))
                .cmp(&k::marge(k::prix(z), fz.and_then(|f| f.cout))),
            "unite" => unite(a.unit).cmp(unite(z.unit)),
            "nom" => cleis_core::text::fold(&a.name).cmp(&cleis_core::text::fold(&z.name)),
            _ => std::cmp::Ordering::Equal,
        };
        if desc { o.reverse() } else { o }
    });
    let titre: String = match choix.as_deref() {
        None => "Toutes les activités".into(),
        Some(ARCHIVES) => "Archivées".into(),
        Some(d) => c.chemin(Some(d)),
    };
    let dossier_choisi = choix
        .as_deref()
        .filter(|d| *d != ARCHIVES)
        .and_then(|d| c.dossier(d))
        .cloned();
    let sel = ui.cat_sel.clone();
    let soucis = c.codes_a_corriger(&r);
    let a_corriger = soucis.len();
    // Retour du 25/12/2026 : les dossiers se voient au centre. Une recherche, un tri par prix, coût,
    // marge ou unité, et les archives gardent une liste d'un seul tenant.
    let par_dossier =
        q.is_empty() && choix.as_deref() != Some(ARCHIVES) && matches!(cle, "" | "nom" | "code");
    let rangeable = admin && par_dossier && cle.is_empty();
    let rangees: Vec<Rangee> = if par_dossier {
        k::rangees(&c, choix.as_deref(), &acts, |d| {
            s.prefs.folded_sections.contains(&cle_repli(d))
        })
    } else {
        acts.iter().copied().map(Rangee::Activite).collect()
    };
    // Cocher tout ne prend que ce qui se voit : rien sous un dossier replié.
    let visibles: Vec<String> = rangees
        .iter()
        .filter_map(|x| match x {
            Rangee::Activite(a) => Some(a.id.clone()),
            Rangee::Titre { .. } => None,
        })
        .collect();
    let tous_coches = !visibles.is_empty() && visibles.iter().all(|i| sel.contains(i));

    // En-tête : nom du dossier (modifiable), nombre, actions sur le dossier.
    let mut tete = div()
        .px(px(16.))
        .pt(px(12.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(match (&dossier_choisi, admin) {
            (Some(d), true) => div()
                .w(px(260.))
                .text_size(TEXT_LG)
                .font_weight(W_STRONG)
                .child(a_valider_case(
                    s,
                    format!("catd.{}.nom", d.id),
                    bare_box(s, format!("catd.{}.nom", d.id), &d.nom, "Nom du dossier", t),
                    t,
                    cx,
                ))
                .into_any_element(),
            _ => div()
                .text_size(TEXT_LG)
                .font_weight(W_STRONG)
                .child(titre.clone())
                .into_any_element(),
        })
        .child(div().text_color(t.text_faint).child(format!(
            "{} activité{}",
            acts.len(),
            if acts.len() > 1 { "s" } else { "" }
        )))
        .child(div().flex_1());
    if let (Some(d), true) = (&dossier_choisi, admin) {
        if d.parent.is_none() {
            let id = d.id.clone();
            tete = tete.child(
                button("cat-sous-dossier", t, BtnKind::Ghost, true)
                    .child(icon("plus", 14., t.text_muted))
                    .child("Sous-dossier")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cat_nouveau_dossier(Some(id.clone()), cx)
                    }))
                    .test_support(),
            );
        }
        let id = d.id.clone();
        tete = tete.child(
            icon_button("cat-suppr-dossier", t, "trash", true)
                .tooltip(tip(
                    "Supprimer le dossier ; ses activités remontent d'un niveau",
                ))
                .on_click(
                    cx.listener(move |this, _, _, cx| this.cat_supprimer_dossier(id.clone(), cx)),
                )
                .test_support(),
        );
    }

    let outils = div()
        .px(px(16.))
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .when(admin && choix.as_deref() != Some(ARCHIVES), |d| {
            d.child(
                button("cat-nouvelle", t, BtnKind::Primary, false)
                    .child(icon("plus", 14., t.primary_ink))
                    .child("Activité")
                    .on_click(cx.listener(|this, _, _, cx| this.cat_nouvelle_activite(cx)))
                    .test_support(),
            )
        })
        .child(search(s, "cat", "Nom, code, texte du devis", t, cx))
        .child(div().flex_1())
        .when(admin && a_corriger > 0, |d| {
            // D-74 : les activités d'avant les codes, ou au code saisi à la main.
            d.child(
                button("cat-codes", t, BtnKind::Ghost, true)
                    .child(icon("tag", 14., t.text_muted))
                    .child(format!(
                        "{a_corriger} code{} à corriger",
                        if a_corriger > 1 { "s" } else { "" }
                    ))
                    .tooltip(tip(
                        "Codes absents, en double ou hors règle, archives comprises : Reelin en donne de nouveaux ; annulable par Ctrl+Z",
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.cat_donner_codes(cx)))
                    .test_support(),
            )
        });

    // Barre de sélection : actions en lot.
    let barre = (!sel.is_empty() && admin).then(|| {
        let archives = choix.as_deref() == Some(ARCHIVES);
        div()
            .mx(px(16.))
            .mb(px(8.))
            .h(px(36.))
            .px(px(12.))
            .rounded(RADIUS_MD)
            .bg(t.accent_soft)
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .font_weight(W_MEDIUM)
                    .mr(px(6.))
                    .child(format!("{} sélectionnée{}", sel.len(), if sel.len() > 1 { "s" } else { "" })),
            )
            .child(
                div()
                    .relative()
                    .child(
                        button("cat-deplacer", t, BtnKind::Ghost, true)
                            .child(icon("folder", 14., t.text_muted))
                            .child("Déplacer")
                            .on_click(cx.listener(|this, _, _, cx| this.bill_menu(Menu::CatMove(false), cx)))
                            .test_support(),
                    )
                    .when(ui.menu == Some(Menu::CatMove(false)), |d| d.child(menu_dossiers(&c, false, t, cx))),
            )
            .child(
                div()
                    .relative()
                    .child(
                        button("cat-prix", t, BtnKind::Ghost, true)
                            .child(icon("euro", 14., t.text_muted))
                            .child("Modifier les prix")
                            .tooltip(tip("Hausse ou baisse en pour cent, arrondie à l'euro ; notée dans l'historique"))
                            .on_click(cx.listener(|this, _, _, cx| this.bill_menu(Menu::CatPrice, cx)))
                            .test_support(),
                    )
                    .when(ui.menu == Some(Menu::CatPrice), |d| d.child(menu_prix(s, t, cx))),
            )
            .child(
                button("cat-archiver", t, BtnKind::Ghost, true)
                    .child(icon("archive", 14., t.text_muted))
                    .child(if archives { "Restaurer" } else { "Archiver" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let ids = this.session().map(|s| s.billing.ui.cat_sel.clone()).unwrap_or_default();
                        this.cat_archiver(ids, !archives, cx)
                    }))
                    .test_support(),
            )
            .child(div().flex_1())
            .child(
                icon_button("cat-deselect", t, "x", true)
                    .tooltip(tip("Tout désélectionner"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.billing.ui.cat_sel.clear();
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
    });

    // La liste.
    let mut tete_liste = div()
        .h(px(32.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .text_size(TEXT_SM)
        .text_color(t.text_muted);
    for (cle_col, cc, nom, aide) in COLS {
        if cle_col == "cout" && !admin {
            continue;
        }
        if cle_col.is_empty() {
            let ids = visibles.clone();
            tete_liste = tete_liste.child(cell(
                cc,
                div()
                    .id("cat-tout-cocher")
                    .child(tick_box(t, tous_coches))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            let sel = &mut s.billing.ui.cat_sel;
                            if tous_coches {
                                sel.retain(|x| !ids.contains(x));
                            } else {
                                for i in &ids {
                                    if !sel.contains(i) {
                                        sel.push(i.clone());
                                    }
                                }
                            }
                        }
                        cx.notify();
                    }))
                    .test_support(),
            ));
            continue;
        }
        let on = cle == cle_col;
        let fleche = if on {
            if desc { " ↓" } else { " ↑" }
        } else {
            ""
        };
        let triable = cle_col != "marques";
        tete_liste = tete_liste.child(cell(
            cc,
            div()
                .id(SharedString::from(format!("cat-tri-{cle_col}")))
                .when(triable, |d| {
                    d.cursor_pointer().hover(|d| d.text_color(t.text))
                })
                .when(on, |d| d.text_color(t.text))
                .when(!aide.is_empty(), |d| d.tooltip(tip(aide)))
                // Aligné sur le texte des cases modifiables.
                .when(admin && matches!(cle_col, "nom" | "cout"), |d| {
                    d.pl(px(10.))
                })
                .child(format!("{nom}{fleche}"))
                .when(triable, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            // Un sens, l'autre, puis l'ordre du catalogue.
                            let premier = matches!(cle_col, "prix" | "cout" | "marge");
                            s.billing.ui.cat_tri = match s.billing.ui.cat_tri {
                                Some((k, d)) if k == cle_col && d == premier => {
                                    Some((cle_col, !premier))
                                }
                                Some((k, _)) if k == cle_col => None,
                                _ => Some((cle_col, premier)),
                            };
                        }
                        cx.notify();
                    }))
                })
                .test_support(),
        ));
    }
    let mut lignes = div().flex().flex_col().child(tete_liste);
    for x in &rangees {
        let a = match x {
            Rangee::Activite(a) => *a,
            Rangee::Titre {
                dossier,
                nombre,
                replie,
            } => {
                lignes = lignes.child(
                    titre_dossier(*dossier, *nombre, *replie, admin, &c, t, cx).test_support(),
                );
                continue;
            }
        };
        let souci = soucis.iter().find(|(i, _)| *i == a.id).map(|(_, x)| x);
        let f = c.fiche(&a.id);
        let p = k::prix(a);
        let cout = f.and_then(|f| f.cout);
        let ouverte = ui.cat_fiche.as_deref() == Some(a.id.as_str());
        let coche = sel.contains(&a.id);
        let id = a.id.clone();
        let id2 = a.id.clone();
        let modif = f
            .and_then(|f| f.historique.first())
            .filter(|h| cleis_core::now() - h.quand < 30 * 86_400);
        let mut l = div()
            .id(SharedString::from(format!("cat-l-{}", a.id)))
            .h(px(38.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .cursor_pointer()
            .when(ouverte, |d| d.bg(t.accent_soft))
            .when(!ouverte, |d| d.hover(|d| d.bg(t.surface_hover)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.billing.ui.cat_fiche = Some(id.clone());
                }
                cx.notify();
            }))
            // Glisser vers un dossier de la colonne : la sélection si la ligne en fait partie.
            .when(admin, |d| {
                let (ids, noms) = if coche {
                    (
                        sel.clone(),
                        acts.iter()
                            .filter(|x| sel.contains(&x.id))
                            .map(|x| x.name.clone())
                            .collect::<Vec<_>>(),
                    )
                } else {
                    (vec![a.id.clone()], vec![a.name.clone()])
                };
                d.on_drag(ActivitesGlissees { ids, noms }, |g, decalage, _, cx| {
                    let g = g.clone();
                    cx.new(|_| FantomeActivites(g, decalage))
                })
            })
            .when(rangeable, |d| {
                // La poignée, au survol : le nom est une case, il ne se tire pas.
                let g = SharedString::from(format!("cat-g-{}", a.id));
                d.relative()
                    .group(g.clone())
                    .child(
                        div()
                            .absolute()
                            .left(px(-3.))
                            .top_0()
                            .bottom_0()
                            .flex()
                            .items_center()
                            .invisible()
                            .group_hover(g, |d| d.visible())
                            .child(icon("grip", 12., t.text_faint)),
                    )
                    .child(zone_rang(&a.id, false, t, cx))
                    .child(zone_rang(&a.id, true, t, cx))
            })
            .child(cell(
                COLS[0].1,
                div()
                    .id(SharedString::from(format!("cat-c-{}", a.id)))
                    .child(tick_box(t, coche))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(s) = this.session() {
                            let sel = &mut s.billing.ui.cat_sel;
                            match sel.iter().position(|x| *x == id2) {
                                Some(i) => {
                                    sel.remove(i);
                                }
                                None => sel.push(id2.clone()),
                            }
                        }
                        cx.notify();
                    }))
                    .test_support(),
            ))
            .child(cell(
                COLS[1].1,
                // D-74 : le code est donné par Reelin, jamais saisi.
                div()
                    .id(SharedString::from(format!("cat-code-{}", a.id)))
                    .w_full()
                    .text_color(t.text_muted)
                    .child(
                        f.map(|f| f.code.clone())
                            .filter(|c| !c.is_empty())
                            .unwrap_or_else(|| "—".into()),
                    )
                    .when_some(souci, |d, x| {
                        d.text_color(t.warning_text).tooltip(tip(match x {
                            SouciCode::Absent => "Sans code".to_owned(),
                            SouciCode::HorsRegle => "Code hors règle".to_owned(),
                            SouciCode::Double(autre) => {
                                format!("Code en double, déjà celui de « {autre} »")
                            }
                        }))
                    }),
            ))
            .child(cell(
                COLS[2].1,
                // Nom, et son dossier en dessous quand la liste mêle plusieurs dossiers.
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(W_MEDIUM)
                            .child(if admin {
                                a_valider_case(
                                    s,
                                    format!("cat.{}.nom", a.id),
                                    bare_box(
                                        s,
                                        format!("cat.{}.nom", a.id),
                                        &a.name,
                                        "Activité",
                                        t,
                                    ),
                                    t,
                                    cx,
                                )
                                .into_any_element()
                            } else {
                                div().child(a.name.clone()).into_any_element()
                            }),
                    )
                    .when(!par_dossier, |d| {
                        d.child(
                            div()
                                .when(admin, |d| d.pl(px(10.)))
                                .mt(px(-4.))
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(c.chemin(f.and_then(|f| f.dossier.as_deref()))),
                        )
                    }),
            ))
            .child(cell(
                COLS[3].1,
                div().text_color(t.text_muted).child(unite(a.unit)),
            ))
            .child(cell(
                COLS[4].1,
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(6.))
                    .when_some(modif, |d, h| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("cat-h-{}", a.id)))
                                .child(icon("clock", 12., t.warning_text))
                                .tooltip(tip(format!(
                                    "Prix changé le {} ({} avant)",
                                    b::short_day(h.quand.div_euclid(86_400)),
                                    h.avant
                                        .map(|v| b::exact(v, &cur))
                                        .unwrap_or_else(|| "—".into())
                                ))),
                        )
                    })
                    .child(div().relative().child(if admin {
                        let key = format!("cat.{}.prix", a.id);
                        let attente = en_attente(s, &key, cx);
                        div()
                            .flex()
                            .justify_end()
                            .child(div().w(px(90.)).child(a_valider_case(
                                s,
                                key.clone(),
                                field_box(
                                    s,
                                    key.clone(),
                                    &p.map(|v| b::exact(v, &cur)).unwrap_or_default(),
                                    "—",
                                    t,
                                    true,
                                ),
                                t,
                                cx,
                            )))
                            .relative()
                            .when(attente, |d| {
                                d.child(popup_below_left(
                                    apercu_prix(s, a, &key, cout, t, cx),
                                    CONTROL_SM,
                                ))
                            })
                            .into_any_element()
                    } else {
                        div()
                            .child(p.map(|v| b::exact(v, &cur)).unwrap_or_default())
                            .into_any_element()
                    })),
            ));
        if admin {
            let key = format!("cat.{}.cout", a.id);

            l = l.child(cell(
                COLS[5].1,
                div()
                    .w_full()
                    .flex()
                    .justify_end()
                    .text_color(t.text_muted)
                    // Retour du 18/12/2026 : le coût se lit et se modifie comme le prix (case
                    // bordée), au lieu d'un texte sans cadre. Retour du 21/12 : ✓ et ✕ flottent à
                    // droite (`a_valider_case`), la case garde sa largeur.
                    .child(div().flex_none().w(px(84.)).child(a_valider_case(
                        s,
                        key.clone(),
                        field_box(
                            s,
                            key,
                            &cout.map(|v| b::exact(v, &cur)).unwrap_or_default(),
                            "—",
                            t,
                            true,
                        ),
                        t,
                        cx,
                    ))),
            ));
        }
        let mg = k::marge(p, cout);
        l = l
            .child(cell(
                COLS[6].1,
                div()
                    .text_color(match mg {
                        Some(m) if m < 0 => t.danger_text,
                        Some(_) => t.success_text,
                        None => t.text_faint,
                    })
                    .child(mg.map(|m| format!("{m} %")).unwrap_or_else(|| "—".into())),
            ))
            .child(cell(
                COLS[7].1,
                points_marques(s, f.map(|f| f.marques.as_slice()).unwrap_or(&[]), t),
            ));
        lignes = lignes.child(l.test_support());
    }
    if rangees.is_empty() {
        lignes = lignes.child(
            div()
                .p(px(24.))
                .text_color(t.text_faint)
                .child(if q.is_empty() {
                    "Aucune activité ici"
                } else {
                    "Aucune activité trouvée"
                }),
        );
    }

    let liste = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(tete)
        .child(outils)
        .children(barre)
        .child(crate::scroll::area(
            "cat-liste",
            &s.scrolls,
            div()
                .id("cat-liste")
                .flex_1()
                .overflow_y_scroll()
                .px(px(16.))
                .pb(px(16.))
                .child(lignes),
            t,
            cx,
        ));

    let fiche = ui
        .cat_fiche
        .as_deref()
        .and_then(|id| r.activities.iter().find(|a| a.id == id))
        .map(|a| panneau(s, a, &c, t, cx));
    // Le panneau garde sa place, vide tant qu'aucune activité n'est ouverte : la liste ne bouge
    // pas sous la souris quand on clique une case.
    let fiche = fiche.unwrap_or_else(|| {
        div()
            .id("cat-fiche-vide")
            .w(px(340.))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(t.line)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .text_color(t.text_faint)
            .child(icon("tag", 20., t.text_faint))
            .child("Aucune activité ouverte")
    });
    div().flex_1().min_h_0().flex().child(liste).child(fiche)
}

/// La moitié haute (ou basse) d'une ligne, pendant qu'on en glisse une : un trait à son bord montre
/// où elle se posera.
fn zone_rang(id: &str, bas: bool, t: &Tokens, cx: &mut Context<SocleApp>) -> Stateful<Div> {
    let trait_ = t.accent_text;
    let pres_de = id.to_owned();
    div()
        .id(SharedString::from(format!(
            "cat-z{}-{id}",
            if bas { "b" } else { "h" }
        )))
        .absolute()
        .left_0()
        .right_0()
        .h(gpui_kit::relative(0.5))
        .when(bas, |d| d.bottom_0())
        .when(!bas, |d| d.top_0())
        .drag_over::<ActivitesGlissees>(move |d, _, _, _| {
            if bas {
                d.border_b_2().border_color(trait_)
            } else {
                d.border_t_2().border_color(trait_)
            }
        })
        .on_drop(cx.listener(move |this, g: &ActivitesGlissees, _, cx| {
            cx.stop_propagation();
            this.cat_ranger(g.ids.clone(), pres_de.clone(), bas, cx)
        }))
}

/// Le repli d'un dossier au centre, gardé sur le poste (vide : les activités sans dossier).
fn cle_repli(dossier: &str) -> String {
    format!("cat-plie:{dossier}")
}

/// Le titre d'un dossier dans la liste : replie ses activités, et reçoit celles qu'on y glisse.
fn titre_dossier(
    dossier: Option<&DossierCat>,
    nombre: usize,
    replie: bool,
    admin: bool,
    c: &Catalogue,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Stateful<Div> {
    let id = dossier.map(|d| d.id.clone());
    let sous = dossier.is_some_and(|d| d.parent.is_some());
    let cle = cle_repli(id.as_deref().unwrap_or(""));
    let rang = id
        .as_ref()
        .and_then(|i| c.dossiers.iter().position(|x| x.id == *i));
    let (lit, bord) = (t.accent_soft, t.focus);
    div()
        .id(SharedString::from(format!(
            "cat-t-{}",
            id.as_deref().unwrap_or("sans")
        )))
        .h(px(34.))
        .px(px(8.))
        .when(sous, |d| d.pl(px(28.)))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(t.line)
        .when(!sous, |d| d.bg(t.surface))
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(icon(
            if replie { "chevronR" } else { "chevron" },
            12.,
            t.text_muted,
        ))
        .child(icon("folder", 14., t.text_muted))
        .child(
            div()
                .font_weight(if sous { W_MEDIUM } else { W_STRONG })
                .child(dossier.map_or_else(|| "Sans dossier".into(), |d| d.nom.clone())),
        )
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(nombre.to_string()),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            let k = cle.clone();
            this.update_prefs(
                |p| {
                    if !p.folded_sections.remove(&k) {
                        p.folded_sections.insert(k);
                    }
                },
                cx,
            );
        }))
        .when(admin, |d| {
            d.drag_over::<ActivitesGlissees>(move |d, _, _, _| {
                d.bg(lit).border_1().border_color(bord)
            })
            .on_drop(cx.listener(move |this, g: &ActivitesGlissees, _, cx| {
                this.cat_deplacer(g.ids.clone(), id.clone(), cx)
            }))
            .when_some(rang, |d, rang| {
                d.on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    on_right(BillTarget::CatDossier(rang), cx),
                )
            })
        })
}

/// Les points de couleur des marques d'une activité (toutes : aucun point).
fn points_marques(s: &Session, noms: &[String], t: &Tokens) -> Div {
    let mut d = div().flex().gap(px(4.));
    for (n, coul) in &s.billing.ui.marques {
        if noms.contains(n) {
            d = d.child(div().size(px(8.)).rounded(px(4.)).bg(*coul));
        }
    }
    if noms.is_empty() {
        d = d.child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child("Toutes"),
        );
    }
    d
}

/// Choisir un dossier : pour la sélection (`fiche` faux) ou pour l'activité ouverte.
fn menu_dossiers(
    c: &Catalogue,
    fiche: bool,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> gpui_kit::AnyElement {
    let mut m = menu_box(t)
        .id("cat-menu-dossiers")
        .min_w(px(220.))
        .max_h(px(360.))
        .overflow_y_scroll();
    let mut cibles: Vec<(Option<String>, String, bool)> =
        vec![(None, "Sans dossier".into(), false)];
    for (d, sous) in c.arbre() {
        cibles.push((Some(d.id.clone()), d.nom.clone(), sous));
    }
    for (i, (id, nom, sous)) in cibles.into_iter().enumerate() {
        m = m.child(
            menu_item(
                SharedString::from(format!("cat-md-{i}")),
                t,
                Some("folder"),
                nom,
                false,
            )
            .when(sous, |d| d.pl(px(26.)))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let ids = this
                    .session()
                    .map(|s| {
                        if fiche {
                            s.billing.ui.cat_fiche.clone().into_iter().collect()
                        } else {
                            s.billing.ui.cat_sel.clone()
                        }
                    })
                    .unwrap_or_default();
                this.cat_deplacer(ids, id.clone(), cx)
            }))
            .test_support(),
        );
    }
    popup_below_left(drop_in(m.test_support()), CONTROL_SM).into_any_element()
}

/// Hausse ou baisse des prix de la sélection.
fn menu_prix(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> gpui_kit::AnyElement {
    let mut rapides = div().flex().flex_wrap().gap(px(6.));
    for p in [-10i64, -5, 2, 3, 5, 10] {
        rapides = rapides.child(
            button(
                SharedString::from(format!("cat-pct-{p}")),
                t,
                BtnKind::Default,
                true,
            )
            .child(format!("{}{p} %", if p > 0 { "+" } else { "" }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.cat_ajuster(p, cx)
            }))
            .test_support(),
        );
    }
    let m = menu_box(t)
        .id("cat-menu-prix")
        .w(px(280.))
        .p(px(10.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child("Appliquer aux activités cochées"),
        )
        .child(rapides)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(90.))
                        .child(field_box(s, "dlg.cat.pct", "", "± %", t, true)),
                )
                .child(
                    button("cat-pct-ok", t, BtnKind::Primary, true)
                        .child("Appliquer")
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            let v = this
                                .session()
                                .map(|s| s.billing.ui.text("dlg.cat.pct", cx))
                                .unwrap_or_default();
                            match v
                                .trim()
                                .trim_end_matches('%')
                                .trim()
                                .replace(',', ".")
                                .parse::<f64>()
                            {
                                Ok(p) => this.cat_ajuster(p.round() as i64, cx),
                                Err(_) => {
                                    this.toast("Un pour cent, par exemple 4 ou -5".to_owned(), cx)
                                }
                            }
                        }))
                        .test_support(),
                ),
        );
    popup_below_left(drop_in(m.test_support()), CONTROL_SM).into_any_element()
}

/// Une ligne de cases sous un petit titre, dans la fiche d'une activité.
fn bloc_fiche(t: &Tokens, id: &'static str, titre: &'static str, aide: &'static str) -> Div {
    div().w_full().flex().flex_col().gap(px(4.)).child(
        div()
            .id(id)
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_faint)
            .child(titre)
            .tooltip(tip(aide)),
    )
}

/// Le prix encadré (L-07) : entre ces deux montants, le devis change le prix librement.
fn prix_encadre(
    s: &Session,
    a: &Activity,
    f: &crate::catalogue::Fiche,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Option<Div> {
    let cur = b::settings(s).currency;
    let admin = b::peut(s, Droit::Catalogue);
    if !admin && !f.encadree() {
        return None;
    }
    let mut case = |cle: &str, v: Option<i64>, ph: &'static str| {
        let texte = v.map(|x| b::exact(x, &cur)).unwrap_or_default();
        if admin {
            let key = format!("catf.{}.{cle}", a.id);
            a_valider_case(
                s,
                key.clone(),
                field_box(s, key, &texte, ph, t, true),
                t,
                cx,
            )
            .into_any_element()
        } else {
            div().child(texte).into_any_element()
        }
    };
    let bas = case("plancher", f.plancher, "Prix fixe");
    let haut = case("plafond", f.plafond, "Prix fixe");
    Some(
        bloc_fiche(
            t,
            "cat-encadre",
            "Prix modifiable dans le devis, de … à …",
            "Vides : le prix du catalogue ne se change pas dans un devis. Hors de cette fourchette, un responsable donne son accord",
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(bas))
                .child(div().text_color(t.text_faint).child("à"))
                .child(div().flex_1().min_w_0().child(haut)),
        ),
    )
}

/// Les options d'une activité (L-09) : repas à Paris ou en province, puissance fiscale…
fn options_prix(
    s: &Session,
    a: &Activity,
    f: &crate::catalogue::Fiche,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Option<Div> {
    let cur = b::settings(s).currency;
    let admin = b::peut(s, Droit::Catalogue);
    if !admin && f.options.is_empty() {
        return None;
    }
    let mut d = bloc_fiche(
        t,
        "cat-options",
        "Options",
        "Le devis propose ces options ; chacune a son prix, et son coût s'il diffère de l'objectif",
    );
    for (i, o) in f.options.iter().enumerate() {
        let mut case = |cle: &str, v: String, ph: &'static str, droite: bool| {
            if admin {
                let key = format!("cato.{}.{i}.{cle}", a.id);
                a_valider_case(s, key.clone(), field_box(s, key, &v, ph, t, droite), t, cx)
                    .into_any_element()
            } else {
                div().child(v).into_any_element()
            }
        };
        let nom = case("nom", o.nom.clone(), "Nom", false);
        let prix = case("prix", b::exact(o.prix, &cur), "Prix", true);
        let cout = case(
            "cout",
            o.cout.map(|x| b::exact(x, &cur)).unwrap_or_default(),
            "Coût",
            true,
        );
        let id = a.id.clone();
        d = d.child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(div().flex_1().min_w_0().child(nom))
                .child(div().w(px(76.)).flex_none().child(prix))
                .when(admin, |d| {
                    d.child(div().w(px(70.)).flex_none().child(cout)).child(
                        icon_button(SharedString::from(format!("cat-opt-x-{i}")), t, "x", true)
                            .tooltip(tip("Retirer cette option"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let id = id.clone();
                                this.billing_do(cx, |s| {
                                    k::changer_options(s, &id, |v| {
                                        if i < v.len() {
                                            v.remove(i);
                                        }
                                    })
                                })
                            }))
                            .test_support(),
                    )
                }),
        );
    }
    if admin {
        let (id1, id2) = (a.id.clone(), a.id.clone());
        d = d.child(
            div()
                .flex()
                .gap(px(4.))
                .child(
                    button("cat-opt-plus", t, BtnKind::Ghost, true)
                        .child(icon("plus", 14., t.text_muted))
                        .child("Option")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let id = id1.clone();
                            this.billing_do(cx, |s| {
                                k::changer_options(s, &id, |v| {
                                    let nom = k::nom_option(v);
                                    v.push(k::OptionPrix {
                                        nom,
                                        ..Default::default()
                                    })
                                })
                            })
                        }))
                        .test_support(),
                )
                .when(f.options.is_empty(), |d| {
                    d.child(
                        button("cat-opt-km", t, BtnKind::Ghost, true)
                            .child(icon("car", 14., t.text_muted))
                            .child("Barème kilométrique")
                            .tooltip(tip(
                                "Une option par puissance fiscale, au barème 2026 (voiture, jusqu'à 5 000 km par an)",
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let id = id2.clone();
                                this.billing_do(cx, |s| {
                                    k::changer_options(s, &id, |v| *v = k::bareme_kilometrique())
                                })
                            }))
                            .test_support(),
                    )
                }),
        );
    }
    Some(d)
}

/// Les accords-cadres (D-69) : le prix convenu avec un client, entre deux dates.
fn accords(
    s: &Session,
    a: &Activity,
    f: &crate::catalogue::Fiche,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Option<Div> {
    let cur = b::settings(s).currency;
    let admin = b::peut(s, Droit::Catalogue);
    // Une activité à options n'a pas un prix, mais un par option.
    if !f.options.is_empty() || (!admin && f.accords.is_empty()) {
        return None;
    }
    let jour = super::commun::today();
    let mut d = bloc_fiche(
        t,
        "cat-accords",
        "Accords-cadres",
        "Le devis d'un de ces clients prend ce prix de lui-même, entre ces dates",
    );
    for (i, x) in f.accords.iter().enumerate() {
        let etat = x.etat(jour);
        let nom = if x.client.is_none() {
            "Choisir un client".to_owned()
        } else {
            x.nom.clone()
        };
        let cle = |c: &str| format!("cata.{}.{i}.{c}", a.id);
        let marge = f.cout.and_then(|c| k::marge(Some(x.prix), Some(c)));
        let bas = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(TEXT_XS)
            .child(
                div()
                    .text_color(if etat == "En cours" {
                        t.success_text
                    } else {
                        t.text_faint
                    })
                    .child(etat),
            )
            .children(marge.map(|m| {
                div()
                    .text_color(if m < 0 { t.danger_text } else { t.text_muted })
                    .child(format!("marge {m} %"))
            }));
        if !admin {
            d = d.child(
                div()
                    .flex()
                    .justify_between()
                    .child(nom)
                    .child(b::exact(x.prix, &cur)),
            );
            d = d.child(bas);
            continue;
        }
        let id = a.id.clone();
        d = d.child(
            div()
                .p(px(8.))
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(t.line)
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(div().flex_1().min_w_0().child(select(
                            format!("cat-acc-client-{i}"),
                            s,
                            t,
                            nom,
                            Field::AccordClient(i),
                            cx,
                        )))
                        .child(div().w(px(90.)).flex_none().child(a_valider_case(
                            s,
                            cle("prix"),
                            field_box(s, cle("prix"), &b::exact(x.prix, &cur), "Prix", t, true),
                            t,
                            cx,
                        )))
                        .child(
                            icon_button(SharedString::from(format!("cat-acc-x-{i}")), t, "x", true)
                                .tooltip(tip("Retirer cet accord ; les devis gardent leur prix"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let id = id.clone();
                                    this.billing_do(cx, |s| {
                                        k::changer_accords(s, &id, |v| {
                                            if i < v.len() {
                                                v.remove(i);
                                            }
                                        })
                                    })
                                }))
                                .test_support(),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(div().flex_1().min_w_0().child(date_ou_vide(
                            s,
                            cle("du"),
                            x.du,
                            t,
                            cx,
                        )))
                        .child(div().text_color(t.text_faint).child("→"))
                        .child(div().flex_1().min_w_0().child(date_ou_vide(
                            s,
                            cle("au"),
                            x.au,
                            t,
                            cx,
                        ))),
                )
                .child(bas),
        );
    }
    if admin {
        let (id, prix) = (a.id.clone(), a.price());
        d = d.child(
            div().flex().child(
                button("cat-acc-plus", t, BtnKind::Ghost, true)
                    .child(icon("plus", 14., t.text_muted))
                    .child("Accord-cadre")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let id = id.clone();
                        this.billing_do(cx, |s| {
                            k::changer_accords(s, &id, |v| {
                                v.push(k::PrixAccord {
                                    prix,
                                    du: Some(jour),
                                    ..Default::default()
                                })
                            })
                        })
                    }))
                    .test_support(),
            ),
        );
    }
    Some(d)
}

/// Le descriptif de l'activité ouverte.
pub fn descriptif(s: &Session, en: bool) -> Option<String> {
    let id = s.billing.ui.cat_fiche.as_ref()?;
    let c = k::catalogue(s);
    let f = c.fiche(id);
    Some(
        f.map(|f| if en { &f.texte_en } else { &f.texte })
            .cloned()
            .unwrap_or_default(),
    )
}

pub fn corps_descriptif(s: &Session, t: &Tokens) -> Option<Div> {
    let id = s.billing.ui.cat_fiche.as_ref()?;
    let nom = b::rates(s).activity(id)?.name.clone();
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().text_color(t.text_muted).child(nom))
            .children(s.billing.ui.zone.as_ref().map(Textarea::new)),
    )
}

impl SocleApp {
    pub fn cat_descriptif_ok(&mut self, en: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let (Some(id), Some(z)) = (s.billing.ui.cat_fiche.clone(), s.billing.ui.zone.take()) else {
            return;
        };
        let v = z.read(cx).value().to_string();
        self.bill_dialog(None, cx);
        let champ = if en { "texte_en" } else { "texte" };
        self.billing_do(cx, move |s| k::commit(s, &id, champ, &v));
    }
}

/// La fiche de l'activité ouverte.
fn panneau(
    s: &Session,
    a: &Activity,
    c: &Catalogue,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Stateful<Div> {
    let cur = b::settings(s).currency;
    let admin = b::peut(s, Droit::Catalogue);
    let f = c.fiche(&a.id).cloned().unwrap_or_default();
    let id = a.id.clone();
    let label = |l: &'static str| {
        div()
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_faint)
            .child(l)
    };
    let champ = |l: &'static str,
                 cle: &str,
                 v: String,
                 ph: &'static str,
                 droite: bool,
                 cx: &mut Context<SocleApp>| {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(label(l))
            .child(if admin {
                let key = format!("catf.{}.{cle}", a.id);
                a_valider_case(s, key.clone(), field_box(s, key, &v, ph, t, droite), t, cx)
                    .into_any_element()
            } else {
                div()
                    .h(CONTROL_SM)
                    .flex()
                    .items_center()
                    .child(if v.is_empty() { "—".to_owned() } else { v })
                    .into_any_element()
            })
    };
    let money = |v: Option<i64>| v.map(|x| b::exact(x, &cur)).unwrap_or_default();
    // Vendue au jour, à l'heure, au forfait.
    // FR ou EN : le nom et le texte du devis ; le reste ne dépend pas de la langue.
    let en = s.billing.ui.cat_en;
    let ch_nom = if en {
        champ(
            "Nom (anglais)",
            "nom_en",
            f.nom_en.clone(),
            "Vide : le nom français est repris",
            false,
            cx,
        )
    } else {
        champ("Nom", "nom", a.name.clone(), "Activité", false, cx)
    };
    // D-74 : en lecture seule, donné par Reelin.
    let ch_code = div()
        .id("cat-fiche-code")
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(label("Code"))
        .child(
            div()
                .h(CONTROL_SM)
                .flex()
                .items_center()
                .text_color(t.text_muted)
                .child(if f.code.is_empty() {
                    "—".to_owned()
                } else {
                    f.code.clone()
                }),
        )
        .tooltip(tip("Donné par Reelin, ne se modifie pas"));
    let ch_day = champ("Prix jour HT", "day", money(a.day), "—", true, cx);
    let ch_hour = champ("Prix heure HT", "hour", money(a.hour), "—", true, cx);
    let ch_flat = champ("Forfait HT", "flat", money(a.flat), "—", true, cx);
    let ch_cout = champ("Coût par unité", "cout", money(f.cout), "—", true, cx);
    // D-65 (19/12/2026) : plus de champ « Section du devis » ; la section est le dossier.
    let texte = if en { &f.texte_en } else { &f.texte };
    let ch_texte = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(label(if en {
            "Descriptif (anglais)"
        } else {
            "Descriptif"
        }))
        .child(
            div()
                .id("cat-descriptif")
                .w_full()
                .min_h(CONTROL_SM)
                .px(px(8.))
                .py(px(5.))
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(t.line_strong)
                .whitespace_normal()
                .when(texte.is_empty(), |d| d.text_color(t.text_faint))
                .child(match (texte.is_empty(), en) {
                    (false, _) => texte.clone(),
                    (true, true) => "Vide : le descriptif français est repris".to_owned(),
                    (true, false) => "Imprimé sous la ligne du devis".to_owned(),
                })
                .when(admin, |d| {
                    d.cursor_pointer()
                        .hover(|e| e.border_color(t.focus))
                        .tooltip(tip("Écrire le descriptif, repris sous la ligne du devis"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.bill_dialog(Some(Dialog::DescriptifActivite(en)), cx)
                        }))
                })
                .test_support(),
        );
    let langue = crate::ui::slide_seg(
        "cat-langue",
        t,
        usize::from(en),
        ["FR", "EN"]
            .iter()
            .enumerate()
            .map(|(n, l)| {
                crate::ui::seg_option(
                    SharedString::from(format!("cat-lg-{n}")),
                    t,
                    usize::from(en) == n,
                )
                .px(px(8.))
                .child(*l)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.cat_en = n == 1;
                    }
                    cx.notify();
                }))
                .test_support()
                .into_any_element()
            })
            .collect(),
    );
    let encadre = prix_encadre(s, a, &f, t, cx);
    let options = options_prix(s, a, &f, t, cx);
    let accords = accords(s, a, &f, t, cx);
    let provision = {
        let id = a.id.clone();
        div()
            .id("cat-provision")
            .flex()
            .items_center()
            .gap(px(6.))
            .child(tick_box(t, f.provision))
            .child("Provision, ajustée sur justificatifs")
            .when(admin, |d| {
                d.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let id = id.clone();
                        this.billing_do(cx, |s| {
                            let mut c = k::catalogue(s);
                            let f = c.fiche_mut(&id);
                            f.provision = !f.provision;
                            k::enregistrer(s, c, "Activité")
                        })
                    }))
            })
            .test_support()
    };
    let unites = [
        (Unit::Day, "Au jour"),
        (Unit::Hour, "À l'heure"),
        (Unit::Flat, "Au forfait"),
    ];
    let sel_u = unites.iter().position(|(u, _)| *u == a.unit).unwrap_or(0);
    let seg = crate::ui::slide_seg(
        "cat-unite",
        t,
        sel_u,
        unites
            .iter()
            .enumerate()
            .map(|(n, (u, l))| {
                let u = *u;
                let id = id.clone();
                crate::ui::seg_option(SharedString::from(format!("cat-u-{n}")), t, n == sel_u)
                    .px(px(10.))
                    .child(*l)
                    .when(admin, |d| {
                        d.on_click(
                            cx.listener(move |this, _, _, cx| this.cat_unite(id.clone(), u, cx)),
                        )
                    })
                    .test_support()
                    .into_any_element()
            })
            .collect(),
    );
    let prix = k::prix(a);
    let mg = k::marge(prix, f.cout);
    // Maquette « CatalogueGardeFous » : une activité jamais employée dont le nom ressemble à
    // une autre ; ouvrir l'autre plutôt que créer un doublon.
    let r = b::rates(s);
    let deja_la = (admin && !crate::catalogue::utilisee(s, &a.id))
        .then(|| k::ressemblantes(&r, c, &a.id, &a.name))
        .filter(|v| !v.is_empty())
        .map(|v| {
            let mut bloc = div()
                .p(px(10.))
                .rounded(RADIUS_MD)
                .bg(t.warning_bg)
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .font_weight(W_MEDIUM)
                        .text_color(t.warning_text)
                        .child("Elle existe peut-être déjà"),
                );
            for x in v {
                let code = c.fiche(&x.id).map(|f| f.code.clone()).unwrap_or_default();
                let autre = x.id.clone();
                bloc = bloc.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(TEXT_SM)
                        .child(
                            div()
                                .w(px(64.))
                                .flex_none()
                                .text_color(t.text_faint)
                                .child(code),
                        )
                        .child(div().flex_1().min_w_0().truncate().child(format!(
                            "{} · {}",
                            x.name,
                            money(k::prix(x))
                        )))
                        .child(
                            button(
                                SharedString::from(format!("cat-deja-{}", x.id)),
                                t,
                                BtnKind::Ghost,
                                true,
                            )
                            .child("Ouvrir")
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if let Some(s) = this.session() {
                                        s.billing.ui.cat_fiche = Some(autre.clone());
                                    }
                                    cx.notify();
                                },
                            )),
                        ),
                );
            }
            bloc
        });
    let sous_le_cout = mg.filter(|m| *m < 0 && admin).map(|m| {
        div()
            .px(px(10.))
            .py(px(6.))
            .rounded(RADIUS_MD)
            .bg(t.danger_bg)
            .text_size(TEXT_SM)
            .text_color(t.danger_text)
            .child(format!("Sous le coût : marge − {} %", -m))
    });
    let mut marques = div().flex().flex_wrap().gap(px(6.));
    for (n, coul) in &s.billing.ui.marques {
        let on = f.marques.contains(n);
        let nom = n.clone();
        let id = id.clone();
        marques = marques.child(
            div()
                .id(SharedString::from(format!("cat-m-{n}")))
                .h(px(24.))
                .px(px(8.))
                .rounded(RADIUS_SM)
                .border_1()
                .border_color(if on { t.accent_text } else { t.line })
                .when(on, |d| d.bg(t.accent_soft))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .text_color(if on { t.text } else { t.text_muted })
                .child(div().size(px(6.)).rounded(px(3.)).bg(*coul))
                .child(n.clone())
                .when(admin, |d| {
                    d.cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cat_marque(id.clone(), nom.clone(), cx)
                        }))
                })
                .test_support(),
        );
    }
    let mut hist = div().flex().flex_col();
    for h in f.historique.iter().take(6) {
        hist = hist.child(
            div()
                .h(px(26.))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .child(
                    div()
                        .w(px(70.))
                        .text_color(t.text_faint)
                        .child(b::short_day(h.quand.div_euclid(86_400))),
                )
                .child(div().flex_1().child(match h.avant {
                    Some(v) => format!("{} → {}", b::exact(v, &cur), money(h.apres)),
                    None => format!("Prix fixé à {}", money(h.apres)),
                }))
                .child(div().text_color(t.text_faint).child(h.qui.clone())),
        );
    }
    if f.historique.is_empty() {
        hist = hist.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child("Aucun changement noté"),
        );
    }
    let archivee = f.archivee;
    let dossier = c.chemin(f.dossier.as_deref());
    let menu_ouvert = s.billing.ui.menu == Some(Menu::CatMove(true));
    div()
        .id("cat-fiche")
        .w(px(340.))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(t.line)
        .bg(t.surface)
        .overflow_y_scroll()
        .p(px(16.))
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
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(TEXT_LG)
                                .font_weight(W_STRONG)
                                .child(a.name.clone()),
                        )
                        .child(div().text_size(TEXT_XS).text_color(t.text_faint).child(
                            match (f.code.is_empty(), dossier.is_empty()) {
                                (false, false) => format!("{} · {}", f.code, dossier),
                                (false, true) => f.code.clone(),
                                (true, false) => dossier.clone(),
                                _ => String::new(),
                            },
                        )),
                )
                .child(
                    div()
                        .id("cat-langue-tip")
                        .child(langue)
                        .tooltip(tip("Langue du nom et du texte ; un devis en anglais prend l'anglais, sinon le français")),
                )
                .child(
                    icon_button("cat-fermer", t, "x", true)
                        .tooltip(tip("Fermer"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.billing.ui.cat_fiche = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(ch_nom))
                .child(div().w(px(110.)).flex_none().child(ch_code)),
        )
        .child(ch_texte)
        .children(deja_la)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(label("Dossier"))
                .child(
                    div()
                        .relative()
                        .child(
                            button("cat-fiche-dossier", t, BtnKind::Default, true)
                                .child(icon("folder", 14., t.text_muted))
                                .child(if dossier.is_empty() {
                                    "Sans dossier".to_owned()
                                } else {
                                    dossier.clone()
                                })
                                .when(admin, |d| {
                                    d.on_click(cx.listener(|this, _, _, cx| {
                                        this.bill_menu(Menu::CatMove(true), cx)
                                    }))
                                })
                                .test_support(),
                        )
                        .when(menu_ouvert, |d| d.child(menu_dossiers(c, true, t, cx))),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(label("Vendue"))
                .child(div().flex().child(seg)),
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(ch_day))
                .child(div().flex_1().min_w_0().child(ch_hour))
                .when(a.unit == Unit::Flat, |d| {
                    d.child(div().flex_1().min_w_0().child(ch_flat))
                }),
        )
        .when(admin, |d| {
            d.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .items_end()
                    .child(div().flex_1().min_w_0().child(ch_cout))
                    .child(
                        div()
                            .id("cat-marge")
                            .flex_1()
                            .h(CONTROL_SM)
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(6.))
                            .text_color(match mg {
                                Some(m) if m < 0 => t.danger_text,
                                Some(_) => t.success_text,
                                None => t.text_faint,
                            })
                            .tooltip(tip("Prix moins coût, sur le prix"))
                            .child(
                                div()
                                    .text_size(TEXT_XS)
                                    .text_color(t.text_faint)
                                    .child("Marge"),
                            )
                            .child(match (prix, f.cout, mg) {
                                (Some(p), Some(cc), Some(m)) => {
                                    format!("{} · {m} %", b::exact(p - cc, &cur))
                                }
                                _ => "—".into(),
                            }),
                    ),
            )
        })
        .children(sous_le_cout)
        .children(encadre)
        .children(options)
        .children(accords)
        .child(provision)
        .child(
            div()
                .id("cat-marques")
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(label("Marques"))
                .tooltip(tip("Aucune cochée : proposée pour toutes les marques"))
                .child(marques),
        )
        .child(
            div()
                .pt(px(8.))
                .border_t_1()
                .border_color(t.line)
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .id("cat-hist-titre")
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon("clock", 12., t.text_faint))
                        .child(label("Historique des prix"))
                        .tooltip(tip(
                            "Un devis garde le prix du jour où la ligne a été ajoutée",
                        )),
                )
                .child(hist),
        )
        .when(admin, |d| {
            let id1 = id.clone();
            let id2 = id.clone();
            let id3 = id.clone();
            let utilisee = k::utilisee(s, &id);
            d.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        button("cat-dupliquer", t, BtnKind::Default, true)
                            .child(icon("copy", 14., t.text_muted))
                            .child("Dupliquer")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.cat_dupliquer(id1.clone(), cx)
                            }))
                            .test_support(),
                    )
                    .child(
                        button("cat-archiver-une", t, BtnKind::Default, true)
                            .child(icon("archive", 14., t.text_muted))
                            .child(if archivee { "Restaurer" } else { "Archiver" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.cat_archiver(vec![id2.clone()], !archivee, cx)
                            }))
                            .test_support(),
                    )
                    // Supprimer : seulement une activité qu'aucun devis, facture ni achat n'emploie ;
                    // sinon on l'archive, pour que les pièces gardent leur lien (14/12/2026).
                    .child(div().flex_1())
                    .child(if utilisee {
                        div()
                            .id("cat-supprimer-non")
                            .child(
                                button("cat-supprimer-off", t, BtnKind::Ghost, true)
                                    .opacity(0.45)
                                    .child(icon("trash", 14., t.text_faint))
                                    .child("Supprimer"),
                            )
                            .tooltip(tip("Employée dans un devis, une facture ou un achat : archivez-la"))
                            .into_any_element()
                    } else {
                        button("cat-supprimer", t, BtnKind::DangerGhost, true)
                            .child(icon("trash", 14., t.danger_text))
                            .child("Supprimer")
                            .tooltip(tip("Jamais employée : retirée du catalogue (Ctrl+Z pour revenir)"))
                            .on_click(cx.listener(move |this, _, _, cx| this.cat_supprimer(id3.clone(), cx)))
                            .test_support()
                            .into_any_element()
                    }),
            )
        })
}

impl SocleApp {
    pub fn cat_nouvelle_activite(&mut self, cx: &mut Context<Self>) {
        let id = uid();
        let id2 = id.clone();
        let ici = self
            .session()
            .and_then(|s| s.billing.ui.cat_choix.clone())
            .filter(|d| d != ARCHIVES);
        self.cat_deplier(ici, cx);
        self.billing_do(cx, move |s| {
            let dossier = s.billing.ui.cat_choix.clone().filter(|d| d != ARCHIVES);
            let mut r = b::rates(s);
            r.activities.push(Activity {
                id: id.clone(),
                name: "Nouvelle activité".into(),
                unit: Unit::Day,
                ..Default::default()
            });
            let mut c = k::catalogue(s);
            // D-66 : le code est donné à la création, et ne change plus.
            let code = c.code_suivant(dossier.as_deref());
            let f = c.fiche_mut(&id);
            f.dossier = dossier;
            f.code = code;
            b::save_all(
                s,
                |s, ws| {
                    ws.push(b::was::<reelin_core::facturation::Rates>(
                        s,
                        "main",
                        r.space.c(),
                    ));
                    b::write(s, r)?;
                    ws.push(b::was::<Catalogue>(s, "main", c.space.c()));
                    b::write(s, c)
                },
                "Nouvelle activité",
            )
        });
        if let Some(s) = self.session() {
            s.billing.ui.cat_fiche = Some(id2);
        }
        cx.notify();
    }

    /// Déplie un dossier et celui qui le contient, pour que l'activité ajoutée se voie.
    fn cat_deplier(&mut self, dossier: Option<String>, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let parent = dossier
            .as_deref()
            .and_then(|d| k::catalogue(s).dossier(d)?.parent.clone());
        let cles = [cle_repli(dossier.as_deref().unwrap_or(""))]
            .into_iter()
            .chain(parent.map(|p| cle_repli(&p)))
            .collect::<Vec<_>>();
        if cles.iter().any(|k| s.prefs.folded_sections.contains(k)) {
            self.update_prefs(|p| p.folded_sections.retain(|k| !cles.contains(k)), cx);
        }
    }

    pub fn cat_nouveau_dossier(&mut self, parent: Option<String>, cx: &mut Context<Self>) {
        let id = uid();
        let id2 = id.clone();
        self.billing_do(cx, move |s| {
            let mut c = k::catalogue(s);
            c.dossiers.push(DossierCat {
                id,
                nom: if parent.is_some() {
                    "Nouveau sous-dossier"
                } else {
                    "Nouveau dossier"
                }
                .into(),
                parent,
                part: None,
            });
            k::enregistrer(s, c, "Nouveau dossier")
        });
        if let Some(s) = self.session() {
            s.billing.ui.cat_choix = Some(id2);
            s.billing.ui.cat_sel.clear();
        }
        self.bill_go(View::Rates, cx);
    }

    /// Supprime un dossier : ses activités et sous-dossiers remontent d'un niveau.
    pub fn cat_supprimer_dossier(&mut self, id: String, cx: &mut Context<Self>) {
        let mut parent = None;
        self.billing_do(cx, |s| {
            let mut c = k::catalogue(s);
            let Some(d) = c.dossier(&id).cloned() else {
                return Ok(());
            };
            parent = d.parent.clone();
            for x in c
                .dossiers
                .iter_mut()
                .filter(|x| x.parent.as_deref() == Some(id.as_str()))
            {
                x.parent = d.parent.clone();
            }
            for f in c
                .fiches
                .iter_mut()
                .filter(|f| f.dossier.as_deref() == Some(id.as_str()))
            {
                f.dossier = d.parent.clone();
            }
            c.dossiers.retain(|x| x.id != id);
            k::enregistrer(s, c, &d.nom)
        });
        if let Some(s) = self.session() {
            s.billing.ui.cat_choix = parent;
        }
        cx.notify();
    }

    /// Pose des activités avant ou après une autre, dans son dossier : l'ordre de tous.
    pub fn cat_ranger(
        &mut self,
        ids: Vec<String>,
        pres_de: String,
        apres: bool,
        cx: &mut Context<Self>,
    ) {
        self.billing_do(cx, |s| {
            let avant = k::catalogue(s);
            let mut c = avant.clone();
            c.ranger(&b::rates(s), &ids, &pres_de, apres);
            if c == avant {
                return Ok(());
            }
            k::enregistrer(s, c, "Ordre des activités")
        });
    }

    pub fn cat_deplacer(
        &mut self,
        ids: Vec<String>,
        dossier: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.billing_do(cx, |s| {
            let mut c = k::catalogue(s);
            for i in &ids {
                let f = c.fiche_mut(i);
                // Dans un autre dossier, elle arrive à la fin.
                if f.dossier != dossier {
                    (f.dossier, f.rang) = (dossier.clone(), None);
                }
            }
            s.billing.ui.menu = None;
            s.billing.ui.cat_sel.clear();
            k::enregistrer(s, c, "Déplacement")
        });
    }

    pub fn cat_archiver(&mut self, ids: Vec<String>, archiver: bool, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let mut c = k::catalogue(s);
            for i in &ids {
                c.fiche_mut(i).archivee = archiver;
            }
            s.billing.ui.cat_sel.clear();
            if s.billing
                .ui
                .cat_fiche
                .as_ref()
                .is_some_and(|f| ids.contains(f))
            {
                s.billing.ui.cat_fiche = None;
            }
            k::enregistrer(
                s,
                c,
                if archiver {
                    "Archivage"
                } else {
                    "Restauration"
                },
            )
        });
    }

    pub fn cat_ajuster(&mut self, pct: i64, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let ids = s.billing.ui.cat_sel.clone();
            s.billing.ui.menu = None;
            if ids.is_empty() || pct == 0 {
                return Ok(());
            }
            k::ajuster(s, &ids, pct)
        });
        if let Some(s) = self.session() {
            s.billing.ui.refresh_boxes();
        }
    }

    pub fn cat_unite(&mut self, id: String, u: Unit, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let mut r = b::rates(s);
            let Some(a) = r.activities.iter_mut().find(|a| a.id == id) else {
                return Ok(());
            };
            if a.unit == u {
                return Ok(());
            }
            a.unit = u;
            if u == Unit::Flat && a.flat.is_none() {
                a.flat = a.day;
            }
            let n = a.name.clone();
            b::save(s, r, &n)
        });
    }

    pub fn cat_marque(&mut self, id: String, nom: String, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let mut c = k::catalogue(s);
            let f = c.fiche_mut(&id);
            match f.marques.iter().position(|m| *m == nom) {
                Some(i) => {
                    f.marques.remove(i);
                }
                None => f.marques.push(nom.clone()),
            }
            k::enregistrer(s, c, &nom)
        });
    }

    /// D-74 : codes donnés aux activités qui n'en ont pas.
    pub fn cat_donner_codes(&mut self, cx: &mut Context<Self>) {
        let mut n = 0;
        self.billing_do(cx, |s| {
            n = k::donner_codes(s)?;
            Ok(())
        });
        if n > 0 {
            self.toast(
                format!(
                    "{n} code{} donné{}",
                    if n > 1 { "s" } else { "" },
                    if n > 1 { "s" } else { "" }
                ),
                cx,
            );
        }
        cx.notify();
    }

    pub fn cat_dupliquer(&mut self, id: String, cx: &mut Context<Self>) {
        let neuf = uid();
        let neuf2 = neuf.clone();
        let ici = self
            .session()
            .and_then(|s| k::catalogue(s).fiche(&id)?.dossier.clone());
        self.cat_deplier(ici, cx);
        self.billing_do(cx, |s| {
            let mut r = b::rates(s);
            let Some(a) = r.activities.iter().find(|a| a.id == id).cloned() else {
                return Ok(());
            };
            r.activities.push(Activity {
                id: neuf.clone(),
                name: format!("{} (copie)", a.name),
                ..a
            });
            let mut c = k::catalogue(s);
            let mut f = c.fiche(&id).cloned().unwrap_or_default();
            f.id = neuf.clone();
            f.historique.clear();
            f.archivee = false;
            // D-74 : une copie reçoit un nouveau code.
            f.code = c.code_suivant(f.dossier.as_deref());
            c.fiches.push(f);
            b::save_all(
                s,
                |s, ws| {
                    ws.push(b::was::<reelin_core::facturation::Rates>(
                        s,
                        "main",
                        r.space.c(),
                    ));
                    b::write(s, r)?;
                    ws.push(b::was::<Catalogue>(s, "main", c.space.c()));
                    b::write(s, c)
                },
                "Copie d'une activité",
            )
        });
        if let Some(s) = self.session() {
            s.billing.ui.cat_fiche = Some(neuf2);
        }
        cx.notify();
    }
}

impl SocleApp {
    /// Renommer un dossier dans la colonne de gauche (clic droit).
    pub fn cat_renommer(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.billing.ui.focus_box = Some(format!("catd.{id}.side.nom"));
            s.billing.ui.cat_renomme = Some(id);
        }
        cx.notify();
    }

    /// Range un dossier dans un autre, ou au premier niveau.
    pub fn cat_deplacer_dossier(
        &mut self,
        id: String,
        vers: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.billing_do(cx, |s| {
            let mut c = k::catalogue(s);
            let sous = c.dossiers.iter().any(|d| d.parent.as_ref() == Some(&id));
            if vers.is_some() && sous {
                return Err("Ce dossier a des sous-dossiers : il reste au premier niveau".into());
            }
            let Some(d) = c.dossiers.iter_mut().find(|d| d.id == id) else {
                return Ok(());
            };
            d.parent = vers;
            let nom = d.nom.clone();
            k::enregistrer(s, c, &nom)
        });
    }

    /// Monter ou descendre un dossier parmi ceux du même niveau.
    pub fn cat_ranger_dossier(&mut self, id: String, sens: isize, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let mut c = k::catalogue(s);
            let Some(i) = c.dossiers.iter().position(|d| d.id == id) else {
                return Ok(());
            };
            let parent = c.dossiers[i].parent.clone();
            let freres: Vec<usize> = (0..c.dossiers.len())
                .filter(|&j| c.dossiers[j].parent == parent)
                .collect();
            let Some(r) = freres.iter().position(|&j| j == i) else {
                return Ok(());
            };
            let cible = r as isize + sens;
            if cible < 0 || cible as usize >= freres.len() {
                return Ok(());
            }
            c.dossiers.swap(i, freres[cible as usize]);
            let nom = c
                .dossiers
                .iter()
                .find(|d| d.id == id)
                .map(|d| d.nom.clone())
                .unwrap_or_default();
            k::enregistrer(s, c, &nom)
        });
    }
}

impl SocleApp {
    /// Retire une activité jamais employée (et sa fiche), en une seule action annulable.
    pub fn cat_supprimer(&mut self, id: String, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            if k::utilisee(s, &id) {
                return Err("Employée dans une pièce : archivez-la plutôt".into());
            }
            let mut r = b::rates(s);
            let Some(a) = r.activities.iter().position(|a| a.id == id) else {
                return Ok(());
            };
            let nom = r.activities.remove(a).name;
            let mut c = k::catalogue(s);
            c.fiches.retain(|f| f.id != id);
            if s.billing.ui.cat_fiche.as_deref() == Some(id.as_str()) {
                s.billing.ui.cat_fiche = None;
            }
            s.billing.ui.cat_sel.retain(|x| *x != id);
            b::save_all(
                s,
                |s, ws| {
                    ws.push(b::was::<reelin_core::facturation::Rates>(
                        s,
                        "main",
                        r.space.c(),
                    ));
                    b::write(s, r)?;
                    ws.push(b::was::<Catalogue>(s, "main", c.space.c()));
                    b::write(s, c)
                },
                &nom,
            )
        });
    }
}
