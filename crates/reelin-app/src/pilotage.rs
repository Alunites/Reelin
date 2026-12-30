//! Pilotage (D-40, D-41), côté app : les calculs sont dans `reelin_core::pilotage` (D-57). Ici,
//! ce que la personne connectée peut voir est donné au moteur.

use reelin_core::Base;
use reelin_socle::app::Session;
use reelin_socle::billing as b;
use reelin_socle::billing::VersReelin;

pub use reelin_core::pilotage::*;

/// Les chiffres d'un exercice, anciens dossiers compris.
pub fn calculer(
    s: &Session,
    base: &Base,
    aujourdhui: i64,
    annees: Annees,
    filtre: &Filtre,
) -> Chiffres {
    let anciens = reelin_socle::anciens::resumes(s);
    let dossiers = b::projects(s)
        .into_iter()
        .map(|pr| DossierChiffre {
            page: pr.page.r(),
            client: b::contact_name(s, pr.client),
            responsable: b::lead_of(s, &pr)
                .map(|m| b::member(s, m).0)
                .unwrap_or_default(),
            echeance: pr.due,
            chiffres: b::figures_of(s, pr.page),
            voit_marge: b::sees_margin(s, pr.page),
        })
        .collect();
    let e = Entrees {
        factures: b::invoices(s),
        devis: b::quotes(s),
        achats: b::purchases(s),
        dossiers,
        base,
        anciens: &anciens,
        couts_anciens: reelin_socle::anciens::voit_couts(s),
        catalogue: reelin_socle::catalogue::catalogue(s),
    };
    reelin_core::pilotage::calculer(&e, aujourdhui, annees, filtre)
}

/// Objectifs fictifs de l'exercice en cours, pour le jeu d'essai.
pub fn objectifs_fictifs(b: &mut Base, maintenant: i64) {
    let ex = Exercice::de(
        reelin_socle::screens::commun::today(),
        b.reglages.debut_exercice,
    );
    let mut r = b.reglages.clone();
    for (q, e) in [(1, 3_000_000), (2, 4_500_000), (3, 3_500_000)] {
        r.objectifs.insert(ex.cle(q), e);
        r.objectifs_marge.insert(ex.cle(q), 6_000);
    }
    b.enregistrer_reglages(r, maintenant);
}

/// Ce que l'écran montre, et que les exports reprennent.
pub struct Page {
    pub titre: &'static str,
    pub sous: String,
    pub tuiles: Vec<Tuile>,
    pub colonnes: Vec<Colonne>,
    pub objectifs: Vec<LigneObjectif>,
    pub groupes: Vec<LigneGroupe>,
    /// Les colonnes de ce tableau qui ont un sens : une activité n'a que du facturé.
    pub colonnes_groupes: usize,
    /// L'exercice comparé, s'il y en a un.
    pub compare: Option<String>,
    /// Le contrôle comptable : un mois par ligne, puis le total.
    pub controle: Vec<(String, reelin_core::anciens::Sommes)>,
}

pub enum Etat {
    Neutre,
    Bien,
    Sous,
}

pub struct Tuile {
    pub nom: &'static str,
    pub valeur: String,
    pub sous: String,
    pub aide: &'static str,
    pub etat: Etat,
}

/// Une colonne du graphique : un quadrimestre ou un mois.
pub struct Colonne {
    pub nom: String,
    pub mois: (usize, usize),
    pub g: Groupe,
    pub n1: Option<i64>,
    pub objectif: Option<i64>,
}

/// Une ligne d'une vue par marque, par responsable ou par client.
pub struct LigneGroupe {
    pub nom: String,
    pub g: Groupe,
    /// Le facturé de l'exercice comparé.
    pub avant: Option<i64>,
    pub dossiers: std::collections::BTreeSet<reelin_core::ids::PageId>,
    pub anciens: std::collections::BTreeSet<u32>,
}

#[derive(Clone, Default)]
pub struct LigneObjectif {
    pub q: usize,
    pub nom: String,
    /// Le quadrimestre a commencé : son écart a un sens.
    pub commence: bool,
    pub objectif: Option<i64>,
    /// En points de base, comme `Groupe::taux`.
    pub objectif_marge: Option<i64>,
    pub g: Groupe,
}

impl LigneObjectif {
    pub fn ecart(&self) -> Option<i64> {
        Some(self.g.ca() - self.objectif.filter(|_| self.commence)?)
    }
    pub fn ecart_marge(&self) -> Option<i64> {
        Some(self.g.taux()? - self.objectif_marge?)
    }
}

