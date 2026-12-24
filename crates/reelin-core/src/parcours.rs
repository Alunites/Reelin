//! Ce que devient la prospection (T1, T2, O6), en chiffres d'ensemble : réponses, passage d'une
//! étape à l'autre, devis signés, raisons des pertes. Jamais par personne de l'équipe.

use crate::facturation::{Quote, QuoteStatus};
use crate::rules::jour_de;
use crate::{Base, Statut};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parcours {
    /// Pistes arrivées au moins à : contactée, connectée, en discussion, devis, gagnée.
    pub etapes: [usize; 5],
    /// Devis décidés et signés, en nombre et en HT.
    pub signes: usize,
    pub decides: usize,
    pub signes_ht: i64,
    pub decides_ht: i64,
    /// Raison → combien de fois, de la plus fréquente à la plus rare.
    pub motifs: Vec<(String, usize)>,
}

pub const ETAPES: [&str; 5] = [
    "Contactées",
    "Connectées",
    "En discussion",
    "Devis",
    "Gagnées",
];

impl Parcours {
    /// `part(2, 0)` : les réponses, en pour cent des personnes contactées.
    pub fn part(&self, etape: usize, sur: usize) -> Option<usize> {
        (self.etapes[sur] > 0).then(|| self.etapes[etape] * 100 / self.etapes[sur])
    }
    /// Devis signés, en pour cent des devis décidés.
    pub fn signature(&self) -> Option<usize> {
        (self.decides > 0).then(|| self.signes * 100 / self.decides)
    }
}

fn rang(s: Statut) -> Option<usize> {
    match s {
        Statut::Invitee => Some(1),
        Statut::Connectee => Some(2),
        Statut::EnDiscussion => Some(3),
        Statut::Devis => Some(4),
        Statut::Gagnee => Some(5),
        Statut::AInviter | Statut::Perdue | Statut::SansSuite => None,
    }
}

/// Les pistes créées et les devis datés du jour `de` au jour `a` compris (jours depuis 1970).
pub fn calculer<'a>(
    b: &Base,
    devis: impl IntoIterator<Item = &'a Quote>,
    de: i64,
    a: i64,
) -> Parcours {
    let mut p = Parcours::default();
    let mut motifs: BTreeMap<String, usize> = BTreeMap::new();
    let (d0, d1) = (jour_de(de * 86_400_000), jour_de(a * 86_400_000));
    // L'étape la plus avancée de chaque piste : la sienne, ou une étape notée avant l'arrêt.
    let mut haut: BTreeMap<&str, usize> = BTreeMap::new();
    for e in b.echanges.values() {
        let Some(piste) = e.piste.as_deref() else {
            continue;
        };
        let note = e.texte.strip_prefix("Statut : ").and_then(|t| {
            Statut::TOUS
                .into_iter()
                .find(|s| s.libelle() == t.trim())
                .and_then(rang)
        });
        let r = note.max(e.envoi.map(|_| 1));
        if let Some(r) = r {
            let h = haut.entry(piste).or_default();
            *h = (*h).max(r);
        }
    }
    for l in b.pistes.values() {
        let jour = jour_de(l.cree);
        if jour < d0 || jour > d1 {
            continue;
        }
        let r = haut
            .get(l.id.as_str())
            .copied()
            .unwrap_or(0)
            .max(rang(l.statut).unwrap_or(0));
        for n in &mut p.etapes[..r] {
            *n += 1;
        }
        if !l.motif.is_empty() && matches!(l.statut, Statut::Perdue | Statut::SansSuite) {
            *motifs.entry(l.motif.clone()).or_default() += 1;
        }
    }
    for q in devis {
        if q.date < de || q.date > a {
            continue;
        }
        let signe = q.status == QuoteStatus::Signed;
        if !signe && q.status != QuoteStatus::Refused {
            continue;
        }
        let ht = q.totaux_eur().excl;
        p.decides += 1;
        p.decides_ht += ht;
        if signe {
            p.signes += 1;
            p.signes_ht += ht;
        } else if !q.motif.is_empty() {
            *motifs.entry(q.motif.clone()).or_default() += 1;
        }
    }
    p.motifs = motifs.into_iter().collect();
    p.motifs.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Marque, Personne, Piste};

    #[test]
    fn des_etapes_et_des_raisons() {
        let mut b = Base::default();
        let m = b.enregistrer_marque(Marque::default(), 1);
        let mut ids = vec![];
        for i in 0..4 {
            let p = b
                .enregistrer_personne(
                    Personne {
                        nom: format!("P{i}"),
                        ..Default::default()
                    },
                    1,
                )
                .unwrap();
            ids.push(
                b.nouvelle_piste(
                    Piste {
                        personne: p,
                        marque: m.clone(),
                        ..Default::default()
                    },
                    2,
                )
                .unwrap(),
            );
        }
        b.changer_statut(&ids[0], Statut::Invitee, 3).unwrap();
        b.changer_statut(&ids[1], Statut::EnDiscussion, 3).unwrap();
        // Perdue après une discussion : la réponse compte toujours.
        b.arreter_piste(&ids[1], Statut::Perdue, "Prix", 4).unwrap();
        b.changer_statut(&ids[2], Statut::Gagnee, 3).unwrap();
        let devis = |status, motif: &str| Quote {
            status,
            motif: motif.into(),
            ..Default::default()
        };
        let q = [
            devis(QuoteStatus::Signed, ""),
            devis(QuoteStatus::Refused, "Prix"),
            devis(QuoteStatus::Refused, "Délai"),
            devis(QuoteStatus::Sent, ""),
        ];
        let p = calculer(&b, &q, 0, 1);
        assert_eq!(p.etapes, [3, 2, 2, 1, 1]);
        assert_eq!(p.part(2, 0), Some(66));
        assert_eq!((p.signes, p.decides, p.signature()), (1, 3, Some(33)));
        assert_eq!(p.motifs[0], ("Prix".to_owned(), 2));
        assert_eq!(calculer(&b, &q, 5, 9), Parcours::default());
    }
}
