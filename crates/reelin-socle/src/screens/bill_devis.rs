//! Ce qu'un devis tient de son client (devise, TVA, langue, accords-cadres : D-64, D-69), le
//! déplacement guidé (D-67) et les suggestions de la saisie d'une ligne (D-52).

use super::billing::*;
use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::VersCleis;
use crate::theme::*;
use crate::ui::*;
use cleis_core::ContactId;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, Window, div, px};
use gpui_kit::{Focusable, TestSupportExt};
use reelin_core::catalogue::{Suggestion, suggerer, suivre_accords, traduire};
use reelin_core::deplacement::{self as dep, Deplacement, Transport};
use reelin_core::devises::{self, Conditions, RegimeTva};
use reelin_core::facturation::*;

/// Ce qui se choisit dans les conditions d'un client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Volet {
    Pays,
    Regime,
    Devise,
    Langue,
    Delai,
}

/// La ligne en cours de saisie : sa case et la suggestion choisie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saisie {
    pub cle: String,
    pub choix: usize,
}

pub type Choix = (String, String, Option<&'static str>, bool);

// ------------------------------------------------------------------ données

/// La devise montrée pour une pièce.
pub fn devise_de(s: &Session, id: DocId) -> String {
    b::quote(s, id)
        .filter(|q| q.etrangere())
        .map(|q| q.devise.clone())
        .or_else(|| {
            b::invoice(s, id)
                .filter(|i| i.etrangere())
                .map(|i| i.devise.clone())
        })
        .unwrap_or_else(|| b::settings(s).currency)
}

/// Le dernier cours noté pour cette devise ; 0 : jamais employée.
fn dernier_cours(s: &Session, devise: &str) -> i64 {
    b::quotes(s)
        .iter()
        .filter(|q| q.devise == devise && q.cours > 0)
        .max_by_key(|q| (q.date, q.created))
        .map_or(0, |q| q.cours)
}

fn anglais(s: &Session, langue: &str) -> bool {
    if langue.is_empty() {
        b::settings(s).doc_language == "en"
    } else {
        langue == "en"
    }
}

fn changer_langue(s: &Session, q: &mut Quote, langue: &str) {
    let en = anglais(s, langue);
    if en != anglais(s, &q.langue) {
        traduire(
            &mut q.lines,
            &crate::catalogue::catalogue(s),
            &b::rates(s),
            en,
        );
    }
    q.langue = langue.to_owned();
}

/// Le client d'un devis, avec sa TVA, sa devise, sa langue et ses prix convenus. La personne et
/// le bon de commande restent ; une devise choisie sur ce devis reste si le client est le même.
pub fn poser_client(s: &Session, q: &mut Quote, c: Option<ContactId>) {
    let avant = q.client.clone();
    q.client = b::party_of(s, c);
    q.client.person = avant.person;
    q.client.person_email = avant.person_email;
    q.client.purchase_order = avant.purchase_order;
    devises::suivre_regime(
        &mut q.lines,
        avant.regime,
        &q.client,
        b::settings(s).charged_rate(),
    );
    let t = b::conditions(s, c);
    let autre = avant.contact != q.client.contact;
    let voulue = if t.devise.is_empty() {
        "EUR"
    } else {
        &t.devise
    };
    if (autre || !t.devise.is_empty()) && voulue != q.devise() {
        q.changer_devise(voulue, dernier_cours(s, voulue));
    }
    if autre || !t.langue.is_empty() {
        changer_langue(s, q, &t.langue);
    }
    suivre_accords(q, &crate::catalogue::catalogue(s), &b::rates(s));
    if q.client.delai != avant.delai {
        let en = anglais(s, &q.langue);
        q.payment = match q.client.delai {
            Some(d) if en => d.nom_anglais(),
            Some(d) => d.nom(),
            None => b::settings(s).payment_terms,
        };
    }
}

/// Des lignes neuves (en euros, en français) mises aux conditions d'une pièce.
pub fn habiller(s: &Session, id: DocId) -> impl FnOnce(&mut Vec<Line>) + 'static {
    let base = b::quote(s, id)
        .map(|q| Quote {
            client: q.client.clone(),
            date: q.date,
            devise: q.devise.clone(),
            cours: q.cours,
            langue: q.langue.clone(),
            ..Default::default()
        })
        .or_else(|| {
            b::invoice(s, id).map(|i| Quote {
                client: i.client.clone(),
                date: i.date,
                devise: i.devise.clone(),
                cours: i.cours,
                langue: i.langue.clone(),
                ..Default::default()
            })
        })
        .unwrap_or_default();
    let en = anglais(s, &base.langue);
    let (cat, r) = (crate::catalogue::catalogue(s), b::rates(s));
    move |lignes| {
        let mut q = base;
        q.lines = std::mem::take(lignes);
        for l in &mut q.lines {
            l.vat = devises::taux_de(&q.client, l.vat);
        }
        if q.etrangere() {
            devises::convertir(&mut q.lines, 0, q.cours);
        }
        suivre_accords(&mut q, &cat, &r);
        if en {
            traduire(&mut q.lines, &cat, &r, true);
        }
        *lignes = q.lines;
    }
}

