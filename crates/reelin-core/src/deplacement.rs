//! Déplacement guidé (décision privée D-67) : quelques questions donnent trois lignes du devis,
//! au plus juste, notées comme des provisions. Le devis garde les réponses pour les reprendre
//! quand il change.

use crate::facturation::{Line, LineKind, Quote, Unit, section_de};
use crate::texte::fold;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    #[default]
    Train,
    Voiture,
    Avion,
}

impl Transport {
    pub const TOUS: [Transport; 3] = [Transport::Train, Transport::Voiture, Transport::Avion];
    pub fn nom(self) -> &'static str {
        match self {
            Transport::Train => "Train",
            Transport::Voiture => "Voiture",
            Transport::Avion => "Avion",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Deplacement {
    pub destination: String,
    pub transport: Transport,
    /// Aller et retour, en voiture.
    pub km: i64,
    pub personnes: u32,
    pub jours: u32,
    /// Arrivée la veille ; retour le lendemain.
    pub veille: bool,
    pub lendemain: bool,
    /// Centimes : l'aller-retour d'une personne (train, avion) ou le kilomètre (voiture), un
    /// repas, une nuit.
    pub trajet: i64,
    pub repas: i64,
    pub nuit: i64,
    /// Les lignes faites (trajet, repas, logement), l'équipe et les jours du devis à ce moment.
    pub lignes: Vec<String>,
    pub equipe: u32,
    pub vendus: u32,
}

impl Default for Deplacement {
    fn default() -> Self {
        Self {
            destination: String::new(),
            transport: Transport::Train,
            km: 0,
            personnes: 1,
            jours: 1,
            veille: false,
            lendemain: false,
            trajet: 15_000,
            repas: 2_800,
            nuit: 9_500,
            lignes: vec![],
            equipe: 0,
            vendus: 0,
        }
    }
}

impl Deplacement {
    /// Repas par personne : deux par jour sur place, un la veille, un le lendemain.
    pub fn repas_par_personne(&self) -> u32 {
        self.jours * 2 + u32::from(self.veille) + u32::from(self.lendemain)
    }
    pub fn nuits(&self) -> u32 {
        self.jours.saturating_sub(1) + u32::from(self.veille) + u32::from(self.lendemain)
    }
    /// Les trois quantités et prix : trajet, repas, logement.
    fn postes(&self) -> [(String, i64, i64); 3] {
        let p = i64::from(self.personnes);
        let vers = if self.destination.trim().is_empty() {
            String::new()
        } else {
            format!(", {}", self.destination.trim())
        };
        let trajet = match self.transport {
            Transport::Voiture => (format!("Déplacement en voiture{vers} (km)"), self.km),
            Transport::Train => (format!("Train aller-retour{vers}"), p),
            Transport::Avion => (format!("Avion aller-retour{vers}"), p),
        };
        [
            (trajet.0, trajet.1, self.trajet),
            (
                "Repas".into(),
                p * i64::from(self.repas_par_personne()),
                self.repas,
            ),
            ("Logement".into(), p * i64::from(self.nuits()), self.nuit),
        ]
    }
    pub fn montants(&self) -> [i64; 3] {
        self.postes().map(|(_, n, prix)| n * prix)
    }
    pub fn total(&self) -> i64 {
        self.montants().iter().sum()
    }
}

/// Le nom de la section du devis.
pub const SECTION: &str = "Déplacement";
const ORIGINE: &str = "deplacement";

/// Les activités vendues à la journée : une personne chacune, et le plus grand nombre de jours.
/// S'il y a une section de tournage, elle seule compte.
pub fn equipe(q: &Quote) -> (u32, u32) {
    let en_jours = |tournage: bool| {
        q.lines.iter().enumerate().filter(move |(i, l)| {
            matches!(l.kind, LineKind::Activity(_))
                && l.unit == Unit::Day
                && (!tournage || sous_tournage(&q.lines, *i))
        })
    };
    let compter = |tournage| {
        en_jours(tournage).fold((0, 0), |(n, j), (_, l)| {
            (n + 1, j.max((l.qty.max(0) as u32).div_ceil(1000)))
        })
    };
    match compter(true) {
        (0, _) => compter(false),
        v => v,
    }
}

fn sous_tournage(lignes: &[Line], i: usize) -> bool {
    let mut k = i;
    while let Some(s) = section_de(lignes, k) {
        if fold(&lignes[s].description).contains("tournage") {
            return true;
        }
        k = s;
    }
    false
}

/// Un déplacement prêt à régler pour ce devis : l'équipe et les jours vendus.
pub fn proposer(q: &Quote) -> Deplacement {
    let (n, j) = equipe(q);
    match &q.deplacement {
        Some(d) => Deplacement {
            personnes: suivre(d.personnes, d.equipe, n),
            jours: suivre(d.jours, d.vendus, j),
            equipe: n,
            vendus: j,
            ..d.clone()
        },
        None => Deplacement {
            personnes: n.max(1),
            jours: j.max(1),
            equipe: n,
            vendus: j,
            ..Default::default()
        },
    }
}

/// L'écart depuis le calcul s'applique au nombre réglé à la main.
fn suivre(regle: u32, avant: u32, apres: u32) -> u32 {
    (i64::from(regle) + i64::from(apres) - i64::from(avant)).max(1) as u32
}

/// Le devis a changé depuis : le déplacement proposé, s'il diffère.
pub fn a_revoir(q: &Quote) -> Option<Deplacement> {
    let d = q.deplacement.as_ref()?;
    let present = q.lines.iter().any(|l| d.lignes.contains(&l.id));
    let p = proposer(q);
    let change = (p.equipe, p.vendus) != (d.equipe, d.vendus)
        && (p.personnes, p.jours) != (d.personnes, d.jours);
    (present && change).then_some(p)
}

/// Écrit les lignes du déplacement dans le devis : les anciennes sont remplacées à leur place,
/// un poste nul n'a pas de ligne. Les prix suivent la devise du devis.
pub fn appliquer(q: &mut Quote, mut d: Deplacement, taux: u32, mut ident: impl FnMut() -> String) {
    let anciennes: BTreeSet<String> = q
        .deplacement
        .take()
        .map(|a| a.lignes.into_iter().collect())
        .unwrap_or_default();
    let place = q.lines.iter().position(|l| anciennes.contains(&l.id));
    q.lines.retain(|l| !anciennes.contains(&l.id));
    let cours = if q.etrangere() { q.cours } else { 0 };
    let neuves: Vec<Line> = d
        .postes()
        .into_iter()
        .filter(|(_, n, prix)| n * prix > 0)
        .map(|(description, n, prix)| Line {
            id: ident(),
            kind: LineKind::Purchase(None),
            description,
            unit: Unit::Flat,
            qty: n * 1000,
            price: crate::devises::vers_devise(prix, cours),
            vat: crate::devises::taux_de(&q.client, taux),
            provision: true,
            ..Default::default()
        })
        .collect();
    d.lignes = neuves.iter().map(|l| l.id.clone()).collect();
    (d.equipe, d.vendus) = equipe(q);
    match place {
        Some(i) => {
            q.lines.splice(i..i, neuves);
        }
        None => {
            for l in neuves {
                crate::facturation::ranger_activite(&mut q.lines, l, Some((ORIGINE, SECTION)));
            }
        }
    }
    q.deplacement = Some(d);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(id: &str, jours: i64) -> Line {
        Line {
            id: id.into(),
            kind: LineKind::Activity(id.into()),
            unit: Unit::Day,
            qty: jours * 1000,
            price: 100_000,
            ..Default::default()
        }
    }

    #[test]
    fn trois_personnes_deux_jours_la_veille() {
        let mut n = 0;
        let mut ident = move || {
            n += 1;
            format!("n{n}")
        };
        let mut q = Quote {
            lines: vec![
                Line {
                    kind: LineKind::Section,
                    description: "Tournage".into(),
                    ..Default::default()
                },
                jour("a", 2),
                jour("b", 2),
                jour("c", 1),
                Line {
                    kind: LineKind::Section,
                    description: "Post-production".into(),
                    ..Default::default()
                },
                jour("d", 5),
            ],
            ..Default::default()
        };
        let d = Deplacement {
            destination: "Lille".into(),
            veille: true,
            trajet: 20_000,
            ..proposer(&q)
        };
        assert_eq!((d.personnes, d.jours, d.nuits()), (3, 2, 2));
        assert_eq!(d.repas_par_personne(), 5);
        assert_eq!(d.montants(), [60_000, 42_000, 57_000]);
        appliquer(&mut q, d, 2000, &mut ident);
        assert_eq!(q.lines.len(), 10);
        assert_eq!(q.lines[6].description, SECTION);
        assert!(q.lines[7..].iter().all(|l| l.provision && l.vat == 2000));
        assert_eq!(a_revoir(&q), None);
        // Une personne de moins sur le tournage : proposé, puis refait à la même place.
        q.lines.remove(2);
        let p = a_revoir(&q).unwrap();
        assert_eq!((p.personnes, p.total()), (2, 106_000));
        appliquer(&mut q, p, 2000, &mut ident);
        assert_eq!(q.lines.len(), 9);
        assert_eq!(q.lines[5].description, SECTION);
        assert_eq!(a_revoir(&q), None);
    }
}
