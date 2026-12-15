//! Reelin : le catalogue des activités (D-43, navigation B de D-44, maquettes du 13/12/2026).
//!
//! Les activités elles-mêmes restent celles de la facturation (`Rates`, sorte `brates`) : un devis
//! copie leur prix et garde leur identifiant. Ce que la facturation n'a pas (dossiers, code, coût,
//! texte du devis, marques, archivage, historique des prix) est rangé à côté, dans une fiche par
//! espace de facturation : sorte `r.catalog`, clé `main`, annulable par Ctrl+Z comme le reste.

use crate::app::Session;
use crate::billing as b;
use crate::billing::VersCleis;
use cleis_core::SpaceId;
use reelin_core::facturation::{Activity, Rates, Unit};

type Timestamp = i64;
use serde::{Deserialize, Serialize};

/// Le choix « Archivées » de la colonne du catalogue.
pub const ARCHIVES: &str = "__archives";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Catalogue {
    pub space: SpaceId,
    pub updated: Timestamp,
    pub dossiers: Vec<DossierCat>,
    pub fiches: Vec<Fiche>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DossierCat {
    pub id: String,
    pub nom: String,
    /// Dossier parent (un seul niveau de sous-dossiers dans l'interface).
    pub parent: Option<String>,
}

/// Ce que Reelin ajoute à une activité (même identifiant).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fiche {
    pub id: String,
    pub code: String,
    pub dossier: Option<String>,
    /// Coût de revient par unité vendue (centimes).
    pub cout: Option<i64>,
    /// Texte repris sous la ligne dans un devis.
    pub texte: String,
    /// En anglais, pour un devis en anglais ; vides : le français est repris (14/12/2026).
    pub nom_en: String,
    pub texte_en: String,
    /// Marques qui la proposent (noms) ; vide : toutes.
    pub marques: Vec<String>,
    pub archivee: bool,
    pub historique: Vec<Prix>,
}

/// Un changement de prix : qui, quand, avant, après (prix de l'unité vendue).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prix {
    pub quand: Timestamp,
    pub qui: String,
    pub avant: Option<i64>,
    pub apres: Option<i64>,
}

impl Catalogue {
    pub fn fiche(&self, id: &str) -> Option<&Fiche> {
        self.fiches.iter().find(|f| f.id == id)
    }
    /// La fiche d'une activité, créée vide au besoin.
    pub fn fiche_mut(&mut self, id: &str) -> &mut Fiche {
        if let Some(i) = self.fiches.iter().position(|f| f.id == id) {
            return &mut self.fiches[i];
        }
        self.fiches.push(Fiche {
            id: id.to_owned(),
            ..Default::default()
        });
        self.fiches.last_mut().expect("fiche")
    }
    pub fn dossier(&self, id: &str) -> Option<&DossierCat> {
        self.dossiers.iter().find(|d| d.id == id)
    }
    /// Le dossier et ses sous-dossiers.
    pub fn sous_arbre(&self, id: &str) -> Vec<String> {
        let mut v = vec![id.to_owned()];
        v.extend(
            self.dossiers
                .iter()
                .filter(|d| d.parent.as_deref() == Some(id))
                .map(|d| d.id.clone()),
        );
        v
    }
    /// « Tournage › Équipe ».
    pub fn chemin(&self, id: Option<&str>) -> String {
        let Some(d) = id.and_then(|i| self.dossier(i)) else {
            return String::new();
        };
        match d.parent.as_deref().and_then(|p| self.dossier(p)) {
            Some(p) => format!("{} › {}", p.nom, d.nom),
            None => d.nom.clone(),
        }
    }
    /// Les dossiers du premier niveau, puis chacun suivi de ses sous-dossiers, dans l'ordre.
    pub fn arbre(&self) -> Vec<(&DossierCat, bool)> {
        let mut v = vec![];
        for d in self.dossiers.iter().filter(|d| d.parent.is_none()) {
            v.push((d, false));
            for c in self
                .dossiers
                .iter()
                .filter(|c| c.parent.as_deref() == Some(&d.id))
            {
                v.push((c, true));
            }
        }
        v
    }
    pub fn archivee(&self, id: &str) -> bool {
        self.fiche(id).is_some_and(|f| f.archivee)
    }
}

