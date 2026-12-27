//! Reelin : la facture électronique à l'écran. La carte d'une facture émise (contrôle, envoi,
//! statuts) et les « Factures reçues », vérifiées une à une avant de devenir des achats. Les
//! règles sont dans `reelin_core::electronique`, les échanges dans `plateforme.rs`.

use super::billing::*;
use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::{VersCleis, VersReelin};
use crate::plateforme as pf;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, ExternalPaths, SharedString, div, px};
use reelin_core::electronique::{self as el, Circuit, Envoi, Etape, Evenement, Recue, Statut, Tri};
use reelin_core::facturation::{DocId, Invoice};
use reelin_core::plateformes::{self, CATALOGUE};

/// Les statuts qu'on peut lire sur la plateforme et noter ici.
const A_NOTER: [Statut; 7] = [
    Statut::DEPOSEE,
    Statut::RECUE,
    Statut::APPROUVEE,
    Statut::EN_LITIGE,
    Statut::REFUSEE,
    Statut::REJETEE,
    Statut::ENCAISSEE,
];

const REFUS: [&str; 4] = [
    "TVA erronée",
    "Facture mal adressée",
    "Conditions du contrat non respectées",
    "Facture en double",
];

type Options = Vec<(String, String, Option<&'static str>, bool)>;

/// Ce que proposent les listes de cet écran.
pub fn options(s: &Session, f: Field) -> Options {
    match f {
        Field::StatutElectronique(id) => {
            let actuel = b::envoi(s, id).and_then(Envoi::statut);
            A_NOTER
                .iter()
                .map(|x| (x.0.to_string(), x.libelle(), None, Some(*x) == actuel))
                .collect()
        }
        Field::Plateforme => {
            let choix = b::settings(s).plateforme;
            [("", "Aucune")]
                .into_iter()
                .chain(CATALOGUE.iter().map(|p| (p.id, p.nom)))
                .chain([(plateformes::AUTRE, "Autre plateforme…")])
                .map(|(k, n)| (k.to_owned(), n.to_owned(), None, k == choix))
                .collect()
        }
        Field::RefusRecue(_) => REFUS
            .iter()
            .map(|m| ((*m).to_owned(), (*m).to_owned(), None, false))
            .chain([(String::new(), "Autre motif…".to_owned(), None, false)])
            .collect(),
        Field::RecueCommande(id) => {
            let Some(r) = b::recue(s, id) else {
                return vec![];
            };
            let choisie = pf::commande_choisie(s, r).map(|c| c.id.clone());
            let mut v: Vec<_> = b::commandes(s)
                .into_iter()
                .filter(|c| c.statut.engagee())
                .collect();
            v.sort_by(|a, b| b.numero.cmp(&a.numero));
            let mut o: Options = vec![(
                String::new(),
                "Aucune commande".into(),
                None,
                choisie.is_none(),
            )];
            o.extend(v.into_iter().map(|c| {
                (
                    c.id.clone(),
                    format!("{} · {} · {}", c.numero, c.fournisseur_nom, c.objet),
                    Some("cart"),
                    choisie.as_deref() == Some(c.id.as_str()),
                )
            }));
            o
        }
        Field::RecueDossier(id) => {
            let choisi = s.billing.ui.recue_dossier.get(&id).copied().flatten();
            let mut o: Options = vec![(
                String::new(),
                "Frais généraux".into(),
                None,
                choisi.is_none(),
            )];
            o.extend(b::projects(s).into_iter().map(|p| {
                (
                    p.page.to_string(),
                    p.name,
                    Some("briefcase"),
                    choisi == Some(p.page),
                )
            }));
            o
        }
        Field::ModeleDevis(_) => b::modeles(s)
            .into_iter()
            .map(|m| (m.id.clone(), m.nom.clone(), Some("file"), false))
            .collect(),
        _ => vec![],
    }
}

impl SocleApp {
    /// Un choix fait dans une des listes ci-dessus.
    pub fn bill_choisir_electronique(&mut self, f: Field, k: &str, cx: &mut Context<Self>) {
        match f {
            Field::StatutElectronique(id) => {
                let statut = Statut(k.parse().unwrap_or(0));
                if statut.attend_motif() {
                    self.bill_dialog(Some(Dialog::StatutElectronique(id, statut)), cx);
                } else {
                    self.bill_noter_statut(id, statut, String::new(), cx);
                }
            }
            Field::Plateforme => {
                let k = k.to_owned();
                self.billing_do(cx, |s| {
                    seul_un_administrateur(s)?;
                    let Some(sp) = b::space(s) else { return Ok(()) };
                    let mut st = b::settings(s);
                    st.space = sp.r();
                    st.plateforme = k;
                    b::save(s, st, "Plateforme de facturation électronique")
                });
            }
            Field::RefusRecue(id) if k.is_empty() => {
                self.bill_dialog(Some(Dialog::RefusRecue(id)), cx)
            }
            Field::RefusRecue(id) => self.bill_refuser_recue(id, k.to_owned(), cx),
            Field::RecueCommande(id) => {
                if let Some(s) = self.session() {
                    let c = (!k.is_empty()).then(|| k.to_owned());
                    s.billing.ui.recue_commande.insert(id, c);
                }
            }
            Field::RecueDossier(id) => {
                if let Some(s) = self.session() {
                    let p = serde_json::from_str(&format!("\"{k}\"")).ok();
                    s.billing.ui.recue_dossier.insert(id, p);
                }
            }
            Field::ModeleDevis(id) => self.bill_partir_du_modele(id, k, cx),
            _ => {}
        }
        cx.notify();
    }
}

fn petit(t: &Tokens, texte: impl Into<SharedString>) -> Div {
    div()
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .whitespace_normal()
        .child(texte.into())
}

/// Un point à corriger ou à regarder.
fn point(t: &Tokens, bloquant: bool, texte: &str) -> Div {
    div()
        .flex()
        .gap(px(8.))
        .py(px(3.))
        .child(div().pt(px(2.)).child(icon(
            "warn",
            13.,
            if bloquant {
                t.danger_text
            } else {
                t.warning_text
            },
        )))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .child(texte.to_owned()),
        )
}

