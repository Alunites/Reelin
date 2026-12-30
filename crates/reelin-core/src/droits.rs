//! Ce que chaque profil peut faire dans Reelin (maquette « Administration »), fiche unique
//! `r.profiles`.
//!
//! Un administrateur de l'organisation a tous les droits. Tant que rien n'est réglé, les autres
//! ont ceux d'un chef de projet. Ces droits, comme le périmètre de chacun, sont tenus par l'app :
//! ce que le serveur garantit, ce sont les espaces donnés à chacun.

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
    VoirFactures,
    Facturer,
    Paiements,
    VoirCatalogue,
    Catalogue,
    Marges,
    Prospection,
    PistesDesAutres,
    Ia,
    DonnerObjectifs,
    Pilotage,
    Objectifs,
    Marques,
    /// Donné à une personne, hors de son profil ; `Marges` le comprend.
    MargesAnciens,
    /// Écrit par une version plus récente.
    #[serde(other)]
    Inconnu,
}

use Droit::*;

/// Un droit, son nom, et ce qu'il ouvre.
pub type Libelle = (Droit, &'static str, &'static str);

/// Les droits, groupés comme à l'écran.
pub const GROUPES: [(&str, &[Libelle]); 6] = [
    (
        "Dossiers",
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
        ],
    ),
    (
        "Facturation",
        &[
            (
                VoirFactures,
                "Voir facturé, encaissé, à payer",
                "Listes côté client et côté fournisseurs, trésorerie",
            ),
            (
                Facturer,
                "Émettre une facture",
                "Factures, avoirs, relances, dépôt sur la plateforme agréée",
            ),
            (Paiements, "Noter un paiement reçu", ""),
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
            (
                Ia,
                "Utiliser l'IA de l'organisation",
                "Chercher, trier et écrire : c'est payant, dans la limite des plafonds",
            ),
            (
                DonnerObjectifs,
                "Donner un objectif à un collègue",
                "Se fixer un objectif à soi-même est toujours possible. Un objectif n'est montré qu'à la personne qui le suit et à celle qui l'a donné",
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
        CHEF_DE_PROJET.iter().copied().collect()
    }
    /// Il ne s'exerce qu'avec le droit d'écrire sur le serveur.
    pub fn ecrit(self) -> bool {
        !matches!(
            self,
            VoirDossiers
                | VoirFactures
                | VoirCatalogue
                | Marges
                | MargesAnciens
                | PistesDesAutres
                | Pilotage
                | Inconnu
        )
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

/// Ce qu'une personne voit, quand ce n'est pas toute l'entreprise : les dossiers de ces marques, et
/// ces dossiers-là. Rien de choisi : aucun dossier, sauf ceux dont elle est responsable.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Perimetre {
    pub personne: Personnel,
    pub marques: BTreeSet<String>,
    /// Les identifiants de leurs pages.
    pub dossiers: BTreeSet<String>,
}

const CHEF_DE_PROJET: [Droit; 6] = [
    VoirDossiers,
    CreerDossier,
    Devis,
    EnvoyerDevis,
    Achats,
    VoirCatalogue,
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profils {
    pub id: String,
    pub profils: Vec<Profil>,
    /// Le profil de qui n'est nommé nulle part.
    pub defaut: String,
    /// Les personnes qui ne voient pas toute l'entreprise.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub perimetres: Vec<Perimetre>,
    /// Qui voit les coûts et marges des anciens dossiers sans voir ceux d'aujourd'hui.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marges_anciens: Vec<Personnel>,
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
    /// Les profils de départ, avant tout réglage. Qui n'est nommé nulle part n'a accès qu'à sa
    /// journée et aux contacts : la production ne suit pas les dossiers.
    pub fn proposes() -> Profils {
        let p = |id: &str, nom: &str, plus: &[Droit]| Profil {
            id: id.into(),
            nom: nom.into(),
            droits: CHEF_DE_PROJET.iter().chain(plus).copied().collect(),
            personnes: vec![],
        };
        Profils {
            id: "profils".into(),
            defaut: "studio".into(),
            profils: vec![
                p(
                    "direction",
                    "Direction",
                    &[
                        VoirFactures,
                        Catalogue,
                        Marges,
                        Prospection,
                        PistesDesAutres,
                        Ia,
                        DonnerObjectifs,
                        Pilotage,
                        Objectifs,
                        Marques,
                    ],
                ),
                p(
                    "daf",
                    "DAF",
                    &[
                        VoirFactures,
                        Facturer,
                        Paiements,
                        Marges,
                        Pilotage,
                        Objectifs,
                    ],
                ),
                p(
                    "chef-de-pole",
                    "Chef de pôle",
                    &[
                        VoirFactures,
                        Marges,
                        Prospection,
                        PistesDesAutres,
                        Ia,
                        DonnerObjectifs,
                        Pilotage,
                    ],
                ),
                p("chef-de-projet", "Chef de projet", &[]),
                Profil {
                    droits: BTreeSet::new(),
                    ..p("studio", "Studio", &[])
                },
            ],
            perimetres: vec![],
            marges_anciens: vec![],
            modifie: 0,
        }
    }

    /// Reprend les profils de départ. Chacun garde le sien quand il y est encore, et son périmètre.
    pub fn reprendre(&mut self) {
        let avant = std::mem::replace(self, Profils::proposes());
        for x in avant.profils {
            for q in &x.personnes {
                self.donner(q, &x.id);
            }
        }
        self.perimetres = avant.perimetres;
        self.marges_anciens = avant.marges_anciens;
    }

    /// Ce que la personne voit ; `None` : toute l'entreprise.
    pub fn perimetre(&self, q: Qui) -> Option<&Perimetre> {
        self.perimetres
            .iter()
            .find(|x| x.personne.qui().est(q.nom, q.id))
    }

    /// Règle ce que la personne voit ; `None` : toute l'entreprise.
    pub fn borner(&mut self, p: &Personnel, f: impl FnOnce(&mut Perimetre) -> Option<()>) {
        let mut x = self.perimetre(p.qui()).cloned().unwrap_or_default();
        x.personne = p.clone();
        let garde = f(&mut x).is_some();
        self.perimetres
            .retain(|y| !y.personne.qui().est(&p.nom, p.id.as_deref()));
        if garde {
            self.perimetres.push(x);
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
        let mut d = self
            .profils
            .de(self.qui())
            .map(|p| p.droits.clone())
            .unwrap_or_default();
        if parmi(&self.profils.marges_anciens, self.qui()) {
            d.insert(MargesAnciens);
        }
        d
    }

    /// Si ce dossier est dans le périmètre de la personne connectée.
    pub fn dossier_permis(&self, page: &str) -> bool {
        self.profils.perimetre(self.qui()).is_none_or(|p| {
            p.dossiers.contains(page)
                || self
                    .dossiers
                    .get(page)
                    .and_then(|d| d.marque.as_ref())
                    .is_some_and(|m| p.marques.contains(m))
        })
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
    fn rien_de_regle_chacun_suit_ses_dossiers() {
        let v = base("Léa").mes_droits(false);
        assert!(v.contains(&Devis) && v.contains(&Achats));
        assert!(!v.contains(&Facturer) && !v.contains(&Prospection) && !v.contains(&Ia));
    }

    /// La case « anciens dossiers » s'ajoute au profil, sans ouvrir les marges d'aujourd'hui.
    #[test]
    fn les_marges_des_anciens_dossiers_se_donnent_a_une_personne() {
        let mut b = base("Léa");
        let coche = |p: &mut Profils| {
            crate::prospection::Droits::basculer(&mut p.marges_anciens, &quelqu_un("Léa"))
        };
        b.regler_profils(true, coche, 1).unwrap();
        let v = b.mes_droits(false);
        assert!(v.contains(&MargesAnciens) && !v.contains(&Marges));
        b.regler_profils(true, Profils::reprendre, 2).unwrap();
        assert!(b.mes_droits(false).contains(&MargesAnciens));
        b.regler_profils(true, coche, 3).unwrap();
        assert!(!b.mes_droits(false).contains(&MargesAnciens));
    }

    #[test]
    fn un_profil_par_personne_et_un_par_defaut() {
        let mut b = base("Léa");
        assert!(b.regler_profils(false, |_| {}, 1).is_err());
        let lea = quelqu_un("Léa");
        b.regler_profils(true, |p| p.donner(&lea, "daf"), 1)
            .unwrap();
        let v = b.mes_droits(false);
        assert!(v.contains(&Paiements) && !v.contains(&Prospection));
        assert!(
            Droit::tous().all(|d| b.mes_droits(true).contains(&d)),
            "un administrateur garde tout"
        );
        b.regler_profils(true, |p| p.donner(&lea, "chef-de-pole"), 2)
            .unwrap();
        assert_eq!(
            b.profils
                .profils
                .iter()
                .filter(|p| !p.personnes.is_empty())
                .count(),
            1
        );
        // Qui n'est nommé nulle part a le profil par défaut : aucun dossier.
        b.regler_profils(true, |p| p.donner(&lea, "studio"), 3)
            .unwrap();
        assert!(b.profils.profils.iter().all(|p| p.personnes.is_empty()));
        assert!(b.mes_droits(false).is_empty());
        b.regler_profils(true, |p| p.basculer("studio", VoirDossiers), 4)
            .unwrap();
        assert!(b.mes_droits(false).contains(&VoirDossiers));
    }

    #[test]
    fn un_perimetre_par_marque_ou_par_dossier() {
        let mut b = base("Léa");
        for (id, marque) in [("d1", Some("m1")), ("d2", Some("m2")), ("d3", None)] {
            b.dossiers.insert(
                id.into(),
                crate::Dossier {
                    id: id.into(),
                    marque: marque.map(Into::into),
                    ..Default::default()
                },
            );
        }
        let vus = |b: &Base| ["d1", "d2", "d3"].map(|d| b.dossier_permis(d));
        assert_eq!(vus(&b), [true; 3], "toute l'entreprise");
        let lea = quelqu_un("Léa");
        // Rien de choisi : rien à voir.
        b.regler_profils(
            true,
            |p| {
                p.donner(&lea, "daf");
                p.borner(&lea, |_| Some(()))
            },
            1,
        )
        .unwrap();
        assert_eq!(vus(&b), [false; 3]);
        b.regler_profils(
            true,
            |p| {
                p.borner(&lea, |x| {
                    x.marques.insert("m1".into());
                    x.dossiers.insert("d3".into());
                    Some(())
                })
            },
            2,
        )
        .unwrap();
        assert_eq!(vus(&b), [true, false, true]);
        b.regler_profils(true, Profils::reprendre, 3).unwrap();
        assert_eq!(vus(&b), [true, false, true], "gardé");
        assert_eq!(b.profils.de(b.qui()).unwrap().id, "daf");
        b.regler_profils(true, |p| p.borner(&lea, |_| None), 4)
            .unwrap();
        assert_eq!(vus(&b), [true; 3]);
    }

    #[test]
    fn un_droit_inconnu_se_relit() {
        let v: BTreeSet<Droit> = serde_json::from_str(r#"["devis","plus_tard"]"#).unwrap();
        assert!(v.contains(&Devis) && v.contains(&Inconnu));
        assert!(Droit::tous().all(|d| d != Inconnu));
    }
}
