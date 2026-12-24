//! L'histoire d'une société ou d'une personne sur une seule ligne de temps (C7) : échanges de la
//! prospection, devis et factures.

use crate::Base;
use crate::facturation::{DocId, Invoice, InvoiceKind, InvoiceState, Quote, QuoteStatus};
use crate::rules::jour_de;

/// Ce qu'une ligne ouvre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lien {
    Piste(String),
    Dossier(String),
    Devis(DocId),
    Facture(DocId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evenement {
    /// `AAAA-MM-JJ`.
    pub date: String,
    /// Départage deux événements du même jour.
    ordre: i64,
    pub texte: String,
    /// Qui, avec qui, ou combien.
    pub detail: String,
    /// Montant HT en centimes, pour un devis ou une facture.
    pub montant: Option<i64>,
    pub lien: Option<Lien>,
}

fn du_jour(j: i64) -> String {
    jour_de(j * 86_400_000)
}

/// L'histoire du contact `id` : une personne, ou une société avec toutes ses personnes et ses
/// dossiers. Du plus récent au plus ancien. `devis` et `factures` : ce que la personne connectée
/// peut voir.
pub fn de<'a>(
    b: &Base,
    id: &str,
    devis: impl IntoIterator<Item = &'a Quote>,
    factures: impl IntoIterator<Item = &'a Invoice>,
) -> Vec<Evenement> {
    let societe = b.societes.contains_key(id);
    let la_personne = |p: &str| {
        if societe {
            b.personnes
                .get(p)
                .is_some_and(|p| p.societe.as_deref() == Some(id))
        } else {
            p == id
        }
    };
    let le_dossier = |d: &str| {
        b.dossiers.get(b.dossier_de(d)).is_some_and(|d| {
            if societe {
                d.societe.as_deref() == Some(id)
            } else {
                d.contact.as_deref() == Some(id)
            }
        })
    };
    let mut v: Vec<Evenement> = b
        .echanges
        .values()
        .filter(|e| {
            e.personne.as_deref().is_some_and(la_personne)
                || e.dossier.as_deref().is_some_and(le_dossier)
        })
        .map(|e| {
            let avec = e
                .personne
                .as_deref()
                .filter(|_| societe)
                .map(|p| b.nom_personne(p))
                .unwrap_or_default();
            Evenement {
                date: e.date.clone(),
                ordre: e.modifie,
                texte: e.texte.clone(),
                detail: [avec, e.auteur.clone()]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
                montant: None,
                lien: e
                    .dossier
                    .as_deref()
                    .map(|d| b.dossier_de(d).to_owned())
                    .filter(|d| b.dossiers.contains_key(d))
                    .map(Lien::Dossier)
                    .or_else(|| {
                        e.piste
                            .clone()
                            .filter(|p| b.pistes.contains_key(p))
                            .map(Lien::Piste)
                    }),
            }
        })
        .collect();
    let du_client = |c: &crate::facturation::Party, projet: Option<crate::ids::PageId>| {
        c.contact.is_some_and(|c| c.to_string() == id)
            || projet.is_some_and(|p| le_dossier(&p.to_string()))
    };
    for q in devis {
        if !du_client(&q.client, q.project) {
            continue;
        }
        let (date, texte) = match q.status {
            QuoteStatus::Draft => (q.date, "en préparation"),
            QuoteStatus::Sent => (q.sent.map_or(q.date, |t| t.div_euclid(86_400)), "envoyé"),
            QuoteStatus::Signed => (q.signed.unwrap_or(q.date), "signé"),
            QuoteStatus::Refused => (q.updated.div_euclid(86_400), "refusé"),
        };
        v.push(Evenement {
            date: du_jour(date),
            ordre: q.updated * 1000,
            texte: format!("Devis {} {texte}", q.number),
            detail: if q.motif.is_empty() {
                q.title.clone()
            } else {
                format!("{} · {}", q.motif, q.title)
            },
            montant: Some(q.totaux_eur().excl),
            lien: Some(Lien::Devis(q.id)),
        });
    }
    for i in factures {
        if !du_client(&i.client, i.project) {
            continue;
        }
        let quoi = if matches!(i.kind, InvoiceKind::Credit(_)) {
            "Avoir"
        } else {
            "Facture"
        };
        let etat = match i.state() {
            InvoiceState::Draft => "en préparation",
            InvoiceState::Issued | InvoiceState::Sent | InvoiceState::Approved => "émise",
            InvoiceState::Disputed => "contestée",
            InvoiceState::Rejected => "rejetée",
            InvoiceState::Cashed => "payée",
        };
        v.push(Evenement {
            date: du_jour(i.date),
            ordre: i.updated * 1000,
            texte: [quoi, &i.number, if quoi == "Avoir" { "" } else { etat }]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
            detail: i.title.clone(),
            montant: Some(i.totaux_eur().excl),
            lien: Some(Lien::Facture(i.id)),
        });
    }
    v.sort_by(|a, b| b.date.cmp(&a.date).then(b.ordre.cmp(&a.ordre)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facturation::Party;
    use crate::ids::ContactId;
    use crate::*;

    #[test]
    fn une_seule_ligne_de_temps() {
        let mut b = Base::default();
        let client = uuid::Uuid::from_u128(7);
        let s = b
            .enregistrer_societe(
                Societe {
                    id: client.to_string(),
                    nom: "Atelier Lumen".into(),
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        let personne = |nom: &str, s: Option<String>| Personne {
            nom: nom.into(),
            societe: s,
            ..Default::default()
        };
        let p = b
            .enregistrer_personne(personne("Valmont", Some(s.clone())), 1)
            .unwrap();
        let autre = b
            .enregistrer_personne(personne("Tessier", None), 1)
            .unwrap();
        let m = b.enregistrer_marque(Marque::default(), 1);
        for p in [&p, &autre] {
            b.nouvelle_piste(
                Piste {
                    personne: p.clone(),
                    marque: m.clone(),
                    ..Default::default()
                },
                86_400_000,
            )
            .unwrap();
        }
        let q = Quote {
            number: "D-1".into(),
            status: QuoteStatus::Refused,
            motif: "Prix".into(),
            updated: 5 * 86_400,
            client: Party {
                contact: Some(ContactId(client)),
                ..Default::default()
            },
            ..Default::default()
        };
        let v = de(&b, &s, [&q], []);
        assert_eq!(v.len(), 2, "le devis, puis la piste de sa personne");
        assert_eq!(v[0].texte, "Devis D-1 refusé");
        assert_eq!(v[0].date, "1970-01-06");
        assert!(v[0].detail.starts_with("Prix"));
        assert!(matches!(v[1].lien, Some(Lien::Piste(_))));
        assert_eq!(de(&b, &p, [&q], []).len(), 1);
    }
}
