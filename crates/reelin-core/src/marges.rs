//! Objectif de coût d'un devis et accords de prix (décisions privées L-05, L-07 et L-12).
//!
//! L'objectif de coût d'une ligne : ce qu'on y a précisé ; sinon le coût de l'activité dans le
//! catalogue ; sinon une part du prix avant remise, réglée par dossier du catalogue (75 % pour le
//! travail, 100 % pour les frais et la location). L'envoi du devis fige l'objectif ; il reste
//! corrigeable, chaque correction est datée et signée.
//!
//! Un devis qui dépasse le plafond de remise, ou qui sort de la fourchette d'un prix encadré, ne
//! part qu'avec l'accord d'un responsable. L'accord vaut pour ce qui a été vu : un nouvel écart en
//! demande un autre.

use crate::catalogue::{Catalogue, prix};
use crate::facturation::{Line, LineKind, Quote, QuoteStatus, Rates, pct_fr, section_de};
use crate::ids::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Part du prix visée en coût pour du travail, faute de réglage (en pour cent).
pub const PART_DEFAUT: u32 = 75;
/// Remise accordée sans demander, faute de réglage (points de base).
pub const REMISE_MAX: u32 = 1500;

/// L'objectif de coût d'un devis.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Estimation {
    /// Ligne du devis (son identifiant) → coût visé, en centimes.
    pub couts: BTreeMap<String, i64>,
    /// Les lignes dont le coût a été précisé à la main.
    pub precises: BTreeSet<String>,
    /// Figé à l'envoi du devis.
    pub fige: Option<Timestamp>,
    pub corrections: Vec<Correction>,
}

/// Un objectif corrigé après l'envoi.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Correction {
    pub quand: Timestamp,
    pub qui: String,
    /// Le nom de la ligne à ce moment.
    pub ligne: String,
    pub avant: i64,
    pub apres: i64,
}

/// Un accord donné ou demandé : qui, quand, et les écarts qu'il couvre.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Accord {
    pub qui: String,
    pub quand: Timestamp,
    /// Vrai : donné par un responsable. Faux : demandé.
    pub donne: bool,
    /// Les clés des écarts couverts.
    pub ecarts: BTreeSet<String>,
}