/// Une case tapée dans les conditions d'un client (la mention de TVA).
pub fn commit_mention(s: &mut Session, c: ContactId, v: &str) -> Result<(), String> {
    let mut t = b::conditions(s, Some(c));
    t.mention = v.trim().to_owned();
    ecrire_conditions(s, c, t)
}

/// Enregistre les conditions ; le devis en brouillon ouvert de ce client les suit.
fn ecrire_conditions(s: &mut Session, c: ContactId, t: Conditions) -> Result<(), String> {
    let quoi = format!("Conditions de {}", b::contact_name(s, Some(c)));
    b::save_all(
        s,
        |s, ws| {
            b::also(s, ws, t)?;
            let View::Quote(id) = s.billing.ui.view else {
                return Ok(());
            };
            let ouvert = b::quote(s, id)
                .filter(|q| q.status == QuoteStatus::Draft && q.client.contact.c() == Some(c))
                .cloned();
            match ouvert {
                Some(mut q) => {
                    poser_client(s, &mut q, Some(c));
                    b::also(s, ws, q)
                }
                None => Ok(()),
            }
        },
        &quoi,
    )
}

/// Les factures suivent le client du jour, sauf la TVA, fixée avec leurs lignes.
pub fn client_du_jour(s: &Session, p: &Party) -> Party {
    let Some(c) = p.contact else {
        return p.clone();
    };
    Party {
        person: p.person.clone(),
        person_email: p.person_email.clone(),
        purchase_order: p.purchase_order.clone(),
        pays: p.pays.clone(),
        regime: p.regime,
        mention_tva: p.mention_tva.clone(),
        ..b::party_of(s, Some(c.c()))
    }
}

/// La TVA du client a changé depuis que la facture est écrite.
pub fn tva_changee(s: &Session, p: &Party) -> bool {
    p.contact
        .is_some_and(|c| b::party_of(s, Some(c.c())).regime != p.regime)
}

// ------------------------------------------------------------------ les listes

pub fn options(s: &Session, f: Field) -> Vec<Choix> {
    let devises_de = |cur: &str| -> Vec<Choix> {
        devises::DEVISES
            .iter()
            .map(|(k, n)| {
                (
                    (*k).to_owned(),
                    format!("{k} · {n}"),
                    None,
                    *k == cur || (cur.is_empty() && *k == "EUR"),
                )
            })
            .collect()
    };
    let langues = |cur: &str| -> Vec<Choix> {
        [
            ("", "Celle de l'entreprise"),
            ("fr", "Français"),
            ("en", "Anglais"),
        ]
        .iter()
        .map(|(k, n)| ((*k).to_owned(), (*n).to_owned(), None, *k == cur))
        .collect()
    };
    match f {
        Field::Client(c, v) => {
            let t = b::conditions(s, Some(c));
            match v {
                Volet::Pays => {
                    let cur = if t.pays.is_empty() { "FR" } else { &t.pays };
                    devises::PAYS
                        .iter()
                        .map(|(k, n)| ((*k).to_owned(), (*n).to_owned(), None, *k == cur))
                        .collect()
                }
                Volet::Regime => RegimeTva::TOUS
                    .iter()
                    .map(|r| (r.cle().to_owned(), r.nom().to_owned(), None, *r == t.regime))
                    .collect(),
                Volet::Devise => devises_de(&t.devise),
                Volet::Langue => langues(&t.langue),
                Volet::Delai => super::bill_facturer::delais(
                    t.delai,
                    format!("Celui de l'entreprise · {}", b::settings(s).delai().nom()),
                ),
            }
        }
        Field::DevisDevise(id) => devises_de(b::quote(s, id).map_or("", |q| q.devise())),
        Field::DevisLangue(id) => langues(b::quote(s, id).map_or("", |q| &q.langue)),
        _ => vec![],
    }
}

