//! Jeu d'essai fictif (aucune donnée réelle), daté par rapport au jour donné.

use crate::Base;
use crate::model::*;
use crate::rules::{jour_de, jours};

const PRENOMS: [&str; 24] = [
    "Claire", "Hugo", "Léa", "Marc", "Inès", "Thomas", "Nora", "Julien", "Sophie", "Paul",
    "Camille", "Louis", "Manon", "Antoine", "Chloé", "Lucas", "Emma", "Hélène", "Bastien", "Sarah",
    "Victor", "Alice", "Rémi", "Jade",
];
const NOMS: [&str; 24] = [
    "Duval", "Marchand", "Fontaine", "Blanchet", "Carré", "Vidal", "Benali", "Roche", "Lambert",
    "Rousset", "Perrin", "Garnier", "Morel", "Fabre", "Giraud", "Mercier", "Leroy", "Dumas",
    "Colin", "Brunet", "Gauthier", "Renaud", "Masson", "Picard",
];
const SOCIETES: [(&str, &str, &str); 16] = [
    ("Atelier Lumen", "Lyon", "Luminaires"),
    ("Transports Orion", "Grenoble", "Logistique"),
    ("Groupe Ardéa", "Annecy", "Immobilier"),
    ("Domaine Vallin", "Mâcon", "Vins"),
    ("Studio Oka", "Lyon", "Design"),
    ("Fromagerie Alba", "Chambéry", "Agroalimentaire"),
    ("Thermes d'Ys", "Aix-les-Bains", "Bien-être"),
    ("Roche Menuiserie", "Villeurbanne", "Artisanat"),
    ("Maison Vercelle", "Lyon", "Mode"),
    ("Brasserie des Combes", "Bourg-en-Bresse", "Boissons"),
    ("Coopérative Alpéa", "Albertville", "Agriculture"),
    ("Clinique du Parc", "Saint-Étienne", "Santé"),
    ("Éditions Corail", "Lyon", "Édition"),
    ("Optique Mirabelle", "Valence", "Commerce"),
    ("Hôtel Belvédère", "Chamonix", "Hôtellerie"),
    ("Nova Robotique", "Grenoble", "Industrie"),
];
const POSTES: [&str; 8] = [
    "Directrice communication",
    "Responsable marketing",
    "Directeur général",
    "Fondatrice",
    "Directeur marketing",
    "Responsable de la marque",
    "Président",
    "Chargée de communication",
];
pub const EQUIPE: [&str; 5] = ["le propriétaire", "une personne de l'équipe", "une personne de l'équipe", "une personne de l'équipe", "l'administration"];