/// D'où vient l'objectif d'une ligne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origine {
    /// Précisé sur le devis.
    Precise,
    /// Le coût de l'activité dans le catalogue.
    Catalogue,
    /// Une part du prix (en pour cent).
    Part(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Objectif {
    /// Rang de la ligne dans le devis.
    pub rang: usize,
    pub cout: i64,
    pub origine: Origine,
}

/// Les lignes à prix qui comptent dans le total (sans les sections en option).
fn lignes_comptees(lignes: &[Line]) -> impl Iterator<Item = (usize, &Line)> {
    lignes.iter().enumerate().filter(|(i, l)| {
        if matches!(l.kind, LineKind::Section | LineKind::Note) {
            return false;
        }
        let mut k = *i;
        while let Some(s) = section_de(lignes, k) {
            if lignes[s].option {
                return false;
            }
            if !lignes[s].sous {
                break;
            }
            k = s;
        }
        true
    })
}

fn avant_remise(l: &Line, prix: i64) -> i64 {
    (i128::from(prix) * i128::from(l.qty) / 1000) as i64
}

/// L'objectif de coût d'une ligne, sans ce qui a été précisé sur le devis.
fn objectif_calcule(l: &Line, section: Option<&str>, c: &Catalogue, r: &Rates) -> (i64, Origine) {
    let part = |p: u32, base: i64| (base * i64::from(p) / 100, Origine::Part(p));
    match &l.kind {
        LineKind::Purchase(_) => part(100, avant_remise(l, l.price)),
        LineKind::Activity(id) => {
            let fiche = c.fiche(id);
            let vendue = r.activity(id);
            let cout = match fiche.and_then(|f| f.option(&l.variante)) {
                Some(o) => o.cout,
                None => fiche.and_then(|f| f.cout),
            };
            let meme_unite = vendue.is_none_or(|a| a.unit == l.unit);
            if let Some(cout) = cout {
                if meme_unite {
                    return (avant_remise(l, cout), Origine::Catalogue);
                }
                // Vendue dans une autre unité : le même rapport entre coût et prix.
                if let Some(p) = vendue.and_then(prix).filter(|p| *p > 0) {
                    return (
                        (i128::from(avant_remise(l, l.price)) * i128::from(cout) / i128::from(p))
                            as i64,
                        Origine::Catalogue,
                    );
                }
            }
            // Un prix encadré se négocie, pas son coût : la part se compte sur le prix de base.
            let base = match (fiche, vendue.and_then(prix)) {
                (Some(f), Some(p)) if f.encadree() && meme_unite => p,
                _ => l.price,
            };
            part(
                c.part_de(fiche.and_then(|f| f.dossier.as_deref())),
                avant_remise(l, base),
            )
        }
        _ => part(c.part_de(section), avant_remise(l, l.price)),
    }
}

/// L'objectif de coût de chaque ligne comptée du devis.
pub fn objectifs(q: &Quote, c: &Catalogue, r: &Rates) -> Vec<Objectif> {
    let q = &*q.en_euros();
    lignes_comptees(&q.lines)
        .map(|(rang, l)| {
            let section = section_de(&q.lines, rang)
                .map(|s| q.lines[s].origine.as_str())
                .filter(|o| !o.is_empty());
            let (calcule, d_ou) = objectif_calcule(l, section, c, r);
            let precise = q.estimation.precises.contains(&l.id);
            Objectif {
                rang,
                cout: q.estimation.couts.get(&l.id).copied().unwrap_or(calcule),
                origine: if precise { Origine::Precise } else { d_ou },
            }
        })
        .collect()
}

/// L'objectif de coût du devis entier.
pub fn objectif(q: &Quote, c: &Catalogue, r: &Rates) -> i64 {
    objectifs(q, c, r).iter().map(|o| o.cout).sum()
}

/// Précise (ou, avec `None`, rend au calcul) l'objectif d'une ligne. Après l'envoi, c'est une
/// correction : elle est notée avec son auteur.
pub fn preciser(
    q: &mut Quote,
    rang: usize,
    cout: Option<i64>,
    c: &Catalogue,
    r: &Rates,
    quand: Timestamp,
    qui: &str,
) {
    let Some(l) = q.lines.get(rang).cloned() else {
        return;
    };
    let lire = |q: &Quote| {
        objectifs(q, c, r)
            .into_iter()
            .find(|o| o.rang == rang)
            .map(|o| o.cout)
    };
    let Some(avant) = lire(q) else { return };
    match cout {
        Some(v) => {
            q.estimation.couts.insert(l.id.clone(), v.max(0));
            q.estimation.precises.insert(l.id.clone());
        }
        None => {
            q.estimation.couts.remove(&l.id);
            q.estimation.precises.remove(&l.id);
            if q.estimation.fige.is_some() {
                let v = lire(q).unwrap_or(avant);
                q.estimation.couts.insert(l.id.clone(), v);
            }
        }
    }
    let apres = lire(q).unwrap_or(avant);
    if q.estimation.fige.is_some() && apres != avant {
        q.estimation.corrections.push(Correction {
            quand,
            qui: qui.to_owned(),
            ligne: l.description,
            avant,
            apres,
        });
    }
}

/// Change l'état d'un devis. L'objectif se fige quand le devis part (envoyé, ou signé
/// directement) ; un retour en brouillon le rend au calcul, sauf ce qui a été précisé.
pub fn changer_etat(
    q: &mut Quote,
    etat: QuoteStatus,
    c: &Catalogue,
    r: &Rates,
    maintenant: Timestamp,
) {
    match etat {
        QuoteStatus::Sent | QuoteStatus::Signed if q.estimation.fige.is_none() => {
            let v = objectifs(q, c, r);
            for o in v {
                q.estimation
                    .couts
                    .insert(q.lines[o.rang].id.clone(), o.cout);
            }
            q.estimation.fige = Some(maintenant);
        }
        QuoteStatus::Draft if q.estimation.fige.is_some() => {
            q.estimation.fige = None;
            let e = &mut q.estimation;
            e.couts.retain(|k, _| e.precises.contains(k));
        }
        _ => {}
    }
    q.status = etat;
    if etat != QuoteStatus::Refused {
        q.motif.clear();
    }
    q.signed = (etat == QuoteStatus::Signed).then(|| maintenant.div_euclid(86_400));
    if etat == QuoteStatus::Sent && q.sent.is_none() {
        q.sent = Some(maintenant);
    }
}

/// Une remise ou un prix qui demande l'accord d'un responsable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ecart {
    /// Ce que l'accord retient : change si la valeur change.
    pub cle: String,
    pub texte: String,
}