pub fn choisir(s: &mut Session, f: Field, k: &str) -> Result<(), String> {
    match f {
        Field::Client(c, v) => {
            let mut t = b::conditions(s, Some(c));
            match v {
                Volet::Pays => {
                    t.pays = if k == "FR" {
                        String::new()
                    } else {
                        k.to_owned()
                    };
                    t.regime = RegimeTva::du_pays(k);
                }
                Volet::Regime => t.regime = RegimeTva::de_cle(k),
                Volet::Devise => {
                    t.devise = if k == "EUR" {
                        String::new()
                    } else {
                        k.to_owned()
                    }
                }
                Volet::Langue => t.langue = k.to_owned(),
                Volet::Delai => t.delai = reelin_core::facturer::Delai::de_cle(k),
            }
            ecrire_conditions(s, c, t)
        }
        Field::DevisDevise(id) | Field::DevisLangue(id) => {
            let Some(mut q) = b::quote(s, id).cloned() else {
                return Ok(());
            };
            if matches!(f, Field::DevisDevise(_)) {
                if k != q.devise() {
                    q.changer_devise(k, dernier_cours(s, k));
                }
            } else {
                changer_langue(s, &mut q, k);
            }
            let quoi = format!("Devis {}", q.number);
            b::save(s, q, &quoi)
        }
        _ => Ok(()),
    }
}

// ------------------------------------------------------------------ les panneaux

fn rang(t: &Tokens, l: &str, el: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .min_h(px(28.))
        .child(div().text_color(t.text_muted).child(l.to_owned()))
        .child(el)
}

/// Les conditions dans l'onglet Facturation d'un contact.
pub fn conditions_contact(
    s: &Session,
    c: ContactId,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let co = b::conditions(s, Some(c));
    let mut liste = |v: Volet, l: &str, id: &'static str| {
        let f = Field::Client(c, v);
        let choisi = options(s, f)
            .into_iter()
            .find(|o| o.3)
            .map_or_else(|| "—".to_owned(), |o| o.1);
        rang(
            t,
            l,
            div().w(px(190.)).child(select(id, s, t, choisi, f, cx)),
        )
    };
    let d = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(liste(Volet::Pays, "Pays", "ct-pays"))
        .child(liste(Volet::Regime, "TVA", "ct-regime"));
    let d = d.when(co.regime != RegimeTva::France, |d| {
        d.child(field_box(
            s,
            format!("c.{c}.mention_tva"),
            &co.mention,
            if co.regime == RegimeTva::Autre {
                "Mention de l'exonération"
            } else {
                "Mention : celle de la loi"
            },
            t,
            false,
        ))
    });
    d.child(liste(Volet::Devise, "Devise", "ct-devise"))
        .child(liste(Volet::Langue, "Langue des documents", "ct-langue"))
        .child(liste(Volet::Delai, "Délai de paiement", "ct-delai"))
}

/// Devise, TVA et langue, à droite du devis.
pub fn carte_devis(
    s: &Session,
    q: &Quote,
    edit: bool,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let id = q.id;
    let langue = if anglais(s, &q.langue) {
        "Anglais"
    } else {
        "Français"
    };
    let texte = |x: String| div().child(x).into_any_element();
    let mut d = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().font_weight(W_MEDIUM).child("Devise, TVA et langue"))
        .child(rang(
            t,
            "Devise",
            if edit {
                div()
                    .w(px(150.))
                    .child(select(
                        "bq-devise",
                        s,
                        t,
                        q.devise().to_owned(),
                        Field::DevisDevise(id),
                        cx,
                    ))
                    .into_any_element()
            } else {
                texte(q.devise().to_owned())
            },
        ));
    if q.etrangere() {
        let cours = if q.cours > 0 {
            devises::cours_fr(q.cours)
        } else {
            String::new()
        };
        d = d.child(rang(
            t,
            &format!("1 € en {}", q.devise()),
            if edit {
                div()
                    .w(px(90.))
                    .child(field_box(
                        s,
                        format!("q.{id}.cours"),
                        &cours,
                        "Cours",
                        t,
                        true,
                    ))
                    .into_any_element()
            } else {
                texte(cours)
            },
        ));
        d = d.child(
            div()
                .id("bq-contre-valeur")
                .text_size(TEXT_SM)
                .text_color(if q.cours > 0 {
                    t.text_muted
                } else {
                    t.warning_text
                })
                .whitespace_normal()
                .child(if q.cours > 0 {
                    format!(
                        "Soit {} HT au cours du devis",
                        crate::format::money_cents(q.totaux_eur().excl, "EUR")
                    )
                } else {
                    "Tapez le cours : les prix du catalogue seront convertis".to_owned()
                })
                .test_support(),
        );
    }
    let tva = match (edit, q.client.contact) {
        (true, Some(c)) => div()
            .w(px(190.))
            .child(select(
                "bq-regime",
                s,
                t,
                q.client.regime.nom().to_owned(),
                Field::Client(c.c(), Volet::Regime),
                cx,
            ))
            .into_any_element(),
        _ => texte(q.client.regime.nom().to_owned()),
    };
    let mention = q.client.regime.mention(q.operation, &q.client.mention_tva);
    d.child(rang(t, "TVA", tva))
        .when(!mention.is_empty(), |d| {
            d.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .whitespace_normal()
                    .child(mention),
            )
        })
        .child(rang(
            t,
            "Langue",
            if edit {
                div()
                    .w(px(150.))
                    .child(select(
                        "bq-langue",
                        s,
                        t,
                        langue.to_owned(),
                        Field::DevisLangue(id),
                        cx,
                    ))
                    .into_any_element()
            } else {
                texte(langue.to_owned())
            },
        ))
}