/// Le catalogue de l'organisation montrée (vide s'il n'existe pas encore).
pub fn catalogue(s: &Session) -> Catalogue {
    let sp = b::space(s);
    s.billing
        .catalogue
        .iter()
        .find(|c| Some(c.space) == sp)
        .cloned()
        .unwrap_or_else(|| Catalogue {
            space: sp.unwrap_or_default(),
            ..Default::default()
        })
}

/// Le prix de l'unité vendue (ce que montre la liste).
pub fn prix(a: &Activity) -> Option<i64> {
    match a.unit {
        Unit::Day => a.day,
        Unit::Hour => a.hour,
        Unit::Flat => a.flat.or(a.day),
    }
}

/// Marge sur le prix, en pour cent.
pub fn marge(prix: Option<i64>, cout: Option<i64>) -> Option<i64> {
    match (prix, cout) {
        (Some(p), Some(c)) if p > 0 => Some((p - c) * 100 / p),
        _ => None,
    }
}

/// Le nom de la personne connectée, pour l'historique des prix.
pub fn qui(s: &Session) -> String {
    b::me(s).map(|m| b::member(s, m).0).unwrap_or_default()
}

/// Les activités montrées pour un choix de la colonne (`None` : toutes, sauf archivées),
/// filtrées par la recherche (nom, code, texte).
pub fn montrees<'a>(
    r: &'a Rates,
    c: &Catalogue,
    choix: Option<&str>,
    q: &str,
) -> Vec<&'a Activity> {
    let dans = choix.filter(|c| *c != ARCHIVES).map(|d| c.sous_arbre(d));
    r.activities
        .iter()
        .filter(|a| {
            let f = c.fiche(&a.id);
            let arch = f.is_some_and(|f| f.archivee);
            if choix == Some(ARCHIVES) {
                return arch;
            }
            if arch {
                return false;
            }
            if let Some(d) = &dans {
                match f.and_then(|f| f.dossier.as_ref()) {
                    Some(x) if d.contains(x) => {}
                    _ => return false,
                }
            }
            q.is_empty() || {
                let mut h = cleis_core::text::fold(&a.name);
                if let Some(f) = f {
                    h.push(' ');
                    h.push_str(&cleis_core::text::fold(&f.code));
                    h.push(' ');
                    h.push_str(&cleis_core::text::fold(&f.texte));
                }
                h.contains(q)
            }
        })
        .collect()
}

/// Nombre d'activités non archivées d'un dossier et de ses sous-dossiers.
/// L'activité est-elle employée par une pièce (devis, facture, achat) ou une personne ?
pub fn utilisee(s: &Session, id: &str) -> bool {
    use reelin_core::facturation::LineKind;
    let dans =
        |l: &reelin_core::facturation::Line| matches!(&l.kind, LineKind::Activity(a) if a == id);
    b::quotes(s).iter().any(|q| q.lines.iter().any(dans))
        || b::invoices(s).iter().any(|i| i.lines.iter().any(dans))
        || b::purchases(s)
            .iter()
            .any(|p| p.activity.as_deref() == Some(id))
        || b::costs(s).is_some_and(|c| {
            c.people
                .iter()
                .any(|p| p.activities.iter().any(|a| a == id))
        })
}

/// Les devis encore ouverts (brouillon ou envoyés) qui contiennent l'activité : ils gardent
/// le prix du jour où la ligne a été ajoutée.
pub fn devis_en_cours(s: &Session, id: &str) -> usize {
    use reelin_core::facturation::{LineKind, QuoteStatus};
    b::quotes(s)
        .into_iter()
        .filter(|q| matches!(q.status, QuoteStatus::Draft | QuoteStatus::Sent))
        .filter(|q| {
            q.lines
                .iter()
                .any(|l| matches!(&l.kind, LineKind::Activity(a) if a == id))
        })
        .count()
}