/// Les écarts d'un devis avec les règles du catalogue.
pub fn ecarts(q: &Quote, c: &Catalogue, r: &Rates) -> Vec<Ecart> {
    let q = &*q.en_euros();
    let max = c.remise_max();
    let mut out = vec![];
    let mut trop = |cle: String, ou: String, bp: u32| {
        if bp > max {
            out.push(Ecart {
                cle: format!("{cle}:{bp}"),
                texte: format!(
                    "{ou} : remise de {}, au-delà de {}",
                    pct_fr(bp),
                    pct_fr(max)
                ),
            });
        }
    };
    trop("devis".into(), "Devis".into(), q.remise);
    for l in q.lines.iter().filter(|l| l.kind != LineKind::Note) {
        trop(l.id.clone(), l.description.clone(), l.discount);
    }
    // Des remises permises une à une peuvent dépasser le plafond ensemble (lignes offertes
    // comprises).
    if out.is_empty() {
        let brut: i64 = lignes_comptees(&q.lines)
            .map(|(_, l)| avant_remise(l, l.price))
            .sum();
        let net = q.totals().excl;
        if brut > 0 && net < brut {
            let bp = ((i128::from(brut - net) * 10_000) / i128::from(brut)) as u32;
            if bp > max {
                let pct = (bp + 50) / 100 * 100;
                out.push(Ecart {
                    cle: format!("cumul:{bp}"),
                    texte: format!(
                        "Remises et lignes offertes : {} en tout, au-delà de {}",
                        pct_fr(pct),
                        pct_fr(max)
                    ),
                });
            }
        }
    }
    for l in &q.lines {
        let LineKind::Activity(id) = &l.kind else {
            continue;
        };
        // Un prix d'accord-cadre est déjà convenu.
        let Some(f) = c.fiche(id).filter(|f| f.encadree() && !l.accord) else {
            continue;
        };
        if r.activity(id).is_some_and(|a| a.unit != l.unit) {
            continue;
        }
        let hors = match (f.plancher, f.plafond) {
            (Some(p), _) if l.price < p => Some(("sous le plancher", p)),
            (_, Some(p)) if l.price > p => Some(("au-dessus du plafond", p)),
            _ => None,
        };
        if let Some((ou, borne)) = hors {
            out.push(Ecart {
                cle: format!("{}:prix:{}", l.id, l.price),
                texte: format!(
                    "{} : {} {ou} de {}",
                    l.description,
                    crate::money::euros(l.price),
                    crate::money::euros(borne)
                ),
            });
        }
    }
    out
}

/// Les écarts qui attendent encore un accord.
pub fn a_accorder(q: &Quote, c: &Catalogue, r: &Rates) -> Vec<Ecart> {
    let mut v = ecarts(q, c, r);
    if let Some(a) = q.accord.as_ref().filter(|a| a.donne) {
        v.retain(|e| !a.ecarts.contains(&e.cle));
    }
    v
}

/// Demande ou donne l'accord pour tous les écarts du moment.
pub fn accorder(q: &mut Quote, c: &Catalogue, r: &Rates, donne: bool, qui: &str, quand: Timestamp) {
    q.accord = Some(Accord {
        qui: qui.to_owned(),
        quand,
        donne,
        ecarts: ecarts(q, c, r).into_iter().map(|e| e.cle).collect(),
    });
}