// ------------------------------------------------------------------ le déplacement guidé

const CASES: [&str; 7] = [
    "destination",
    "km",
    "personnes",
    "jours",
    "trajet",
    "repas",
    "nuit",
];

/// Le déplacement tel qu'il est tapé dans le dialogue.
fn lu(s: &Session, cx: &gpui_kit::App) -> Deplacement {
    let ui = &s.billing.ui;
    let mut d = ui.deplacement.clone().unwrap_or_default();
    for c in CASES {
        let k = format!("dlg.dep.{c}");
        if !ui.boxes.map.contains_key(&k) {
            continue;
        }
        let v = ui.text(&k, cx);
        let n = v.trim().parse::<u32>().ok().map(|n| n.min(999));
        let m = b::parse_cents(&v).filter(|m| *m >= 0);
        match c {
            "destination" => d.destination = v.trim().to_owned(),
            "km" => d.km = v.trim().parse().ok().filter(|k| *k >= 0).unwrap_or(0),
            "personnes" => d.personnes = n.unwrap_or(0),
            "jours" => d.jours = n.unwrap_or(0),
            "trajet" => d.trajet = m.unwrap_or(0),
            "repas" => d.repas = m.unwrap_or(0),
            _ => d.nuit = m.unwrap_or(0),
        }
    }
    d
}

/// Le contenu du dialogue : le trajet, l'équipe, les prix, et ce que cela donne.
pub fn corps_deplacement(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let base = s.billing.ui.deplacement.clone().unwrap_or_default();
    let d = lu(s, cx);
    let boite = |cle: &str, v: String, ph: &'static str| {
        field_box(s, format!("dlg.dep.{cle}"), &v, ph, t, false)
    };
    let montant = |v: i64| crate::format::money_cents(v, "EUR");
    let case = |l: &str, el: AnyElement| {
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
    };
    let ligne = || div().flex().gap(px(10.));
    let voiture = d.transport == Transport::Voiture;
    let sel = Transport::TOUS
        .iter()
        .position(|x| *x == d.transport)
        .unwrap_or(0);
    let transport = slide_seg(
        "dep-transport",
        t,
        sel,
        Transport::TOUS
            .into_iter()
            .enumerate()
            .map(|(n, x)| {
                seg_option(SharedString::from(format!("dep-t-{n}")), t, n == sel)
                    .px(px(10.))
                    .child(x.nom())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.bill_deplacement_regler(
                            move |d| {
                                let voiture = d.transport == Transport::Voiture;
                                if voiture != (x == Transport::Voiture) {
                                    d.trajet = if voiture { 15_000 } else { 64 };
                                }
                                d.transport = x;
                            },
                            cx,
                        )
                    }))
                    .test_support()
                    .into_any_element()
            })
            .collect(),
    );
    let coche = |id: &'static str, l: &str, on: bool, veille: bool, cx: &mut Context<SocleApp>| {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .child(tick_box(t, on))
            .child(l.to_owned())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.bill_deplacement_regler(
                    move |d| {
                        if veille {
                            d.veille = !d.veille
                        } else {
                            d.lendemain = !d.lendemain
                        }
                    },
                    cx,
                )
            }))
            .test_support()
    };
    let [trajet, repas, logement] = d.montants();
    let resume = |l: &str, v: i64| {
        div()
            .flex()
            .justify_between()
            .text_color(t.text_muted)
            .child(l.to_owned())
            .child(div().text_color(t.text).child(montant(v)))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(ligne().items_end().child(case(
            "Destination",
            boite("destination", base.destination.clone(), "Ville"),
        )))
        .child(ligne().items_end().child(transport).when(voiture, |l| {
            l.child(case(
                "Kilomètres, aller et retour",
                boite("km", base.km.to_string(), "0"),
            ))
        }))
        .child(
            ligne()
                .child(case(
                    "Personnes",
                    boite("personnes", base.personnes.to_string(), "1"),
                ))
                .child(case(
                    "Jours sur place",
                    boite("jours", base.jours.to_string(), "1"),
                )),
        )
        .child(
            ligne()
                .child(coche("dep-veille", "Arrivée la veille", d.veille, true, cx))
                .child(coche(
                    "dep-lendemain",
                    "Retour le lendemain",
                    d.lendemain,
                    false,
                    cx,
                )),
        )
        .child(
            ligne()
                .child(case(
                    if voiture {
                        "Le kilomètre"
                    } else {
                        "Aller-retour / pers."
                    },
                    boite("trajet", montant(base.trajet), "0"),
                ))
                .child(case("Un repas", boite("repas", montant(base.repas), "0")))
                .child(case("Une nuit", boite("nuit", montant(base.nuit), "0"))),
        )
        .child(
            div()
                .p(px(10.))
                .rounded(RADIUS_MD)
                .bg(t.chrome)
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(resume("Trajet", trajet))
                .child(resume(
                    &format!("Repas · {} par personne", d.repas_par_personne()),
                    repas,
                ))
                .child(resume(
                    &format!("Logement · {} nuit(s)", d.nuits()),
                    logement,
                ))
                .child(
                    div()
                        .id("dep-total")
                        .flex()
                        .justify_between()
                        .font_weight(W_STRONG)
                        .child("Total HT")
                        .child(montant(d.total()))
                        .test_support(),
                ),
        )
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .whitespace_normal()
                .child("Une provision, sans marge : elle s'ajuste ensuite sur les justificatifs."),
        )
}