pub fn compte(r: &Rates, c: &Catalogue, dossier: &str) -> usize {
    let d = c.sous_arbre(dossier);
    r.activities
        .iter()
        .filter(|a| {
            c.fiche(&a.id)
                .is_some_and(|f| !f.archivee && f.dossier.as_ref().is_some_and(|x| d.contains(x)))
        })
        .count()
}

/// Un prix changé dans le catalogue : l'activité et son historique, en un seul Ctrl+Z.
pub fn changer_prix(
    s: &mut Session,
    id: &str,
    unite: Option<Unit>,
    v: Option<i64>,
) -> Result<(), String> {
    let mut r = b::rates(s);
    let Some(a) = r.activities.iter_mut().find(|a| a.id == id) else {
        return Ok(());
    };
    let avant = prix(a);
    let u = unite.unwrap_or(a.unit);
    match u {
        Unit::Day => a.day = v,
        Unit::Hour => a.hour = v,
        Unit::Flat => a.flat = v,
    }
    let apres = prix(a);
    let nom = a.name.clone();
    if avant == apres {
        return b::save(s, r, &nom);
    }
    let mut c = catalogue(s);
    let qui = qui(s);
    c.fiche_mut(id).historique.insert(
        0,
        Prix {
            quand: cleis_core::now(),
            qui,
            avant,
            apres,
        },
    );
    b::save_all(
        s,
        |s, ws| {
            ws.push(b::was::<Rates>(s, "main", r.space.c()));
            b::write(s, r)?;
            ws.push(b::was::<Catalogue>(s, "main", c.space));
            b::write(s, c)
        },
        &nom,
    )
}

/// Hausse ou baisse des prix d'une sélection, en pour cent (arrondi à l'euro).
pub fn ajuster(s: &mut Session, ids: &[String], pct: i64) -> Result<(), String> {
    let mut r = b::rates(s);
    let mut c = catalogue(s);
    let qui = qui(s);
    let now = cleis_core::now();
    for a in r.activities.iter_mut().filter(|a| ids.contains(&a.id)) {
        let avant = prix(a);
        let f = |x: Option<i64>| {
            x.map(|p| ((p * (100 + pct)) as f64 / 100. / 100.).round() as i64 * 100)
        };
        a.day = f(a.day);
        a.hour = f(a.hour);
        a.flat = f(a.flat);
        let apres = prix(a);
        if avant != apres {
            c.fiche_mut(&a.id).historique.insert(
                0,
                Prix {
                    quand: now,
                    qui: qui.clone(),
                    avant,
                    apres,
                },
            );
        }
    }
    let what = format!("{} activités", ids.len());
    b::save_all(
        s,
        |s, ws| {
            ws.push(b::was::<Rates>(s, "main", r.space.c()));
            b::write(s, r)?;
            ws.push(b::was::<Catalogue>(s, "main", c.space));
            b::write(s, c)
        },
        &what,
    )
}

/// Enregistre le catalogue (un pas de Ctrl+Z).
pub fn enregistrer(s: &mut Session, c: Catalogue, what: &str) -> Result<(), String> {
    b::save(s, c, what)
}