/// Remplit une base vide.
pub fn remplir(b: &mut Base, maintenant: i64) {
    let jour = 86_400_000i64;
    let today = jours(&jour_de(maintenant)).unwrap_or(0);
    let date = |delta: i64| jour_de((today + delta) * jour);
    let t = maintenant;
    let marques: Vec<String> = [
        ("Alunites", "https://www.alunites.com", "#8889b0"),
        ("Cadence", "https://cadence.alunites.com", "#56c8d8"),
        ("espècehumaine", "https://www.espece-humaine.com", "#7fd6a3"),
        ("Superficiel", "https://superficiel.film", "#f3aa55"),
    ]
    .iter()
    .map(|(n, s, c)| {
        b.enregistrer_marque(
            Marque {
                nom: (*n).into(),
                site: (*s).into(),
                couleur: (*c).into(),
                ..Default::default()
            },
            t,
        )
    })
    .collect();
    let societes: Vec<String> = SOCIETES
        .iter()
        .map(|(n, v, s)| {
            b.enregistrer_societe(
                Societe {
                    nom: (*n).into(),
                    ville: (*v).into(),
                    secteur: (*s).into(),
                    ..Default::default()
                },
                t,
            )
            .unwrap_or_default()
        })
        .collect();
    let statuts = [
        Statut::AInviter,
        Statut::AInviter,
        Statut::Invitee,
        Statut::Invitee,
        Statut::Invitee,
        Statut::Connectee,
        Statut::Connectee,
        Statut::EnDiscussion,
    ];
    for i in 0..40usize {
        let p = b
            .enregistrer_personne(
                Personne {
                    prenom: PRENOMS[i % 24].into(),
                    nom: NOMS[(i * 7 + 3 + (i / 24) * 5) % 24].into(),
                    poste: POSTES[i % 8].into(),
                    societe: Some(societes[i % 16].clone()),
                    email: format!("contact{i}@exemple.test"),
                    linkedin: format!("https://www.linkedin.com/in/exemple-{i}-demo"),
                    ..Default::default()
                },
                t,
            )
            .unwrap_or_default();
        let statut = statuts[i % statuts.len()];
        let echeance = match i % 5 {
            0 => Some(date(0)),
            1 => Some(date(-(i as i64 % 4) - 1)),
            2 => Some(date(3)),
            _ => None,
        };
        let message = if matches!(statut, Statut::Connectee) {
            format!(
                "Merci pour l'ajout, {}. Votre actualité récente m'a frappé : c'est exactement le sujet sur lequel nous accompagnons des maisons comme la vôtre. Un café de vingt minutes en janvier ?",
                PRENOMS[i % 24]
            )
        } else {
            String::new()
        };
        let _ = b.nouvelle_piste(
            Piste {
                personne: p,
                marque: marques[i % 4].clone(),
                statut,
                responsable: EQUIPE[i % 3].into(),
                envoi: if i % 2 == 0 {
                    "une personne de l'équipe".into()
                } else {
                    EQUIPE[i % 3].into()
                },
                action: match statut {
                    Statut::AInviter => "Inviter".into(),
                    Statut::Invitee => "Relancer l'invitation".into(),
                    Statut::Connectee => "Message 2".into(),
                    _ => "Proposer un rendez-vous".into(),
                },
                echeance,
                message,
                ..Default::default()
            },
            t - (40 - i as i64) * jour,
        );
    }
    // Dossiers : avant-vente, signé, en production, payé.
    let dossiers = [
        (
            "Film de marque",
            9usize,
            60u8,
            Etape::AvantVente,
            -9i64,
            1_840_000i64,
        ),
        (
            "Campagne printemps",
            8,
            80,
            Etape::AvantVente,
            -9,
            2_480_000,
        ),
        ("Identité Oka", 4, 30, Etape::AvantVente, -2, 950_000),
        ("Rapport annuel", 11, 100, Etape::Production, -40, 1_200_000),
        ("Salon Eurexpo", 1, 100, Etape::Signe, -20, 3_100_000),
        ("Site Ardéa", 2, 100, Etape::Paye, -120, 1_450_000),
    ];
    for (titre, soc, proba, etape, age, prix) in dossiers {
        let contact = b
            .personnes
            .values()
            .find(|p| p.societe.as_deref() == Some(societes[soc].as_str()))
            .map(|p| p.id.clone());
        let Ok(d) = b.ouvrir_dossier(
            Dossier {
                titre: titre.into(),
                societe: Some(societes[soc].clone()),
                contact,
                marque: Some(marques[soc % 4].clone()),
                responsable: "le propriétaire".into(),
                probabilite: proba,
                signature_visee: Some(date(7)),
                action: "Relancer".into(),
                echeance: Some(date(if etape == Etape::AvantVente { 1 } else { 10 })),
                ..Default::default()
            },
            None,
            t + age * jour,
        ) else {
            continue;
        };
        if let Ok(v) = b.nouveau_devis(&d, t + age * jour) {
            if let Some(dv) = b.devis.get(&v).cloned() {
                let mut dv = dv;
                dv.date = date(age);
                dv.lignes = vec![
                    Ligne {
                        libelle: "Conception et direction artistique".into(),
                        quantite: 300,
                        unite: "jour".into(),
                        prix: prix * 30 / 100 / 3,
                        tva: 2000,
                    },
                    Ligne {
                        libelle: "Production".into(),
                        quantite: 100,
                        unite: "forfait".into(),
                        prix: prix * 70 / 100,
                        tva: 2000,
                    },
                ];
                let _ = b.modifier_devis(dv, t + age * jour);
            }
            let _ = b.changer_etat_devis(&v, EtatDevis::Envoye, t + age * jour);
            if etape != Etape::AvantVente {
                let _ = b.changer_etat_devis(&v, EtatDevis::Signe, t + (age + 3) * jour);
            }
        }
        if let Some(dd) = b.dossiers.get(&d).cloned() {
            let mut dd = dd;
            dd.etape = etape;
            dd.probabilite = proba;
            let _ = b.modifier_dossier(dd, t);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn jeu_coherent() {
        let mut b = crate::Base::default();
        super::remplir(&mut b, 1_797_000_000_000);
        assert_eq!(b.marques.len(), 4);
        assert_eq!(b.personnes.len(), 40);
        assert_eq!(b.pistes.len(), 40);
        assert_eq!(b.dossiers.len(), 6);
        let mut nums: Vec<u32> = b.dossiers.values().map(|d| d.numero).collect();
        nums.sort();
        assert_eq!(nums, (6000..6006).collect::<Vec<_>>());
        assert!(b.devis.values().all(|d| crate::money::totaux(d).ht > 0));
    }
}
