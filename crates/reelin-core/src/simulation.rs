//! Une IA simulée pour le bac à sable : des réponses fictives, au format d'une vraie IA, sans
//! réseau ni dépense. Elle sert à essayer tout le parcours avant d'avoir une clé.

use crate::ia::Requete;
use serde_json::{Value, json};

/// Le « modèle » d'un branchement simulé.
pub const MODELE: &str = "simulation";

const SOCIETES: [(&str, &str, &str, &str); 9] = [
    (
        "Maison Exemple",
        "Hôtellerie",
        "Lyon",
        "Ouvre un deuxième lieu au printemps",
    ),
    (
        "Exemple Mobilité",
        "Transports",
        "Lille",
        "Renouvelle son identité cette année",
    ),
    (
        "Brasserie Fictive",
        "Boissons",
        "Nantes",
        "Lance une gamme sans alcool",
    ),
    (
        "Musée Imaginaire",
        "Culture",
        "Paris",
        "Prépare une exposition itinérante",
    ),
    (
        "Exemple Santé",
        "Santé",
        "Toulouse",
        "Recrute cent personnes",
    ),
    (
        "Fictive Énergie",
        "Énergie",
        "Grenoble",
        "Publie son premier rapport d'impact",
    ),
    (
        "Atelier Témoin",
        "Mobilier",
        "Bordeaux",
        "Participe à un salon en mars",
    ),
    (
        "Banque Modèle",
        "Finance",
        "Rennes",
        "Lance une application pour les jeunes",
    ),
    (
        "Exemple Montagne",
        "Tourisme",
        "Annecy",
        "Change de positionnement pour l'été",
    ),
];
const PERSONNES: [(&str, &str, &str); 6] = [
    ("Inès", "Témoin", "Directrice de la communication"),
    ("Hugo", "Fictif", "Responsable marketing"),
    ("Salomé", "Exemplaire", "Directrice de marque"),
    ("Marius", "Modèle", "Responsable événementiel"),
    ("Aïcha", "Specimen", "Cheffe de projet éditorial"),
    ("Rémi", "Essai", "Directeur général"),
];

/// La réponse, en JSON comme le format demandé.
pub fn repondre(r: &Requete) -> String {
    let demande = r.format["properties"]
        .as_object()
        .and_then(|p| p.keys().next().cloned())
        .unwrap_or_default();
    let v = match demande.as_str() {
        "societes" => match r
            .texte
            .strip_prefix("Fais le dossier")
            .and_then(entre_guillemets)
        {
            Some(nom) => json!({"societes": [societe(nom, SOCIETES[0], true)]}),
            None => json!({"societes": SOCIETES
                .iter()
                .filter(|s| !r.texte.contains(s.0))
                .take(4)
                .map(|s| societe(s.0, *s, false))
                .collect::<Vec<_>>()}),
        },
        "contacts" => {
            let nom = entre_guillemets(&r.texte).unwrap_or_default();
            // Toujours les mêmes personnes pour une société, d'autres pour la suivante.
            let depart = nom.bytes().map(usize::from).sum::<usize>();
            let v: Vec<Value> = (0..3)
                .map(|i| {
                    let (prenom, n, poste) = PERSONNES[(depart + i) % PERSONNES.len()];
                    json!({"prenom": prenom, "nom": n, "poste": poste, "linkedin": "",
                        "source": "https://example.com/equipe", "raison": "Réponse simulée",
                        "priorite": (["A", "B", "C"][i])})
                })
                .collect();
            json!({"contacts": v})
        }
        "message" => json!({"message": "Bonjour, votre actualité récente m'a donné envie de vous \
            écrire. Seriez-vous disponible pour un échange de quinze minutes ? (message simulé)"}),
        "pistes" => {
            let n = r.texte.lines().filter(|l| l.contains(" | ")).count();
            let v: Vec<Value> = (0..n)
                .map(|i| json!({"repere": i, "priorite": (["A", "B", "C"][i % 3])}))
                .collect();
            json!({"pistes": v})
        }
        _ => json!({"reponse": "Réponse simulée."}),
    };
    v.to_string()
}

fn entre_guillemets(t: &str) -> Option<&str> {
    let (_, r) = t.split_once("« ")?;
    r.split_once(" »").map(|(n, _)| n)
}

fn societe(nom: &str, s: (&str, &str, &str, &str), complet: bool) -> Value {
    json!({"nom": nom, "activite": s.1, "taille": "80 personnes", "lieu": s.2,
        "site": "https://example.com", "pourquoi": s.3,
        "source": "https://example.com/actualites", "source_date": "",
        "angle": if complet { "Un film court et sa déclinaison pour les réseaux" } else { "Un film court" },
        "prestataires": "aucun trouvé", "contre": "Société fictive : réponse simulée",
        "grande": false})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Base;
    use crate::ia::{Criteres, Demande, SocieteTrouvee, lire_contacts, lire_societes, lire_tri};

    #[test]
    fn repond_au_format_de_chaque_demande() {
        let b = Base::default();
        let chercher = |eviter: Vec<String>| {
            let d = Demande::Societes {
                criteres: Criteres::default(),
                nombre: 4,
                eviter,
            };
            lire_societes(&repondre(&d.preparer(&b))).unwrap()
        };
        let v = chercher(vec![]);
        assert_eq!(v.len(), 4);
        let suite = chercher(v.iter().map(|s| s.nom.clone()).collect());
        assert!(
            suite.iter().all(|s| !v.contains(s)),
            "jamais deux fois la même"
        );
        let d = Demande::Contacts {
            criteres: Criteres::default(),
            societe: Box::new(SocieteTrouvee {
                nom: "Maison Exemple".into(),
                ..Default::default()
            }),
            grande: false,
        };
        assert_eq!(lire_contacts(&repondre(&d.preparer(&b))).unwrap().len(), 3);
        let d = Demande::Dossier {
            criteres: Criteres::default(),
            nom: "Brasserie Fictive".into(),
        };
        let v = lire_societes(&repondre(&d.preparer(&b))).unwrap();
        assert_eq!((v.len(), v[0].nom.as_str()), (1, "Brasserie Fictive"));
        let pistes = vec![["p1".to_owned(), "Dir".into(), "S".into(), "X".into()]];
        let d = Demande::Tri {
            marque: String::new(),
            pistes: pistes.clone(),
        };
        let v = lire_tri(&repondre(&d.preparer(&b)), &pistes).unwrap();
        assert_eq!(v["p1"], "A");
    }
}
