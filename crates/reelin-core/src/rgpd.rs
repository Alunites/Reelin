//! Ce que la loi donne à une personne sur ses données (C16) : les voir, les faire effacer ; et ce
//! que Reelin ne garde pas sans raison. Les factures émises restent : la loi demande de les garder
//! dix ans.

use crate::rules::{date_courte, jours};
use crate::{Base, Refus};
use std::collections::BTreeMap;

/// Un prospect sans échange depuis trois ans ne se garde pas (recommandation de la CNIL).
pub const GARDE_JOURS: i64 = 3 * 365;

impl Base {
    /// Tout ce que Reelin sait de cette personne, en texte lisible, à lui remettre.
    pub fn donnees_personne(&self, id: &str) -> Result<String, Refus> {
        let p = self.personnes.get(id).ok_or(Refus::Introuvable)?;
        let mut t = format!("Données de {}\n\n", p.nom_complet());
        for (nom, v) in [
            ("Société", self.nom_societe(p.societe.as_deref())),
            ("Poste", p.poste.clone()),
            ("E-mail", p.email.clone()),
            ("Téléphone", p.telephone.clone()),
            ("LinkedIn", p.linkedin.clone()),
        ] {
            if !v.trim().is_empty() {
                t += &format!("{nom} : {v}\n");
            }
        }
        if p.opposee.is_some() {
            t += "Ne plus contacter : oui\n";
        }
        for l in self.pistes.values().filter(|l| l.personne == id) {
            t += &format!(
                "\nProspection {} : {}\n",
                self.nom_marque(&l.marque),
                l.statut.libelle().to_lowercase()
            );
            if !l.source.is_empty() {
                t += &format!("Origine : {}\n", l.source);
            }
            if !l.message.trim().is_empty() {
                t += &format!("Message préparé : {}\n", l.message.trim());
            }
        }
        let mut e: Vec<_> = self
            .echanges
            .values()
            .filter(|e| e.personne.as_deref() == Some(id))
            .collect();
        e.sort_by(|a, b| a.date.cmp(&b.date).then(a.modifie.cmp(&b.modifie)));
        if !e.is_empty() {
            t += "\nÉchanges\n";
        }
        for e in e {
            t += &format!("{} : {}\n", date_courte(&e.date, 0), e.texte);
        }
        Ok(t)
    }

    /// Efface une personne : ses pistes, ses échanges, ce qu'une recherche ou un import en disait.
    /// Si elle a demandé à ne plus être contactée, son nom et sa société restent, seuls : sans eux
    /// Reelin la recontacterait.
    pub fn effacer_personne(&mut self, id: &str, quand: i64) -> Result<(), Refus> {
        let p = self.personnes.get(id).ok_or(Refus::Introuvable)?.clone();
        let pistes: Vec<String> = self
            .pistes
            .values()
            .filter(|l| l.personne == id)
            .map(|l| l.id.clone())
            .collect();
        let echanges: Vec<String> = self
            .echanges
            .values()
            .filter(|e| {
                e.personne.as_deref() == Some(id)
                    || e.piste.as_ref().is_some_and(|x| pistes.contains(x))
            })
            .map(|e| e.id.clone())
            .collect();
        for x in echanges {
            self.echanges.remove(&x);
            self.effacer("r.activity", x);
        }
        for x in pistes {
            self.pistes.remove(&x);
            self.effacer("r.lead", x);
        }
        let dossiers: Vec<_> = self
            .dossiers
            .values()
            .filter(|d| d.contact.as_deref() == Some(id))
            .cloned()
            .collect();
        for mut d in dossiers {
            d.contact = None;
            self.modifier_dossier(d, quand)?;
        }
        let nom = crate::texte::fold(&p.nom_complet());
        let recherches: Vec<_> = self.recherches.values().cloned().collect();
        for mut r in recherches {
            let mut change = false;
            for x in &mut r.propositions {
                let avant = x.contacts.len();
                x.contacts
                    .retain(|c| crate::texte::fold(&format!("{} {}", c.prenom, c.nom)) != nom);
                change |= x.contacts.len() != avant;
            }
            if change {
                r.modifie = quand;
                self.noter_fiche(&r);
                self.recherches.insert(r.id.clone(), r);
            }
        }
        let lots: Vec<_> = self
            .lots
            .values()
            .filter(|l| l.completees.iter().any(|c| c.personne == id))
            .cloned()
            .collect();
        for mut l in lots {
            l.completees.retain(|c| c.personne != id);
            self.noter_fiche(&l);
            self.lots.insert(l.id.clone(), l);
        }
        if p.opposee.is_some() {
            let garde = crate::Personne {
                id: p.id,
                prenom: p.prenom,
                nom: p.nom,
                societe: p.societe,
                opposee: p.opposee,
                ..Default::default()
            };
            self.enregistrer_personne(garde, quand)?;
        } else {
            self.personnes.remove(id);
            self.effacer("r.person", id.to_owned());
        }
        Ok(())
    }