/// Le devis a changé depuis le calcul du déplacement.
pub fn bandeau_deplacement(q: &Quote, t: &Tokens, cx: &mut Context<SocleApp>) -> Option<Div> {
    let p = dep::a_revoir(q)?;
    let d = q.deplacement.as_ref()?;
    let id = q.id;
    let mut quoi = vec![];
    if p.personnes != d.personnes {
        quoi.push(format!(
            "{} personnes au lieu de {}",
            p.personnes, d.personnes
        ));
    }
    if p.jours != d.jours {
        quoi.push(format!("{} jours au lieu de {}", p.jours, d.jours));
    }
    Some(
        div()
            .px(px(12.))
            .py(px(8.))
            .rounded(RADIUS_MD)
            .bg(t.warning_bg)
            .flex()
            .items_center()
            .gap(px(8.))
            .child(icon("car", 14., t.warning_text))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .child(format!("Déplacement à revoir : {}", quoi.join(", "))),
            )
            .child(
                button("dep-maj", t, BtnKind::Default, true)
                    .child("Mettre à jour")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.bill_deplacement_ecrire(id, p.clone(), cx)
                    }))
                    .test_support(),
            )
            .child(
                button("dep-garder", t, BtnKind::Ghost, true)
                    .child("Garder")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.billing_do(cx, |s| {
                            let Some(mut q) = b::quote(s, id).cloned() else {
                                return Ok(());
                            };
                            let vu = dep::equipe(&q);
                            if let Some(d) = &mut q.deplacement {
                                (d.equipe, d.vendus) = vu;
                            }
                            let quoi = format!("Devis {}", q.number);
                            b::save(s, q, &quoi)
                        })
                    }))
                    .test_support(),
            ),
    )
}

impl SocleApp {
    /// Ouvre le dialogue : les réponses d'avant, sinon l'équipe du devis et les prix du dernier
    /// déplacement vendu.
    pub fn bill_deplacement(&mut self, id: DocId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(q) = b::quote(s, id) else { return };
        let mut d = dep::proposer(q);
        if q.deplacement.is_none()
            && let Some(a) = b::quotes(s)
                .into_iter()
                .filter(|x| x.deplacement.is_some())
                .max_by_key(|x| (x.date, x.created))
                .and_then(|x| x.deplacement.clone())
        {
            (d.transport, d.trajet) = (a.transport, a.trajet);
            (d.repas, d.nuit) = (a.repas, a.nuit);
        }
        s.billing.ui.deplacement = Some(d);
        s.billing
            .ui
            .boxes
            .map
            .retain(|k, _| !k.starts_with("dlg.dep."));
        self.bill_dialog(Some(Dialog::Deplacement(id)), cx);
    }