/// L'écart des quadrimestres commencés.
pub fn ecart_a_date(l: &[LigneObjectif]) -> Option<i64> {
    let v: Vec<i64> = l.iter().filter_map(LigneObjectif::ecart).collect();
    (!v.is_empty()).then(|| v.iter().sum())
}

/// La marge visée sur plusieurs quadrimestres, selon le poids de leurs objectifs.
pub fn marge_visee(l: &[LigneObjectif]) -> Option<i64> {
    let v: Vec<(i64, i64)> = l
        .iter()
        .filter_map(|x| Some((x.objectif_marge?, x.objectif.unwrap_or(0).max(1))))
        .collect();
    let poids: i64 = v.iter().map(|x| x.1).sum();
    (poids > 0).then(|| {
        (v.iter()
            .map(|x| i128::from(x.0) * i128::from(x.1))
            .sum::<i128>()
            / i128::from(poids)) as i64
    })
}

/// La ligne « Exercice » : `objectif` compte tous les quadrimestres, l'écart seulement les
/// commencés.
pub struct Total {
    pub objectif: Option<i64>,
    pub objectif_marge: Option<i64>,
    pub g: Groupe,
    ecart: Option<i64>,
}

impl Total {
    pub fn ecart(&self) -> Option<i64> {
        self.ecart
    }
    pub fn ecart_marge(&self) -> Option<i64> {
        Some(self.g.taux()? - self.objectif_marge?)
    }
}

pub fn total_objectifs(l: &[LigneObjectif]) -> Total {
    let mut g = Groupe::default();
    for x in l {
        g.facture += x.g.facture;
        g.en_cours += x.g.en_cours;
        g.probable += x.g.probable;
        g.marge += x.g.marge;
        g.ca_marge += x.g.ca_marge;
    }
    let vises: Vec<i64> = l.iter().filter_map(|x| x.objectif).collect();
    Total {
        objectif: (!vises.is_empty()).then(|| vises.iter().sum()),
        objectif_marge: marge_visee(l),
        g,
        ecart: ecart_a_date(l),
    }
}

/// L'échelle du graphique : le pas entre deux traits (1, 2 ou 5 × 10ⁿ euros), et son sommet.
pub fn echelle(v: &[Colonne]) -> (i64, i64) {
    let max = v
        .iter()
        .map(|c| {
            (c.g.ca() + c.g.probable)
                .max(c.objectif.unwrap_or(0))
                .max(c.n1.unwrap_or(0))
                .max(c.g.marge)
        })
        .max()
        .unwrap_or(0)
        .max(100_000);
    let mut p = 10_000;
    let pas = loop {
        if let Some(x) = [p, 2 * p, 5 * p].into_iter().find(|x| x * 5 >= max) {
            break x;
        }
        p *= 10;
    };
    (pas, (max + pas - 1) / pas * pas)
}

/// « 50 k » : une graduation, en euros.
pub fn court(cents: i64) -> String {
    let e = cents / 100;
    match e {
        0 => "0".into(),
        1..1_000 => e.to_string(),
        1_000..1_000_000 => format!("{} k", virgule(e as f64 / 1_000.)),
        _ => format!("{} M", virgule(e as f64 / 1_000_000.)),
    }
}

fn virgule(v: f64) -> String {
    format!("{v:.1}").trim_end_matches(".0").replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(commence: bool, objectif: i64, ca: i64, vise: i64) -> LigneObjectif {
        LigneObjectif {
            commence,
            objectif: Some(objectif),
            objectif_marge: Some(vise),
            g: Groupe {
                facture: ca,
                marge: ca / 2,
                ca_marge: ca,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn l_ecart_ne_compte_que_les_quadrimestres_commences() {
        let l = [
            ligne(true, 200, 182, 6_000),
            ligne(true, 210, 144, 6_000),
            ligne(false, 190, 31, 6_000),
        ];
        assert_eq!(ecart_a_date(&l), Some(-18 - 66));
        let t = total_objectifs(&l);
        assert_eq!((t.objectif, t.ecart()), (Some(600), Some(-84)));
        assert_eq!(t.objectif_marge, Some(6_000));
        assert_eq!(ecart_a_date(&[]), None);
    }

    #[test]
    fn echelle_ronde() {
        let c = |ca: i64| Colonne {
            nom: String::new(),
            mois: (0, 4),
            g: Groupe {
                facture: ca,
                ..Default::default()
            },
            n1: None,
            objectif: None,
        };
        assert_eq!(echelle(&[c(21_000_000)]), (5_000_000, 25_000_000));
        assert_eq!(echelle(&[]), (20_000, 100_000));
        assert_eq!(court(5_000_000), "50 k");
        assert_eq!(court(150_000), "1,5 k");
    }
}