/// Le devis attend-il la réponse d'un responsable ?
pub fn en_attente(q: &Quote, c: &Catalogue, r: &Rates) -> bool {
    q.status == QuoteStatus::Draft
        && q.accord.as_ref().is_some_and(|a| !a.donne)
        && !a_accorder(q, c, r).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::{DossierCat, Fiche, OptionPrix};
    use crate::facturation::{Activity, Unit};

    fn catalogue() -> (Catalogue, Rates) {
        let act = |id: &str, prix: i64| Activity {
            id: id.into(),
            name: id.into(),
            unit: Unit::Day,
            day: Some(prix),
            ..Default::default()
        };
        let dossier = |id: &str, nom: &str| DossierCat {
            id: id.into(),
            nom: nom.into(),
            ..Default::default()
        };
        let fiche = |id: &str, d: &str| Fiche {
            id: id.into(),
            dossier: Some(d.into()),
            ..Default::default()
        };
        (
            Catalogue {
                dossiers: vec![
                    dossier("trn", "Tournage"),
                    dossier("frais", "Frais refacturés"),
                ],
                fiches: vec![
                    fiche("cadreur", "trn"),
                    Fiche {
                        cout: Some(75_000),
                        ..fiche("chefop", "trn")
                    },
                    Fiche {
                        plancher: Some(80_000),
                        plafond: Some(120_000),
                        ..fiche("real", "trn")
                    },
                    Fiche {
                        options: vec![
                            OptionPrix {
                                nom: "Paris".into(),
                                prix: 2_500,
                                cout: None,
                            },
                            OptionPrix {
                                nom: "Province".into(),
                                prix: 2_000,
                                cout: Some(1_500),
                            },
                        ],
                        ..fiche("repas", "frais")
                    },
                ],
                ..Default::default()
            },
            Rates {
                activities: vec![
                    act("cadreur", 40_000),
                    act("chefop", 90_000),
                    act("real", 100_000),
                    act("repas", 2_500),
                ],
                ..Default::default()
            },
        )
    }

    fn ligne(id: &str, a: &str, jours: i64, prix: i64) -> Line {
        Line {
            id: id.into(),
            kind: LineKind::Activity(a.into()),
            description: a.into(),
            unit: Unit::Day,
            qty: jours * 1000,
            price: prix,
            ..Default::default()
        }
    }

    #[test]
    fn objectif_estime_puis_precise() {
        let (c, r) = catalogue();
        let mut q = Quote {
            lines: vec![
                ligne("1", "cadreur", 2, 40_000),
                ligne("2", "chefop", 1, 90_000),
                ligne("3", "real", 1, 110_000),
                ligne("4", "repas", 2, 2_500),
                Line {
                    variante: "Province".into(),
                    ..ligne("5", "repas", 1, 2_000)
                },
                Line {
                    discount: 1000,
                    ..ligne("6", "cadreur", 1, 40_000)
                },
            ],
            ..Default::default()
        };
        let v: Vec<(i64, Origine)> = objectifs(&q, &c, &r)
            .into_iter()
            .map(|o| (o.cout, o.origine))
            .collect();
        assert_eq!(
            v,
            [
                (60_000, Origine::Part(75)),
                (75_000, Origine::Catalogue),
                (75_000, Origine::Part(75)), // sur le prix de base, pas sur le prix négocié
                (5_000, Origine::Part(100)),
                (1_500, Origine::Catalogue),
                (30_000, Origine::Part(75)), // avant remise
            ]
        );
        preciser(&mut q, 0, Some(50_000), &c, &r, 10, "Camille");
        assert_eq!(objectifs(&q, &c, &r)[0].origine, Origine::Precise);
        assert!(
            q.estimation.corrections.is_empty(),
            "brouillon : rien à noter"
        );
        preciser(&mut q, 0, None, &c, &r, 11, "Camille");
        assert_eq!(objectifs(&q, &c, &r)[0].cout, 60_000);
        assert_eq!(q.estimation, Estimation::default());
    }

    #[test]
    fn fige_a_l_envoi_corrigeable_ensuite() {
        let (mut c, r) = catalogue();
        let mut q = Quote {
            lines: vec![
                ligne("1", "cadreur", 1, 40_000),
                ligne("2", "chefop", 1, 90_000),
            ],
            ..Default::default()
        };
        preciser(&mut q, 1, Some(70_000), &c, &r, 1, "Camille");
        changer_etat(&mut q, QuoteStatus::Sent, &c, &r, 86_400);
        assert_eq!((q.sent, q.estimation.fige), (Some(86_400), Some(86_400)));
        // Le catalogue change : l'objectif du devis envoyé ne bouge pas.
        c.part_defaut = Some(50);
        assert_eq!(objectif(&q, &c, &r), 100_000);
        preciser(&mut q, 0, Some(35_000), &c, &r, 2, "Camille");
        assert_eq!(objectif(&q, &c, &r), 105_000);
        let k = &q.estimation.corrections;
        assert_eq!((k.len(), k[0].avant, k[0].apres), (1, 30_000, 35_000));
        assert_eq!(k[0].qui, "Camille");
        changer_etat(&mut q, QuoteStatus::Signed, &c, &r, 2 * 86_400);
        assert_eq!((q.signed, q.estimation.fige), (Some(2), Some(86_400)));
        // Retour en brouillon : ce qui a été précisé reste.
        changer_etat(&mut q, QuoteStatus::Draft, &c, &r, 3 * 86_400);
        assert_eq!(q.estimation.fige, None);
        assert_eq!(objectif(&q, &c, &r), 105_000);
        assert_eq!(q.estimation.couts.len(), 2);
    }

    #[test]
    fn sections_en_option_hors_objectif() {
        let (c, r) = catalogue();
        let section = |id: &str, option, sous| Line {
            id: id.into(),
            kind: LineKind::Section,
            option,
            sous,
            ..Default::default()
        };
        let q = Quote {
            lines: vec![
                section("s1", true, false),
                section("s2", false, true),
                ligne("1", "cadreur", 1, 40_000),
                section("s3", false, false),
                ligne("2", "cadreur", 1, 40_000),
            ],
            ..Default::default()
        };
        assert_eq!(objectif(&q, &c, &r), 30_000);
    }

    #[test]
    fn remises_et_prix_hors_cadre() {
        let (c, r) = catalogue();
        let mut q = Quote {
            lines: vec![
                ligne("1", "real", 1, 100_000),
                ligne("2", "cadreur", 1, 40_000),
            ],
            remise: 1500,
            ..Default::default()
        };
        assert!(ecarts(&q, &c, &r).is_empty(), "15 % : permis");
        q.remise = 1600;
        assert_eq!(ecarts(&q, &c, &r).len(), 1);
        accorder(&mut q, &c, &r, false, "Camille", 1);
        assert!(en_attente(&q, &c, &r));
        accorder(&mut q, &c, &r, true, "Une responsable", 2);
        assert!(a_accorder(&q, &c, &r).is_empty());
        // Une remise plus forte que celle accordée redemande un accord.
        q.remise = 2000;
        assert_eq!(a_accorder(&q, &c, &r).len(), 1);
        // Le même plafond pour la section, la ligne et l'ensemble.
        q.remise = 1000;
        q.lines[0].discount = 1000;
        q.lines[1].discount = 1000;
        assert!(ecarts(&q, &c, &r)[0].texte.contains("en tout"));
        // Prix encadré.
        q.remise = 0;
        q.lines[0].discount = 0;
        q.lines[1].discount = 0;
        q.lines[0].price = 120_000;
        assert!(ecarts(&q, &c, &r).is_empty());
        q.lines[0].price = 79_999;
        let e = ecarts(&q, &c, &r);
        assert!(e[0].texte.contains("plancher"), "{}", e[0].texte);
    }
}