    /// Change un réglage du dialogue sans perdre ce qui est tapé.
    fn bill_deplacement_regler(
        &mut self,
        f: impl FnOnce(&mut Deplacement),
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let mut d = lu(s, cx);
        f(&mut d);
        s.billing.ui.deplacement = Some(d);
        cx.notify();
    }

    /// « Ajouter au devis ».
    pub fn bill_deplacement_ok(&mut self, id: DocId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let d = lu(s, cx);
        if d.total() == 0 {
            self.toast("Ce déplacement ne coûte rien : vérifiez les nombres", cx);
            return;
        }
        s.billing.ui.dialog = None;
        s.billing.ui.boxes.map.retain(|k, _| !k.starts_with("dlg."));
        self.bill_deplacement_ecrire(id, d, cx);
    }

    fn bill_deplacement_ecrire(&mut self, id: DocId, d: Deplacement, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let Some(mut q) = b::quote(s, id).cloned() else {
                return Ok(());
            };
            let taux = b::settings(s).charged_rate();
            dep::appliquer(&mut q, d, taux, || uuid::Uuid::new_v4().to_string());
            let quoi = format!("Devis {}", q.number);
            b::save(s, q, &quoi)
        });
    }
}

// ------------------------------------------------------------------ le descriptif en grand

fn texte_ligne(s: &Session, id: DocId, i: usize) -> Option<String> {
    b::quote(s, id)
        .map(|q| &q.lines)
        .or_else(|| b::invoice(s, id).map(|f| &f.lines))
        .and_then(|l| l.get(i))
        .map(|l| l.texte.clone())
}

pub fn corps_descriptif(s: &Session, id: DocId, i: usize, t: &Tokens) -> Option<Div> {
    let ligne = b::quote(s, id)
        .map(|q| &q.lines)
        .or_else(|| b::invoice(s, id).map(|f| &f.lines))
        .and_then(|l| l.get(i))?;
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_color(t.text_muted)
                    .child(ligne.description.clone()),
            )
            .children(s.billing.ui.zone.as_ref().map(Textarea::new)),
    )
}

/// L'en-tête du devis : un texte libre, que les rubriques de la fiche projet complètent.
pub fn corps_entete(s: &Session, id: DocId, t: &Tokens, cx: &mut Context<SocleApp>) -> Option<Div> {
    b::quote(s, id)?;
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .children(s.billing.ui.zone.as_ref().map(Textarea::new))
            .child(
                div().flex().child(
                    button("bq-rubriques", t, BtnKind::Default, true)
                        .child("Compléter les rubriques")
                        .tooltip(tip(
                            "Livrables, durée, dates, lieux, formats, langues, livraison. \
                             Une rubrique vide n'est pas imprimée",
                        ))
                        .on_click(cx.listener(|this, _, window, cx| {
                            let Some(z) = this.session().and_then(|s| s.billing.ui.zone.clone())
                            else {
                                return;
                            };
                            z.update(cx, |z, cx| {
                                let v = reelin_core::fiche_projet::completer(&z.value());
                                z.set_value(v, window, cx);
                            });
                        }))
                        .test_support(),
                ),
            ),
    )
}

impl SocleApp {
    pub fn bill_entete_ok(&mut self, id: DocId, cx: &mut Context<Self>) {
        let Some(z) = self.session().and_then(|s| s.billing.ui.zone.take()) else {
            return;
        };
        let v = reelin_core::fiche_projet::epurer(&z.read(cx).value());
        self.bill_dialog(None, cx);
        self.billing_do(cx, |s| match b::quote(s, id).cloned() {
            Some(mut q) if q.introduction != v => {
                q.introduction = v;
                let quoi = format!("Devis {}", q.number);
                b::save(s, q, &quoi)
            }
            _ => Ok(()),
        });
    }