/// L'historique des statuts, du plus ancien au plus récent.
fn historique(t: &Tokens, h: &[Evenement], cur: &str) -> Div {
    let mut d = div().flex().flex_col().gap(px(6.));
    for (n, e) in h.iter().enumerate() {
        let mut detail = vec![crate::format::date_time(e.quand)];
        detail.extend(e.montant.map(|m| crate::format::money_cents(m, cur)));
        detail.extend((!e.motif.is_empty()).then(|| e.motif.clone()));
        detail.extend(e.a_transmettre.then(|| "à transmettre".to_owned()));
        if e.origine == el::Origine::Main {
            detail.push(match e.lu_sur.as_str() {
                "" => "noté à la main".into(),
                n => format!("noté à la main, d'après {n}"),
            });
        }
        d = d.child(
            div()
                .id(SharedString::from(format!("el-statut-{n}")))
                .flex()
                .gap(px(10.))
                .child(div().size(px(8.)).mt(px(5.)).flex_none().rounded_full().bg(
                    if e.statut.echec() {
                        t.danger_text
                    } else {
                        t.success_text
                    },
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(W_MEDIUM).child(e.statut.libelle()))
                        .child(petit(t, detail.join(" · "))),
                )
                .test_support(),
        );
    }
    d
}

/// La marche à suivre, numérotée.
fn etapes(t: &Tokens, v: &[String]) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .children(v.iter().enumerate().map(|(n, x)| {
            div()
                .flex()
                .gap(px(8.))
                .child(petit(t, format!("{}.", n + 1)).flex_none())
                .child(petit(t, x.clone()).flex_1().min_w_0())
        }))
}

pub fn seul_un_administrateur(s: &Session) -> Result<(), String> {
    b::is_admin(s)
        .then_some(())
        .ok_or_else(|| "Seul un administrateur choisit la plateforme".to_owned())
}