/// Un champ du catalogue changé dans sa case (`cat.<id>.<champ>`, `catd.<id>.nom`).
pub fn commit(s: &mut Session, id: &str, champ: &str, v: &str) -> Result<(), String> {
    let v = v.trim();
    match champ {
        "prix" | "day" | "hour" | "flat" => {
            let u = match champ {
                "day" => Some(Unit::Day),
                "hour" => Some(Unit::Hour),
                "flat" => Some(Unit::Flat),
                _ => None,
            };
            let p = if v.is_empty() {
                None
            } else {
                Some(b::parse_cents(v).ok_or_else(|| format!("Montant illisible : {v}"))?)
            };
            changer_prix(s, id, u, p)
        }
        "nom" | "section" => {
            let mut r = b::rates(s);
            let Some(a) = r.activities.iter_mut().find(|a| a.id == id) else {
                return Ok(());
            };
            if champ == "nom" {
                if v.is_empty() {
                    return Ok(());
                }
                a.name = v.to_owned();
            } else {
                a.section = v.to_owned();
            }
            let n = a.name.clone();
            b::save(s, r, &n)
        }
        "code" | "texte" | "cout" | "nom_en" | "texte_en" => {
            let mut c = catalogue(s);
            let f = c.fiche_mut(id);
            match champ {
                "code" => f.code = v.to_owned(),
                "texte" => f.texte = v.to_owned(),
                "nom_en" => f.nom_en = v.to_owned(),
                "texte_en" => f.texte_en = v.to_owned(),
                _ => {
                    f.cout = if v.is_empty() {
                        None
                    } else {
                        Some(b::parse_cents(v).ok_or_else(|| format!("Montant illisible : {v}"))?)
                    }
                }
            }
            enregistrer(s, c, "Catalogue")
        }
        _ => Ok(()),
    }
}