    /// La zone de texte du dialogue « Descriptif », faite quand il s'ouvre.
    pub fn bill_zone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let texte = match s.billing.ui.dialog {
            Some(
                Dialog::Descriptif(..)
                | Dialog::DescriptifActivite(_)
                | Dialog::Relance(..)
                | Dialog::Entete(_),
            ) if s.billing.ui.zone.is_some() => {
                return;
            }
            Some(Dialog::Descriptif(id, i)) => texte_ligne(s, id, i).unwrap_or_default(),
            Some(Dialog::DescriptifActivite(en)) => {
                super::bill_catalogue::descriptif(s, en).unwrap_or_default()
            }
            Some(Dialog::Entete(id)) => {
                let texte = b::quote(s, id).map_or("", |q| &q.introduction);
                match texte.trim() {
                    "" => reelin_core::fiche_projet::completer(""),
                    t => t.to_owned(),
                }
            }
            Some(Dialog::Relance(id, n)) => super::bill_relance::texte(s, id, n)
                .map(|x| x.1)
                .unwrap_or_default(),
            _ => {
                s.billing.ui.zone = None;
                return;
            }
        };
        let zone = cx.new(|cx| {
            let mut z = TextareaState::new(window, cx).auto_grow(5, 14);
            z.set_value(texte, window, cx);
            z.focus(window, cx);
            z
        });
        if let Some(s) = self.session() {
            s.billing.ui.zone = Some(zone);
        }
        cx.notify();
    }

    pub fn bill_descriptif_ok(&mut self, id: DocId, i: usize, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(z) = s.billing.ui.zone.take() else {
            return;
        };
        let v = z.read(cx).value().trim_end().to_owned();
        s.billing.ui.dialog = None;
        self.bill_line_set(id, i, move |l| l.texte = v, cx);
    }
}

// ------------------------------------------------------------------ la saisie d'une ligne

/// Les lignes libres et les activités déjà vendues à ce client, en euros, du plus récent.
fn deja_vendu(s: &Session, id: DocId) -> Vec<Line> {
    let client = b::quote(s, id)
        .and_then(|q| q.client.contact)
        .or_else(|| b::invoice(s, id).and_then(|i| i.client.contact));
    if client.is_none() {
        return vec![];
    }
    let mut v: Vec<&Quote> = b::quotes(s)
        .into_iter()
        .filter(|q| q.id != id && q.client.contact == client && q.status != QuoteStatus::Draft)
        .collect();
    v.sort_by_key(|q| std::cmp::Reverse((q.date, q.created)));
    v.into_iter()
        .take(40)
        .flat_map(|q| q.en_euros().into_owned().lines)
        .collect()
}

/// La ligne en cours de saisie d'une case : `q.<devis>.l.<rang>.desc`.
fn suggestions(s: &Session, id: DocId, cle: &str, cx: &gpui_kit::App) -> Vec<Suggestion> {
    suggerer(
        &s.billing.ui.text(cle, cx),
        &crate::catalogue::catalogue(s),
        &b::rates(s),
        &deja_vendu(s, id),
        7,
    )
}

/// Le menu des suggestions, sous la description tapée.
pub fn menu_suggestions(
    s: &Session,
    id: DocId,
    rang: usize,
    cle: &str,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Option<AnyElement> {
    let choix = s.billing.ui.saisie.as_ref().filter(|x| x.cle == cle)?.choix;
    let v = suggestions(s, id, cle, cx);
    if v.is_empty() {
        return None;
    }
    let (r, cur) = (b::rates(s), b::settings(s).currency);
    let cat = crate::catalogue::catalogue(s);
    let choix = choix.min(v.len() - 1);
    let mut m = menu_box(t).id("bl-suggestions").w(px(380.)).occlude();
    for (n, x) in v.into_iter().enumerate() {
        let (nom, prix, deja) = match &x {
            Suggestion::Activite { id, option, deja } => {
                let a = r.activity(id)?;
                let o = cat.fiche(id).and_then(|f| f.option(option));
                let nom = o.map_or(a.name.clone(), |o| format!("{} · {}", a.name, o.nom));
                (nom, o.map_or(a.price(), |o| o.prix), *deja)
            }
            Suggestion::Ligne(l) => (l.description.clone(), l.price, true),
        };
        m = m.child(
            menu_item(
                SharedString::from(format!("bl-sug-{n}")),
                t,
                Some(if matches!(x, Suggestion::Ligne(_)) {
                    "text"
                } else {
                    "tag"
                }),
                nom,
                false,
            )
            .when(n == choix, |d| d.bg(t.surface_hover))
            .child(div().flex_1())
            .when(deja, |d| {
                d.child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child("déjà vendu"),
                )
            })
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(b::exact(prix, &cur)),
            )
            // À l'appui, avant que la case perde le clavier.
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.bill_prendre(id, rang, x.clone(), cx)
                }),
            )
            .test_support(),
        );
    }
    m = m.child(
        div()
            .px(px(8.))
            .py(px(4.))
            .text_size(TEXT_XS)
            .text_color(t.text_faint)
            .child("↑ ↓ choisir · Entrée ajouter · Échap garder le texte"),
    );
    Some(popup_below_left(drop_in(m.test_support()), CONTROL_MD).into_any_element())
}