/// Dans les réglages de facturation : la plateforme choisie, et le chemin de son réglage.
pub fn renvoi(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let st = b::settings(s);
    let nom = pf::nom(s)
        .or(plateformes::nom(&st))
        .unwrap_or("Aucune plateforme choisie")
        .to_owned();
    section(t)
        .child(section_title(t, "Facturation électronique"))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(t.text_muted)
                        .child(nom),
                )
                .child(
                    button("bset-connexion", t, BtnKind::Default, true)
                        .child("Régler")
                        .tooltip(tip("Dans Réglages › Connexions"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.demander(crate::reelin::Demande::Plateforme, cx)
                        }))
                        .test_support(),
                ),
        )
}

/// Réglages : la plateforme agréée, et ce qui dépend d'elle.
pub fn reglages(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let st = b::settings(s);
    let admin = b::is_admin(s);
    let choix = plateformes::choisie(&st);
    let autre = st.plateforme == plateformes::AUTRE;
    let ligne = |nom: &'static str, el: AnyElement| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .min_h(px(44.))
            .border_b_1()
            .border_color(t.line)
            .child(nom)
            .child(div().w(px(280.)).child(el))
    };
    let nom = match choix {
        Some(p) => p.nom,
        None if autre => "Autre plateforme",
        None => "Aucune",
    };
    let mut c = section(t).child(ligne(
        "Plateforme agréée",
        if admin {
            select(
                "bset-plateforme",
                s,
                t,
                nom.to_owned(),
                Field::Plateforme,
                cx,
            )
        } else {
            div().text_color(t.text_muted).child(nom).into_any_element()
        },
    ));
    if autre {
        c = c.child(ligne(
            "Nom",
            if admin {
                field_box(
                    s,
                    "set.plateforme_nom",
                    &st.plateforme_nom,
                    "Nom de la plateforme",
                    t,
                    false,
                )
            } else {
                st.plateforme_nom.clone().into_any_element()
            },
        ));
    }
    let marche = plateformes::marche(&st);
    if marche.is_empty() {
        return c.child(
            petit(
                t,
                "Reelin prépare et contrôle la facture, sans la transmettre.",
            )
            .pt(px(10.)),
        );
    }
    c = c.child(
        div()
            .py(px(12.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().font_weight(W_MEDIUM).child("Pour chaque facture"))
            .child(etapes(t, &marche)),
    );
    // La liaison automatique n'existe pas encore : rien ne s'y tape, aucune clé n'est demandée.
    let (acces, ou) = choix.map_or((&[][..], "Selon la plateforme"), |p| (p.acces, p.ou));
    c.child(
        div()
            .id("bset-liaison")
            .pt(px(10.))
            .border_t_1()
            .border_color(t.line)
            .flex()
            .flex_col()
            .gap(px(8.))
            .tooltip(tip(format!("Demandera un compte d'essai. {ou}")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_color(t.text_faint).child("Liaison automatique"))
                    .child(chip(t, Tone::Set, "Pas encore disponible", false)),
            )
            .children(acces.iter().map(|a| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .opacity(0.5)
                    .child(*a)
                    .child(
                        div()
                            .w(px(280.))
                            .h(CONTROL_SM)
                            .rounded(RADIUS_MD)
                            .border_1()
                            .border_color(t.line),
                    )
            }))
            .test_support(),
    )
}

/// Où en est l'envoi, d'un mot.
pub fn pastille(t: &Tokens, e: &Envoi) -> Div {
    let ton = if e.a_traiter() {
        Tone::Danger
    } else {
        match e.statut() {
            Some(Statut::APPROUVEE | Statut::PAIEMENT_TRANSMIS | Statut::ENCAISSEE) => Tone::Ok,
            Some(Statut::EN_LITIGE | Statut::SUSPENDUE | Statut::APPROUVEE_EN_PARTIE) => Tone::Warn,
            _ if e.etape == Etape::Demande && !e.erreur.is_empty() => Tone::Warn,
            _ => Tone::Set,
        }
    };
    chip(t, ton, e.libelle(), false)
}

