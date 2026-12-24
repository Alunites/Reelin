//! Ce que chaque profil peut faire dans Reelin (maquette « Administration »), fiche unique
//! `r.profiles`.
//!
//! Un administrateur de l'organisation a tous les droits. Tant que rien n'est réglé, les autres
//! font tout sauf les listes de facturation, le catalogue et les objectifs. Ces droits sont tenus
//! par l'app : ce que le serveur garantit, ce sont les espaces donnés à chacun.

use crate::prospection::{Personnel, parmi};
use crate::{Base, Fiche, Qui, Refus};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Droit {
    VoirDossiers,
    CreerDossier,
    Devis,
    EnvoyerDevis,
    Achats,
    Facturer,
    VoirFactures,
    VoirCatalogue,
    Catalogue,
    Marges,
    Prospection,
    PistesDesAutres,
    Pilotage,
    Objectifs,
    Marques,
    /// Écrit par une version plus récente.
    #[serde(other)]
    Inconnu,
}

use Droit::*;

/// Un droit, son nom, et ce qu'il ouvre.
pub type Libelle = (Droit, &'static str, &'static str);

/// Les droits, groupés comme à l'écran.
pub const GROUPES: [(&str, &[Libelle]); 5] = [
    (
        "Dossiers et pièces",
        &[
            (VoirDossiers, "Voir les dossiers", "L'onglet Dossiers"),
            (CreerDossier, "Créer et régler un dossier", ""),
            (
                Devis,
                "Faire et modifier un devis",
                "Devis, conditions du client",
            ),
            (
                EnvoyerDevis,
                "Envoyer un devis",
                "PDF, e-mail, statut Envoyé ou Signé",
            ),
            (
                Achats,
                "Commandes et achats",
                "Commandes, factures reçues, validation des notes de frais. Chacun saisit toujours les siennes",
            ),
            (
                Facturer,
                "Émettre une facture",
                "Factures, avoirs, paiements reçus",
            ),
            (
                VoirFactures,
                "Voir facturé, encaissé, à payer",
                "Listes côté client et côté fournisseurs, trésorerie",
            ),
        ],
    ),
    (
        "Catalogue",
        &[
            (VoirCatalogue, "Voir le catalogue", ""),
            (
                Catalogue,
                "Modifier activités et tarifs",
                "Activités, dossiers, modèles de devis",
            ),
            (
                Marges,
                "Voir coûts et marges",
                "De tous les dossiers. Un responsable voit déjà les siens",
            ),
        ],
    ),
    (
        "Prospection",
        &[
            (
                Prospection,
                "Accès à la prospection",
                "Avec « Ne plus contacter », que la loi demande de noter aussitôt",
            ),
            (
                PistesDesAutres,
                "Voir les pistes des autres",
                "La page Équipe reste ouverte à tous : qui suit quelle société, pour ne pas la démarcher deux fois",
            ),
        ],
    ),
    (
        "Pilotage",
        &[
            (Pilotage, "Voir le pilotage", ""),
            (
                Objectifs,
                "Fixer les objectifs",
                "Chiffre d'affaires et marge de l'exercice",
            ),
        ],
    ),
    (
        "Réglages",
        &[(
            Marques,
            "Marques, habillage, exercice",
            "Le reste de l'administration est réservé aux administrateurs",
        )],
    ),
];