impl SocleApp {
    /// La suggestion prise : la ligne devient cette prestation, la quantité se tape ensuite.
    fn bill_prendre(&mut self, id: DocId, rang: usize, x: Suggestion, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let cle = if b::quote(s, id).is_some() { "q" } else { "i" };
        s.billing.ui.saisie = None;
        // La case de l'ancien texte disparaît : elle ne s'enregistre pas en perdant le clavier.
        s.billing
            .ui
            .boxes
            .map
            .retain(|k, _| !k.starts_with(&format!("{cle}.{id}.l.{rang}.")));
        s.billing.ui.focus_box = Some(format!("{cle}.{id}.l.{rang}.qty"));
        let ligne = match x {
            Suggestion::Activite { id, option, .. } => {
                super::bill_docs::ligne_activite(s, &id, &option)
            }
            Suggestion::Ligne(l) => Some(Line {
                offert: false,
                discount: 0,
                accord: false,
                vat: b::settings(s).charged_rate(),
                ..*l
            }),
        };
        let Some(ligne) = ligne else { return };
        let habit = habiller(s, id);
        self.bill_line_set(
            id,
            rang,
            move |l| {
                let mut v = vec![ligne];
                habit(&mut v);
                if let Some(n) = v.pop() {
                    *l = Line {
                        id: l.id.clone(),
                        qty: if l.qty == 0 { 1000 } else { l.qty },
                        // Un descriptif déjà écrit sur la ligne reste.
                        texte: if l.texte.trim().is_empty() {
                            n.texte
                        } else {
                            std::mem::take(&mut l.texte)
                        },
                        ..n
                    };
                }
            },
            cx,
        );
    }

    /// Le clavier dans les lignes d'une pièce : suggestions, case suivante, ligne neuve.
    pub fn bill_saisie_touche(
        &mut self,
        id: DocId,
        key: &str,
        (i, n): (usize, usize),
        touche: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        let cle = |f: &str| format!("{key}.{id}.l.{i}.{f}");
        let ici = ["desc", "qty", "price", "discount"].into_iter().find(|f| {
            s.billing
                .ui
                .boxes
                .map
                .get(&cle(f))
                .is_some_and(|b| b.input.read(cx).focus_handle(cx).is_focused(window))
        });
        let Some(ici) = ici else { return false };
        let desc = cle("desc");
        if ici == "desc" && s.billing.ui.saisie.as_ref().is_some_and(|x| x.cle == desc) {
            let v = suggestions(s, id, &desc, cx);
            let choix = s.billing.ui.saisie.as_ref().map_or(0, |x| x.choix);
            let poser = |s: &mut Session, choix| {
                s.billing.ui.saisie = Some(Saisie {
                    cle: desc.clone(),
                    choix,
                })
            };
            match touche {
                "escape" => {
                    s.billing.ui.saisie = None;
                    cx.notify();
                    return true;
                }
                "down" if !v.is_empty() => {
                    poser(s, (choix + 1) % v.len());
                    cx.notify();
                    return true;
                }
                "up" if !v.is_empty() => {
                    poser(s, (choix + v.len() - 1) % v.len());
                    cx.notify();
                    return true;
                }
                "enter" if !v.is_empty() => {
                    let x = v[choix.min(v.len() - 1)].clone();
                    self.bill_prendre(id, i, x, cx);
                    return true;
                }
                _ => {}
            }
        }
        if touche != "enter" {
            return false;
        }
        let lignes = b::quote(s, id)
            .map(|q| &q.lines)
            .or_else(|| b::invoice(s, id).map(|f| &f.lines));
        let Some(l) = lignes.and_then(|v| v.get(i)) else {
            return false;
        };
        if matches!(l.kind, LineKind::Section | LineKind::Note) {
            return false;
        }
        let libre = !matches!(l.kind, LineKind::Activity(_));
        let texte = s.billing.ui.text(&cle(ici), cx);
        if ici == "desc" && texte.trim().is_empty() && l.price == 0 {
            // Entrée sur une ligne vide : la saisie est finie.
            s.billing.ui.saisie = None;
            self.bill_line_delete(id, i, cx);
            self.bill_focus(window, cx);
            return true;
        }
        self.bill_commit(&cle(ici), texte, window, cx);
        let Some(s) = self.session() else {
            return true;
        };
        s.billing.ui.saisie = None;
        match ici {
            "desc" => s.billing.ui.focus_box = Some(cle("qty")),
            "qty" if libre => s.billing.ui.focus_box = Some(cle("price")),
            _ if i + 1 == n => self.bill_add_line(id, "text".into(), cx),
            _ => self.bill_focus(window, cx),
        }
        cx.notify();
        true
    }
}