/// Le nom d'un dossier changé dans sa case.
pub fn commit_dossier(s: &mut Session, id: &str, v: &str) -> Result<(), String> {
    let v = v.trim();
    if v.is_empty() {
        return Ok(());
    }
    let mut c = catalogue(s);
    let Some(d) = c.dossiers.iter_mut().find(|d| d.id == id) else {
        return Ok(());
    };
    d.nom = v.to_owned();
    enregistrer(s, c, v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(id: &str, unit: Unit, day: i64) -> Activity {
        Activity {
            id: id.into(),
            name: id.into(),
            unit,
            day: Some(day),
            ..Default::default()
        }
    }

    #[test]
    fn arbre_filtre_et_archives() {
        let r = Rates {
            activities: vec![
                act("a", Unit::Day, 95000),
                act("b", Unit::Day, 75000),
                act("c", Unit::Day, 1),
            ],
            ..Default::default()
        };
        let mut c = Catalogue::default();
        c.dossiers = vec![
            DossierCat {
                id: "t".into(),
                nom: "Tournage".into(),
                parent: None,
            },
            DossierCat {
                id: "e".into(),
                nom: "Équipe".into(),
                parent: Some("t".into()),
            },
        ];
        c.fiche_mut("a").dossier = Some("e".into());
        c.fiche_mut("a").code = "TRN-001".into();
        c.fiche_mut("b").dossier = Some("t".into());
        c.fiche_mut("c").archivee = true;
        assert_eq!(c.chemin(Some("e")), "Tournage › Équipe");
        assert_eq!(c.arbre().len(), 2);
        let ids = |v: Vec<&Activity>| v.into_iter().map(|a| a.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(montrees(&r, &c, None, "")), ["a", "b"]);
        assert_eq!(ids(montrees(&r, &c, Some("t"), "")), ["a", "b"]);
        assert_eq!(ids(montrees(&r, &c, Some("e"), "")), ["a"]);
        assert_eq!(ids(montrees(&r, &c, Some(ARCHIVES), "")), ["c"]);
        assert_eq!(ids(montrees(&r, &c, None, "trn")), ["a"]);
        assert_eq!(compte(&r, &c, "t"), 2);
        assert_eq!(marge(Some(95000), Some(52000)), Some(45));
    }
}

/// Le catalogue fictif du jeu d'essai : les activités d'exemple de la facturation, complétées,
/// rangées en dossiers, avec codes, coûts et marques.
pub fn demo(mut r: Rates) -> (Rates, Catalogue) {
    let sp = r.space;
    let dossiers: [(&str, &str, Option<&str>); 11] = [
        ("conseil", "Conseil et stratégie", None),
        ("crea", "Création graphique", None),
        ("trn", "Tournage", None),
        ("trn-eq", "Équipe", Some("trn")),
        ("trn-mat", "Matériel", Some("trn")),
        ("trn-lieux", "Lieux et décors", Some("trn")),
        ("post", "Post-production", None),
        ("motion", "Motion et 3D", None),
        ("print", "Print et fabrication", None),
        ("evt", "Événementiel", None),
        ("frais", "Frais refacturés", None),
    ];
    let mut c = Catalogue {
        space: sp.c(),
        dossiers: dossiers
            .iter()
            .map(|(id, nom, p)| DossierCat {
                id: (*id).into(),
                nom: (*nom).into(),
                parent: p.map(Into::into),
            })
            .collect(),
        ..Default::default()
    };
    // (id, nom, icône, unité, prix, coût, section, dossier, code, marques)
    #[allow(clippy::type_complexity)]
    let nouvelles: [(&str, &str, &str, Unit, i64, i64, &str, &str, &str, &[&str]); 18] = [
        (
            "real",
            "Réalisation",
            "camera",
            Unit::Day,
            95_000,
            52_000,
            "Tournage",
            "trn-eq",
            "TRN-001",
            &["Superficiel", "Alunites"],
        ),
        (
            "chefop",
            "Chef opérateur",
            "camera",
            Unit::Day,
            75_000,
            45_000,
            "Tournage",
            "trn-eq",
            "TRN-002",
            &["Superficiel"],
        ),
        (
            "son",
            "Ingénieur du son",
            "headphones",
            Unit::Day,
            52_000,
            31_000,
            "Tournage",
            "trn-eq",
            "TRN-004",
            &["Superficiel"],
        ),
        (
            "camkit",
            "Caméra cinéma, kit complet",
            "camera",
            Unit::Day,
            65_000,
            30_000,
            "Tournage",
            "trn-mat",
            "TRN-010",
            &["Superficiel"],
        ),
        (
            "lumiere",
            "Kit lumière",
            "bulb",
            Unit::Day,
            28_000,
            12_000,
            "Tournage",
            "trn-mat",
            "TRN-011",
            &["Superficiel", "Cadence"],
        ),
        (
            "drone",
            "Drone avec pilote",
            "camera",
            Unit::Flat,
            120_000,
            80_000,
            "Tournage",
            "trn-mat",
            "TRN-012",
            &["Superficiel"],
        ),
        (
            "studio",
            "Studio fond blanc",
            "home",
            Unit::Day,
            90_000,
            60_000,
            "Tournage",
            "trn-lieux",
            "TRN-020",
            &["Superficiel", "Cadence"],
        ),
        (
            "reperage",
            "Repérages",
            "map",
            Unit::Hour,
            6_500,
            3_500,
            "Préparation",
            "trn-lieux",
            "TRN-021",
            &["Superficiel", "Alunites"],
        ),
        (
            "strat",
            "Atelier de stratégie de marque",
            "target",
            Unit::Flat,
            240_000,
            90_000,
            "Conseil",
            "conseil",
            "CON-001",
            &["espècehumaine", "Alunites"],
        ),
        (
            "audit",
            "Audit de communication",
            "search",
            Unit::Flat,
            180_000,
            70_000,
            "Conseil",
            "conseil",
            "CON-002",
            &["Alunites"],
        ),
        (
            "da",
            "Direction artistique",
            "palette",
            Unit::Day,
            85_000,
            45_000,
            "Création",
            "crea",
            "CRE-001",
            &["espècehumaine", "Alunites"],
        ),
        (
            "graph",
            "Graphisme",
            "pen",
            Unit::Day,
            55_000,
            30_000,
            "Création",
            "crea",
            "CRE-002",
            &["espècehumaine", "Alunites"],
        ),
        (
            "logo",
            "Création de logo",
            "star",
            Unit::Flat,
            350_000,
            150_000,
            "Création",
            "crea",
            "CRE-010",
            &["espècehumaine"],
        ),
        (
            "modele3d",
            "Modélisation 3D",
            "cube",
            Unit::Day,
            70_000,
            40_000,
            "Motion et 3D",
            "motion",
            "MOT-010",
            &["Cadence", "Superficiel"],
        ),
        (
            "bache",
            "Bâche imprimée, 3 × 2 m",
            "printer",
            Unit::Flat,
            42_000,
            24_000,
            "Fabrication",
            "print",
            "PRT-001",
            &["Alunites"],
        ),
        (
            "stand",
            "Conception de stand",
            "box",
            Unit::Flat,
            450_000,
            200_000,
            "Événementiel",
            "evt",
            "EVT-001",
            &["Alunites"],
        ),
        (
            "accueil",
            "Hôte ou hôtesse d'accueil",
            "user",
            Unit::Day,
            32_000,
            22_000,
            "Événementiel",
            "evt",
            "EVT-010",
            &["Alunites"],
        ),
        (
            "depl",
            "Forfait déplacement, Île-de-France",
            "car",
            Unit::Flat,
            15_000,
            15_000,
            "Frais",
            "frais",
            "FRA-001",
            &[],
        ),
    ];
    for (id, nom, ico, u, p, cout, section, dossier, code, marques) in nouvelles {
        r.activities.push(Activity {
            id: id.into(),
            name: nom.into(),
            icon: Some(ico.into()),
            unit: u,
            day: (u != Unit::Hour).then_some(p),
            hour: (u == Unit::Hour).then_some(p),
            flat: (u == Unit::Flat).then_some(p),
            section: section.into(),
        });
        let f = c.fiche_mut(id);
        f.code = code.into();
        f.dossier = Some(dossier.into());
        f.cout = Some(cout);
        f.marques = marques.iter().map(|m| (*m).into()).collect();
    }
    // Les activités d'exemple de la facturation.
    for (id, dossier, code, cout, marques) in [
        (
            "cam",
            "trn-eq",
            "TRN-003",
            33_000,
            &["Superficiel", "Cadence"][..],
        ),
        (
            "edit",
            "post",
            "POST-001",
            30_000,
            &["Superficiel", "Cadence"][..],
        ),
        ("grade", "post", "POST-014", 35_000, &["Superficiel"][..]),
        ("sound", "post", "POST-020", 5_000, &["Superficiel"][..]),
        (
            "motion",
            "motion",
            "MOT-001",
            35_000,
            &["Cadence", "Superficiel"][..],
        ),
        ("pm", "conseil", "CON-010", 38_000, &[][..]),
        ("cuts", "post", "POST-030", 20_000, &["Cadence"][..]),
    ] {
        let f = c.fiche_mut(id);
        f.code = code.into();
        f.dossier = Some(dossier.into());
        f.cout = Some(cout);
        f.marques = marques.iter().map(|m| (*m).into()).collect();
    }
    // Un prix déjà changé, pour l'historique ; une activité archivée.
    let jour = 86_400;
    let maintenant = cleis_core::now();
    c.fiche_mut("real").historique = vec![
        Prix {
            quand: maintenant - 2 * jour,
            qui: "Alex".into(),
            avant: Some(90_000),
            apres: Some(95_000),
        },
        Prix {
            quand: maintenant - 340 * jour,
            qui: "Camille".into(),
            avant: Some(85_000),
            apres: Some(90_000),
        },
    ];
    r.activities.push(Activity {
        id: "pellicule".into(),
        name: "Tournage en pellicule 16 mm".into(),
        icon: Some("film".into()),
        unit: Unit::Day,
        day: Some(140_000),
        section: "Tournage".into(),
        ..Default::default()
    });
    let f = c.fiche_mut("pellicule");
    f.code = "TRN-090".into();
    f.dossier = Some("trn-mat".into());
    f.archivee = true;
    (r, c)
}