/// La carte « Facture électronique » d'une facture émise.
pub fn carte(s: &Session, i: &Invoice, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let id = i.id;
    let st = b::settings(s);
    let envoi = b::envoi(s, id);
    let plateforme = pf::nom(s);
    let mut tete = div().flex().items_center().justify_between().child(card_head(
        "el-carte",
        t,
        "shield",
        "Facture électronique",
        Some(
            "Reelin prépare et contrôle la facture ; une plateforme agréée la transmet au client et à l'administration",
        ),
    ));
    if let Some(e) = envoi {
        tete = tete.child(pastille(t, e));
    }
    let mut c = card(t).gap(px(8.)).child(tete);
    if el::circuit(i) == Circuit::Declaration && envoi.is_none() {
        return c.child(petit(
            t,
            "Client particulier ou étranger : pas de facture électronique. Ces ventes se déclarent à part, avec la comptabilité.",
        ));
    }
    let mut actions = div().flex().flex_wrap().items_center().gap(px(6.));
    let noter = s.billing.ui.menu == Some(Menu::Pick(Field::StatutElectronique(id)));
    let bouton_noter = |cx: &mut Context<SocleApp>| {
        div()
            .relative()
            .child(
                button("el-noter", t, BtnKind::Default, true)
                    .child("Noter un statut")
                    .child(icon("chevron", 12., t.text_muted))
                    .tooltip(tip(
                        "Un statut lu sur votre plateforme, gardé dans l'historique",
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.bill_menu(Menu::Pick(Field::StatutElectronique(id)), cx)
                    }))
                    .test_support(),
            )
            .when(noter, |d| {
                d.child(pick_menu(s, Field::StatutElectronique(id), t, cx))
            })
    };
    match envoi {
        None => {
            let points = el::controler(i, &st, super::bill_docs::corrigee(s, i), s.essai);
            let bloque = points.iter().any(|p| p.bloquant);
            if points.is_empty() {
                c = c.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(icon("check", 13., t.success_text))
                        .child("Rien à corriger"),
                );
            }
            c = c.child(
                div()
                    .flex()
                    .flex_col()
                    .children(points.iter().map(|p| point(t, p.bloquant, &p.texte))),
            );
            match plateforme {
                Some(_) => {
                    let issue = s.billing.ui.issue;
                    let rang = pf::Issue::TOUTES
                        .iter()
                        .position(|x| *x == issue)
                        .unwrap_or(0);
                    actions = actions
                        .child(
                            button("el-confier", t, BtnKind::Primary, true)
                                .when(bloque, |d| d.opacity(0.5))
                                .child(icon("send", 12., t.primary_ink))
                                .child("Confier à la plateforme")
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.bill_confier(id, cx)),
                                )
                                .test_support(),
                        )
                        .child(div().w_full())
                        .child(
                            div()
                                .id("el-issue-aide")
                                .child(petit(t, "Réponse simulée"))
                                .tooltip(tip(
                                    "Bac à sable : rien n'est transmis. Choisissez ce que la plateforme répondra",
                                )),
                        )
                        .child(slide_seg(
                            "el-issue",
                            t,
                            rang,
                            pf::Issue::TOUTES
                                .into_iter()
                                .enumerate()
                                .map(|(n, x)| {
                                    seg_option(
                                        SharedString::from(format!("el-issue-{n}")),
                                        t,
                                        x == issue,
                                    )
                                    .child(x.libelle())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(s) = this.session() {
                                            s.billing.ui.issue = x;
                                        }
                                        cx.notify();
                                    }))
                                    .test_support()
                                    .into_any_element()
                                })
                                .collect(),
                        ));
                }
                None => {
                    let marche = plateformes::marche(&st);
                    c = if marche.is_empty() {
                        c.child(petit(
                            t,
                            "Aucune plateforme choisie : elle se choisit dans Réglages › Connexions.",
                        ))
                    } else {
                        c.child(etapes(t, &marche).id("el-marche").test_support())
                    };
                    actions = actions.child(bouton_noter(cx));
                }
            }
        }
        Some(e) => {
            c = c.child(historique(t, &e.historique, &st.currency));
            if !e.erreur.is_empty() {
                c = c.child(point(t, e.etape == Etape::Bloque, &e.erreur));
            }
            if e.plateforme.is_empty() {
                actions = actions.child(bouton_noter(cx));
            } else if e.etape != Etape::Confie {
                if e.etape == Etape::Demande && !e.erreur.is_empty() {
                    c = c.child(petit(
                        t,
                        format!(
                            "Prochain essai le {}. Reelin demandera d'abord si la facture est arrivée : elle ne partira pas deux fois.",
                            crate::format::date_time(e.prochain)
                        ),
                    ));
                }
                actions = actions.child(
                    button("el-reessayer", t, BtnKind::Default, true)
                        .child(icon("refresh", 12., t.text_muted))
                        .child("Réessayer maintenant")
                        .on_click(cx.listener(move |this, _, _, cx| this.bill_reessayer(id, cx)))
                        .test_support(),
                );
            }
            if e.statut().is_some_and(Statut::echec) {
                c = c.child(petit(
                    t,
                    "Pour la corriger : faites un avoir, puis une nouvelle facture.",
                ));
            }
            if let Some(m) = el::encaissement_a_declarer(e, i) {
                actions = actions.child(
                    button("el-encaisser", t, BtnKind::Primary, true)
                        .child(icon("euro", 12., t.primary_ink))
                        .child(format!(
                            "Déclarer l'encaissement de {}",
                            crate::format::money_cents(m, &st.currency)
                        ))
                        .tooltip(tip(
                            "Pour une prestation de services, la TVA est due à l'encaissement",
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.bill_noter_statut(id, Statut::ENCAISSEE, String::new(), cx)
                        }))
                        .test_support(),
                );
            }
        }
    }
    c.child(actions)
}

