//! Annuler et refaire dans la prospection (S4). Chaque enregistrement devient un pas, avec les
//! fiches telles qu'elles étaient avant et après. Une fiche changée depuis par quelqu'un d'autre
//! n'est jamais écrasée.

use crate::model::Fiche;
use crate::prospection::Objectif;
use crate::{Base, Echange, Personne, Piste, Refus, Societe};
use serde_json::Value;
use std::collections::BTreeMap;

/// Ce qui s'annule. Un pas qui touche une autre sorte (import, dossier, recherche) a sa propre
/// façon de revenir en arrière : il n'est pas gardé.
const SORTES: [&str; 5] = ["r.lead", "r.person", "r.company", "r.activity", "r.goal"];
const GARDES: usize = 50;

type Cle = (&'static str, String);

#[derive(Clone, Debug)]
struct Pas(Vec<(Cle, Option<Value>, Option<Value>)>);

#[derive(Default)]
pub struct Annulation {
    etat: BTreeMap<Cle, Value>,
    faits: Vec<Pas>,
    defaits: Vec<Pas>,
}

fn lire(b: &Base, (sorte, id): &Cle) -> Option<Value> {
    fn v<T: Fiche>(f: Option<&T>) -> Option<Value> {
        f.and_then(|f| serde_json::to_value(f).ok())
    }
    match *sorte {
        "r.lead" => v(b.pistes.get(id)),
        "r.person" => v(b.personnes.get(id)),
        "r.company" => v(b.societes.get(id)),
        "r.activity" => v(b.echanges.get(id)),
        "r.goal" => v(b.objectifs.get(id)),
        _ => None,
    }
}

/// La même fiche, sans tenir compte de la date de modification.
fn pareilles(a: &Option<Value>, b: &Option<Value>) -> bool {
    let sans = |v: &Option<Value>| {
        let mut v = v.clone();
        if let Some(o) = v.as_mut().and_then(Value::as_object_mut) {
            o.remove("modifie");
        }
        v
    };
    sans(a) == sans(b)
}

impl Annulation {
    /// Repart de ce qui est chargé ; les pas déjà faits restent annulables.
    pub fn suivre(&mut self, b: &Base) {
        fn tout<T: Fiche>(m: &BTreeMap<String, T>, out: &mut BTreeMap<Cle, Value>) {
            for (id, f) in m {
                if let Ok(v) = serde_json::to_value(f) {
                    out.insert((T::SORTE, id.clone()), v);
                }
            }
        }
        self.etat.clear();
        tout::<Piste>(&b.pistes, &mut self.etat);
        tout::<Personne>(&b.personnes, &mut self.etat);
        tout::<Societe>(&b.societes, &mut self.etat);
        tout::<Echange>(&b.echanges, &mut self.etat);
        tout::<Objectif>(&b.objectifs, &mut self.etat);
    }

    /// À appeler avant d'écrire : ce qui attend (`a_ecrire`, `a_effacer`) devient un pas.
    pub fn noter(&mut self, b: &Base) {
        let mut cles: Vec<Cle> = b
            .a_ecrire
            .iter()
            .map(|(s, id, _)| (*s, id.clone()))
            .chain(b.a_effacer.iter().cloned())
            .collect();
        cles.sort();
        cles.dedup();
        let complet = cles.iter().all(|(s, _)| SORTES.contains(s));
        let mut pas = vec![];
        for c in cles {
            let apres = lire(b, &c);
            let avant = match &apres {
                Some(v) => self.etat.insert(c.clone(), v.clone()),
                None => self.etat.remove(&c),
            };
            if !pareilles(&avant, &apres) {
                pas.push((c, avant, apres));
            }
        }
        if complet && !pas.is_empty() {
            self.faits.push(Pas(pas));
            if self.faits.len() > GARDES {
                self.faits.remove(0);
            }
            self.defaits.clear();
        }
    }

    /// Annule le dernier pas, ou refait le dernier annulé. `false` : rien à faire. Le refus dit
    /// pourquoi, et le pas est oublié.
    pub fn revenir(&mut self, b: &mut Base, refaire: bool, quand: i64) -> Result<bool, Refus> {
        let pile = if refaire {
            &mut self.defaits
        } else {
            &mut self.faits
        };
        let Some(pas) = pile.pop() else {
            return Ok(false);
        };
        for (c, avant, apres) in &pas.0 {
            let (vise, present) = if refaire {
                (apres, avant)
            } else {
                (avant, apres)
            };
            if !pareilles(&lire(b, c), present) {
                return Err(Refus::Champ(
                    "Changé depuis par quelqu'un d'autre : rien n'est annulé.".into(),
                ));
            }
            let oppose = |v: &Option<Value>| {
                v.as_ref()
                    .and_then(|v| v.get("opposee"))
                    .is_some_and(|o| !o.is_null())
            };
            if c.0 == "r.person" && oppose(present) && !oppose(vise) {
                return Err(Refus::Champ("« Ne plus contacter » est définitif.".into()));
            }
        }
        for (c, avant, apres) in &pas.0 {
            let vise = if refaire { apres } else { avant };
            b.remettre(c.0, &c.1, vise.as_ref(), quand);
            match lire(b, c) {
                Some(v) => self.etat.insert(c.clone(), v),
                None => self.etat.remove(c),
            };
        }
        let autre = if refaire {
            &mut self.faits
        } else {
            &mut self.defaits
        };
        autre.push(pas);
        Ok(true)
    }
}

impl Base {
    /// Remet une fiche dans un état connu (`None` : elle n'existait pas), notée à écrire.
    fn remettre(&mut self, sorte: &'static str, id: &str, v: Option<&Value>, quand: i64) {
        macro_rules! poser {
            ($m:ident, $t:ty) => {
                match v.and_then(|v| serde_json::from_value::<$t>(v.clone()).ok()) {
                    Some(mut f) => {
                        f.modifie = quand;
                        self.noter_fiche(&f);
                        self.$m.insert(id.to_owned(), f);
                    }
                    None => {
                        self.$m.remove(id);
                        self.effacer(sorte, id.to_owned());
                    }
                }
            };
        }
        match sorte {
            "r.lead" => poser!(pistes, Piste),
            "r.person" => poser!(personnes, Personne),
            // Une société déjà montrée à Cleis le reste.
            "r.company" => {
                let client = self.societes.get(id).is_some_and(|s| s.client);
                poser!(societes, Societe);
                if client && let Some(s) = self.societes.get_mut(id) {
                    s.client = true;
                    let s = s.clone();
                    self.noter_fiche(&s);
                }
            }
            "r.activity" => poser!(echanges, Echange),
            "r.goal" => poser!(objectifs, Objectif),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Marque, Statut};

    fn ecrit(a: &mut Annulation, b: &mut Base) {
        a.noter(b);
        b.prendre_a_ecrire();
        b.a_effacer.clear();
    }

    #[test]
    fn annuler_et_refaire() {
        let mut b = Base::default();
        let m = b.enregistrer_marque(Marque::default(), 1);
        let p = b
            .enregistrer_personne(
                Personne {
                    nom: "Valmont".into(),
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        b.prendre_a_ecrire();
        let mut a = Annulation::default();
        a.suivre(&b);
        assert_eq!(a.revenir(&mut b, false, 2), Ok(false));
        let l = b
            .nouvelle_piste(
                Piste {
                    personne: p.clone(),
                    marque: m,
                    ..Default::default()
                },
                3,
            )
            .unwrap();
        ecrit(&mut a, &mut b);
        b.arreter_piste(&l, Statut::Perdue, "Prix", 4).unwrap();
        ecrit(&mut a, &mut b);

        assert_eq!(a.revenir(&mut b, false, 5), Ok(true));
        assert_eq!(b.pistes[&l].statut, Statut::AInviter);
        assert_eq!(b.echanges.len(), 1, "l'étape notée part aussi");
        assert!(!b.a_jour());
        b.prendre_a_ecrire();
        b.a_effacer.clear();
        assert_eq!(a.revenir(&mut b, true, 6), Ok(true));
        assert_eq!(b.pistes[&l].motif, "Prix");
        assert_eq!(a.revenir(&mut b, false, 7), Ok(true));
        assert_eq!(a.revenir(&mut b, false, 7), Ok(true));
        assert!(b.pistes.is_empty() && b.echanges.is_empty());

        // Changée ailleurs : on n'y touche pas.
        assert_eq!(a.revenir(&mut b, true, 8), Ok(true));
        b.pistes.get_mut(&l).unwrap().action = "Appeler".into();
        assert!(a.revenir(&mut b, false, 9).is_err());
        assert_eq!(b.pistes[&l].action, "Appeler");

        // « Ne plus contacter » ne s'annule pas.
        b.prendre_a_ecrire();
        b.a_effacer.clear();
        a.suivre(&b);
        b.ne_plus_contacter(&p, 10).unwrap();
        ecrit(&mut a, &mut b);
        assert!(a.revenir(&mut b, false, 11).is_err());
        assert!(b.personnes[&p].opposee.is_some());
    }
}