impl Droit {
    pub fn tous() -> impl Iterator<Item = Droit> {
        GROUPES.iter().flat_map(|(_, v)| v.iter().map(|x| x.0))
    }
    /// Ce que fait une personne non administrateur tant qu'aucun profil n'est réglé.
    pub fn sans_profil() -> BTreeSet<Droit> {
        Droit::tous()
            .filter(|d| !matches!(d, VoirFactures | Catalogue | Marges | Objectifs))
            .collect()
    }
    pub fn refus(self) -> String {
        let nom = GROUPES
            .iter()
            .flat_map(|(_, v)| v.iter())
            .find(|x| x.0 == self)
            .map_or("", |x| x.1);
        format!("Votre profil ne le permet pas : {}", nom.to_lowercase())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profil {
    pub id: String,
    pub nom: String,
    pub droits: BTreeSet<Droit>,
    pub personnes: Vec<Personnel>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profils {
    pub id: String,
    pub profils: Vec<Profil>,
    /// Le profil de qui n'est nommé nulle part.
    pub defaut: String,
    pub modifie: i64,
}

impl Fiche for Profils {
    const SORTE: &'static str = "r.profiles";
    fn id(&self) -> &str {
        &self.id
    }
    fn modifie(&self) -> i64 {
        self.modifie
    }
}

impl Profils {
    /// Les profils de départ, avant tout réglage.
    pub fn proposes() -> Profils {
        let p = |id: &str, nom: &str, droits: &[Droit]| Profil {
            id: id.into(),
            nom: nom.into(),
            droits: droits.iter().copied().collect(),
            personnes: vec![],
        };
        Profils {
            id: "profils".into(),
            defaut: "membre".into(),
            profils: vec![
                p(
                    "facturation",
                    "Facturation",
                    &[
                        VoirDossiers,
                        CreerDossier,
                        Devis,
                        EnvoyerDevis,
                        Achats,
                        Facturer,
                        VoirFactures,
                        VoirCatalogue,
                        Marges,
                        Pilotage,
                    ],
                ),
                p(
                    "commercial",
                    "Commercial",
                    &[
                        VoirDossiers,
                        CreerDossier,
                        Devis,
                        EnvoyerDevis,
                        VoirCatalogue,
                        Prospection,
                        PistesDesAutres,
                        Pilotage,
                    ],
                ),
                p(
                    "chef-de-projet",
                    "Chef de projet",
                    &[
                        VoirDossiers,
                        CreerDossier,
                        Devis,
                        EnvoyerDevis,
                        Achats,
                        VoirCatalogue,
                        Prospection,
                    ],
                ),
                p(
                    "membre",
                    "Membre",
                    &[VoirDossiers, VoirCatalogue, Prospection, PistesDesAutres],
                ),
                p("stagiaire", "Stagiaire", &[VoirDossiers, Prospection]),
            ],
            modifie: 0,
        }
    }

    pub fn regles(&self) -> bool {
        !self.profils.is_empty()
    }

    /// Le profil d'une personne : le sien, sinon celui par défaut.
    pub fn de(&self, q: Qui) -> Option<&Profil> {
        self.profils
            .iter()
            .find(|p| parmi(&p.personnes, q))
            .or_else(|| self.profils.iter().find(|p| p.id == self.defaut))
    }

    /// Une personne n'a qu'un profil.
    pub fn donner(&mut self, p: &Personnel, profil: &str) {
        for x in &mut self.profils {
            x.personnes
                .retain(|y| !y.qui().est(&p.nom, p.id.as_deref()));
            // Le profil par défaut n'a pas besoin de nommer qui l'a.
            if x.id == profil && x.id != self.defaut {
                x.personnes.push(p.clone());
            }
        }
    }

    /// Un profil de plus, parti de celui par défaut.
    pub fn ajouter(&mut self, id: String, nom: &str) {
        let droits = self
            .profils
            .iter()
            .find(|p| p.id == self.defaut)
            .map(|p| p.droits.clone())
            .unwrap_or_default();
        self.profils.push(Profil {
            id,
            nom: nom.trim().to_owned(),
            droits,
            personnes: vec![],
        });
    }

    /// Retire un profil ; ses personnes passent à celui par défaut, qui ne se retire pas.
    pub fn retirer(&mut self, profil: &str) {
        if profil != self.defaut {
            self.profils.retain(|p| p.id != profil);
        }
    }

    pub fn basculer(&mut self, profil: &str, d: Droit) {
        if let Some(p) = self.profils.iter_mut().find(|p| p.id == profil)
            && !p.droits.remove(&d)
        {
            p.droits.insert(d);
        }
    }
}

impl Base {
    /// Les droits de la personne connectée.
    pub fn mes_droits(&self, admin: bool) -> BTreeSet<Droit> {
        if admin {
            return Droit::tous().collect();
        }
        if !self.profils.regles() {
            return Droit::sans_profil();
        }
        self.profils
            .de(self.qui())
            .map(|p| p.droits.clone())
            .unwrap_or_default()
    }

    /// `admin` : vérifié par l'app auprès de l'organisation.
    pub fn regler_profils(
        &mut self,
        admin: bool,
        f: impl FnOnce(&mut Profils),
        quand: i64,
    ) -> Result<(), Refus> {
        if !admin {
            return Err(Refus::Champ("Réservé aux administrateurs.".into()));
        }
        if !self.profils.regles() {
            self.profils = Profils::proposes();
        }
        f(&mut self.profils);
        self.profils.modifie = quand;
        let p = self.profils.clone();
        self.noter_fiche(&p);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quelqu_un(nom: &str) -> Personnel {
        Personnel {
            nom: nom.into(),
            id: Some(format!("id-{nom}")),
        }
    }

    fn base(nom: &str) -> Base {
        Base {
            moi: nom.into(),
            moi_id: Some(format!("id-{nom}")),
            ..Default::default()
        }
    }

    #[test]
    fn rien_de_regle_le_travail_reste_ouvert() {
        let v = base("Léa").mes_droits(false);
        assert!(v.contains(&Devis) && v.contains(&Facturer) && !v.contains(&Catalogue));
    }

    #[test]
    fn un_profil_par_personne_et_un_par_defaut() {
        let mut b = base("Léa");
        assert!(b.regler_profils(false, |_| {}, 1).is_err());
        let lea = quelqu_un("Léa");
        b.regler_profils(true, |p| p.donner(&lea, "facturation"), 1)
            .unwrap();
        let v = b.mes_droits(false);
        assert!(v.contains(&Facturer) && !v.contains(&Prospection));
        assert!(
            Droit::tous().all(|d| b.mes_droits(true).contains(&d)),
            "un administrateur garde tout"
        );
        b.regler_profils(true, |p| p.donner(&lea, "commercial"), 2)
            .unwrap();
        assert_eq!(
            b.profils
                .profils
                .iter()
                .filter(|p| !p.personnes.is_empty())
                .count(),
            1
        );
        // Qui n'est nommé nulle part a le profil par défaut.
        b.regler_profils(true, |p| p.donner(&lea, "membre"), 3)
            .unwrap();
        assert!(b.profils.profils.iter().all(|p| p.personnes.is_empty()));
        assert!(!b.mes_droits(false).contains(&Devis));
        b.regler_profils(true, |p| p.basculer("membre", Devis), 4)
            .unwrap();
        assert!(b.mes_droits(false).contains(&Devis));
    }

    #[test]
    fn un_droit_inconnu_se_relit() {
        let v: BTreeSet<Droit> = serde_json::from_str(r#"["devis","plus_tard"]"#).unwrap();
        assert!(v.contains(&Devis) && v.contains(&Inconnu));
        assert!(Droit::tous().all(|d| d != Inconnu));
    }
}