// ------------------------------------------------------------------ factures reçues

fn etat(t: &Tokens, r: &Recue) -> Div {
    match r.tri {
        Tri::AVerifier => chip(t, Tone::Warn, "À vérifier", false),
        Tri::Acceptee => chip(t, Tone::Ok, "Acceptée", false),
        Tri::Refusee => chip(t, Tone::Danger, "Refusée", false),
    }
}

/// Celles qui attendent une vérification.
pub fn a_verifier(s: &Session) -> usize {
    b::recues(s)
        .iter()
        .filter(|r| r.tri == Tri::AVerifier)
        .count()
}

pub fn recues(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let cur = b::settings(s).currency;
    let q = query(s, "recues", cx);
    let mut v: Vec<&Recue> = b::recues(s)
        .into_iter()
        .filter(|r| {
            q.is_empty()
                || cleis_core::text::fold(&r.lue.vendeur).contains(&q)
                || cleis_core::text::fold(&r.lue.numero).contains(&q)
        })
        .collect();
    v.sort_by_key(|r| {
        (
            r.tri != Tri::AVerifier,
            std::cmp::Reverse((r.lue.date, r.cree)),
            r.id.clone(),
        )
    });
    let choisie = s
        .billing
        .ui
        .recue
        .map(|id| id.to_string())
        .and_then(|id| v.iter().find(|r| r.id == id))
        .or(v.first())
        .copied();
    let cols = [FILL, col(130.), col(90.), num(110.), col(130.), col(100.)];
    let mut liste = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &["Fournisseur", "Numéro", "Date", "TTC", "Commande", "État"],
    ));
    for r in &v {
        let id: Option<DocId> = r.id.parse().ok();
        let commande = match r.tri {
            Tri::AVerifier => pf::commande_choisie(s, r),
            _ => b::commandes(s)
                .into_iter()
                .find(|c| c.achat.is_some() && c.achat == r.achat),
        };
        liste = liste.child(
            row_of(
                format!("recue-{}", r.id),
                t,
                choisie.is_some_and(|c| c.id == r.id),
            )
            .child(cell(
                cols[0],
                div()
                    .font_weight(W_MEDIUM)
                    .truncate()
                    .child(r.lue.vendeur.clone()),
            ))
            .child(cell(
                cols[1],
                div().text_color(t.text_muted).child(r.lue.numero.clone()),
            ))
            .child(cell(
                cols[2],
                div()
                    .text_color(t.text_muted)
                    .child(r.lue.date.map(b::short_day).unwrap_or_default()),
            ))
            .child(cell(cols[3], crate::format::money_cents(r.lue.ttc, &cur)))
            .child(cell(
                cols[4],
                div()
                    .text_color(t.text_muted)
                    .child(commande.map(|c| c.numero.clone()).unwrap_or_default()),
            ))
            .child(cell(cols[5], etat(t, r)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.bill_focus(window, cx);
                if let Some(s) = this.session() {
                    s.billing.ui.recue = id;
                }
                cx.notify();
            }))
            .test_support(),
        );
    }
    let fond = t.accent_soft;
    let zone = div()
        .id("recues-zone")
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .drag_over::<ExternalPaths>(move |d, _, _, _| d.bg(fond))
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
            this.bill_deposer_recues(paths.paths().to_vec(), cx);
        }))
        .child(crate::scroll::area(
            "recues-liste",
            &s.scrolls,
            div()
                .id("recues-liste")
                .flex_1()
                .overflow_y_scroll()
                .p(px(12.))
                .child(liste)
                .when(v.is_empty(), |d| {
                    d.child(
                        div()
                            .mt(px(16.))
                            .p(px(24.))
                            .rounded(RADIUS_LG)
                            .border_1()
                            .border_dashed()
                            .border_color(t.line_strong)
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(6.))
                            .text_color(t.text_muted)
                            .child(icon("inbox", 16., t.text_muted))
                            .child("Déposez ici un Factur-X reçu"),
                    )
                }),
            t,
            cx,
        ));
    let droite: AnyElement = match choisie.and_then(|r| Some((r, r.id.parse().ok()?))) {
        Some((r, id)) => {
            panel_in(format!("recue-p-{id}"), panneau(s, r, id, t, cx)).into_any_element()
        }
        None => div().into_any_element(),
    };
    let relever = pf::nom(s).map(|p| {
        button("recues-relever", t, BtnKind::Primary, false)
            .child(icon("refresh", 14., t.primary_ink))
            .child("Relever")
            .tooltip(tip(format!(
                "{p} : les factures arrivées depuis la dernière fois"
            )))
            .on_click(cx.listener(|this, _, _, cx| this.bill_relever(cx)))
            .test_support()
    });
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(
            t,
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .children(relever)
                .child(search(s, "recues", "Chercher une facture reçue", t, cx)),
            button("recues-fichier", t, BtnKind::Default, false)
                .child(icon("upload", 14., t.text_muted))
                .child("Ajouter un fichier…")
                .tooltip(tip(
                    "Un Factur-X (PDF) ou son XML, reçu sur votre plateforme ou par e-mail",
                ))
                .on_click(cx.listener(|this, _, _, cx| this.bill_choisir_recues(cx)))
                .test_support(),
            cx,
        ))
        .child(div().flex_1().min_h_0().flex().child(zone).child(droite))
}