    /// Les prospects sans échange depuis trois ans, à effacer ou à recontacter : ni clients, ni
    /// contacts d'un dossier, ni « Ne plus contacter » (qui se garde).
    pub fn a_effacer_bientot(&self, aujourdhui: &str) -> Vec<String> {
        let Some(limite) = jours(aujourdhui).map(|j| j - GARDE_JOURS) else {
            return vec![];
        };
        let mut dernier: BTreeMap<&str, i64> = BTreeMap::new();
        let mut voir = |p: &str, j: i64| {
            if let Some((k, _)) = self.personnes.get_key_value(p) {
                let d = dernier.entry(k).or_insert(j);
                *d = (*d).max(j);
            }
        };
        for l in self.pistes.values() {
            voir(&l.personne, l.cree.div_euclid(86_400_000));
        }
        for e in self.echanges.values() {
            if let (Some(p), Some(j)) = (e.personne.as_deref(), jours(&e.date)) {
                voir(p, j);
            }
        }
        self.personnes
            .values()
            .filter(|p| p.opposee.is_none())
            // Jamais prospectée ici : un contact ordinaire, qui n'est pas à Reelin.
            .filter(|p| dernier.get(p.id.as_str()).is_some_and(|j| *j < limite))
            .filter(|p| {
                !p.societe
                    .as_ref()
                    .and_then(|s| self.societes.get(s))
                    .is_some_and(|s| s.client)
                    && !self
                        .dossiers
                        .values()
                        .any(|d| d.contact.as_deref() == Some(p.id.as_str()))
            })
            .map(|p| p.id.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    const JOUR: i64 = 86_400_000;

    #[test]
    fn voir_effacer_et_ne_pas_garder() {
        let mut b = Base::default();
        let m = b.enregistrer_marque(Marque::default(), 1);
        let mut ids = vec![];
        for nom in ["Valmont", "Tessier"] {
            let p = b
                .enregistrer_personne(
                    Personne {
                        nom: nom.into(),
                        email: "x@example-client.com".into(),
                        ..Default::default()
                    },
                    1,
                )
                .unwrap();
            b.nouvelle_piste(
                Piste {
                    personne: p.clone(),
                    marque: m.clone(),
                    ..Default::default()
                },
                20_000 * JOUR,
            )
            .unwrap();
            ids.push(p);
        }
        let texte = b.donnees_personne(&ids[0]).unwrap();
        assert!(texte.contains("x@example-client.com") && texte.contains("Échanges"));
        let dans = |b: &Base, j: i64| b.a_effacer_bientot(&rules::jour_de(j * JOUR)).len();
        assert_eq!(dans(&b, 20_000 + 1_095), 0);
        assert_eq!(dans(&b, 20_000 + 1_096), 2);
        b.ne_plus_contacter(&ids[1], 20_001 * JOUR).unwrap();
        assert_eq!(dans(&b, 20_000 + 3_000), 1);

        b.effacer_personne(&ids[0], 5).unwrap();
        assert!(!b.personnes.contains_key(&ids[0]));
        // Elle ne veut plus être contactée : son nom reste, rien d'autre.
        b.effacer_personne(&ids[1], 5).unwrap();
        let garde = &b.personnes[&ids[1]];
        assert!(garde.opposee.is_some() && garde.email.is_empty());
        assert!(b.pistes.is_empty() && b.echanges.is_empty());
    }
}