fn panneau(s: &Session, r: &Recue, id: DocId, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let st = b::settings(s);
    let cur = &st.currency;
    let l = &r.lue;
    let a_verifier = r.tri == Tri::AVerifier;
    let montant = |nom: &str, c: i64| {
        div()
            .flex()
            .justify_between()
            .child(div().text_color(t.text_muted).child(nom.to_owned()))
            .child(crate::format::money_cents(c, cur))
    };
    let siren = if l.vendeur_siren.is_empty() {
        String::new()
    } else {
        format!(" · SIREN {}", l.vendeur_siren)
    };
    let nature = if l.avoir() { "Avoir" } else { "Facture" };
    let mut corps = div()
        .id("recue-corps")
        .flex_1()
        .overflow_y_scroll()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(
                    div()
                        .min_w_0()
                        .font_weight(W_MEDIUM)
                        .whitespace_normal()
                        .child(l.vendeur.clone()),
                )
                .child(etat(t, r)),
        )
        .child(petit(t, format!("{nature} {}{siren}", l.numero)));
    if let Some(f) = r.fichier.clone() {
        let space = r.space.c();
        corps =
            corps.child(
                button("recue-ouvrir", t, BtnKind::Default, true)
                    .child(icon("file", 13., t.text_muted))
                    .child(div().min_w_0().truncate().child(f.1.clone()))
                    .tooltip(tip("Ouvrir la facture"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.bill_ouvrir_fichier(space, f.clone(), cx)
                    }))
                    .test_support(),
            );
    }
    for (texte, m) in l.lignes.iter().take(8) {
        corps = corps.child(
            div()
                .flex()
                .justify_between()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().truncate().child(texte.clone()))
                .child(crate::format::money_cents(*m, cur)),
        );
    }
    if l.lignes.len() > 8 {
        corps = corps.child(petit(t, format!("et {} autres lignes", l.lignes.len() - 8)));
    }
    corps = corps
        .child(div().h(px(1.)).bg(t.line))
        .child(montant("HT", l.ht))
        .child(montant("TVA", l.tva))
        .child(montant("TTC", l.ttc).font_weight(W_MEDIUM));
    if let Some(e) = l.echeance {
        corps = corps.child(petit(t, format!("À payer le {}", b::full_day(e))));
    }
    let mut double = None;
    if a_verifier {
        double = el::doublon(r, b::recues(s), b::tous_achats(s));
        for a in double.iter().cloned().chain(el::alertes(r, &st)) {
            corps = corps.child(point(t, false, &a));
        }
        let commande = pf::commande_choisie(s, r);
        corps = corps.child(petit(t, "Commande")).child(select(
            "recue-commande",
            s,
            t,
            commande.map_or("Aucune commande".to_owned(), |c| {
                format!("{} · {}", c.numero, c.objet)
            }),
            Field::RecueCommande(id),
            cx,
        ));
        if let Some(c) = commande {
            if c.ht != l.ht {
                corps = corps.child(point(
                    t,
                    false,
                    &format!(
                        "La commande était de {} HT",
                        crate::format::money_cents(c.ht, cur)
                    ),
                ));
            }
            corps = corps.child(petit(
                t,
                format!("Dossier : {}", b::project_name(s, c.projet.c())),
            ));
        } else {
            let choisi = s.billing.ui.recue_dossier.get(&id).copied().flatten();
            corps = corps.child(petit(t, "Dossier")).child(select(
                "recue-dossier",
                s,
                t,
                match choisi {
                    Some(p) => b::project_name(s, Some(p)),
                    None => "Frais généraux".into(),
                },
                Field::RecueDossier(id),
                cx,
            ));
        }
    }
    corps = corps.child(historique(t, &r.historique, cur));
    let refus = s.billing.ui.menu == Some(Menu::Pick(Field::RefusRecue(id)));
    let sans_pied = !a_verifier && r.achat.is_none();
    let mut pied = div()
        .p(px(14.))
        .border_t_1()
        .border_color(t.line)
        .flex()
        .gap(px(8.));
    if a_verifier {
        pied = pied
            .child(
                div()
                    .flex_1()
                    .relative()
                    .child(
                        button("recue-refuser", t, BtnKind::Default, false)
                            .w_full()
                            .justify_center()
                            .child(icon("x", 14., t.text_muted))
                            .child("Refuser")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.bill_menu(Menu::Pick(Field::RefusRecue(id)), cx)
                            }))
                            .test_support(),
                    )
                    .when(refus, |d| {
                        d.child(pick_menu(s, Field::RefusRecue(id), t, cx))
                    }),
            )
            .child(
                button(
                    "recue-accepter",
                    t,
                    if double.is_some() {
                        BtnKind::Default
                    } else {
                        BtnKind::Primary
                    },
                    false,
                )
                .flex_1()
                .justify_center()
                .child(if double.is_some() {
                    "Accepter quand même"
                } else {
                    "Accepter"
                })
                .tooltip(tip(
                    "Elle devient un achat à payer, sur ce dossier et cette commande",
                ))
                .on_click(cx.listener(move |this, _, _, cx| this.bill_accepter_recue(id, cx)))
                .test_support(),
            );
    } else if let Some(a) = r.achat {
        pied = pied.child(
            button("recue-achat", t, BtnKind::Default, false)
                .flex_1()
                .justify_center()
                .child("Voir l'achat")
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.purchase = Some(a);
                        s.billing.ui.liste = Liste::Tout;
                        s.billing.ui.bought = Bought::All;
                    }
                    this.bill_go(View::Purchases, cx)
                }))
                .test_support(),
        );
    }
    div()
        .w(px(340.))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(t.line)
        .flex()
        .flex_col()
        .child(crate::scroll::area("recue-corps", &s.scrolls, corps, t, cx))
        .when(!sans_pied, |d| d.child(pied))
}

impl SocleApp {
    fn bill_choisir_recues(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Ajouter".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                this.update(cx, |this, cx| this.bill_deposer_recues(paths, cx))
                    .ok();
            }
        })
        .detach();
    }
}
