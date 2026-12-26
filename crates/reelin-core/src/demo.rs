//! Jeu d'essai fictif (aucune donnée réelle), daté par rapport au jour donné.

use crate::Base;
use crate::model::*;
use crate::prospection::Objectif;
use crate::relations::{Rappel, Relation, Ressenti};
use crate::rules::{civil, jour_de, jours};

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
pub const EQUIPE: [&str; 5] = ["Alex", "Camille", "Sam", "Noa", "Lou"];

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
                    "Camille".into()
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
}

/// Bac à sable : garde le jeu d'essai vivant pour une démonstration (14/12/2026).
/// - Les pistes du premier membre fictif (« Alex ») passent à qui utilise l'app, s'il n'en a
///   aucune : « Ma journée » ne montre que les siennes.
/// - Les échéances sont décalées du nombre de jours écoulés depuis le dernier recalage (au
///   premier passage : depuis le jour où le jeu a été écrit, la veille de la dernière piste).
///
/// Renvoie vrai si quelque chose a changé (à enregistrer).
pub fn rafraichir(b: &mut Base, maintenant: i64) -> bool {
    let jour = 86_400_000i64;
    let today = jours(&jour_de(maintenant)).unwrap_or(0);
    let mut change = false;
    let moi = b.moi.clone();
    let pistes: Vec<Piste> = b.pistes.values().cloned().collect();
    if !moi.is_empty()
        && !EQUIPE.contains(&moi.as_str())
        && !pistes.iter().any(|p| p.responsable == moi)
    {
        for p in pistes.iter().filter(|p| p.responsable == EQUIPE[0]) {
            let mut p = p.clone();
            p.responsable = moi.clone();
            if p.envoi == EQUIPE[0] {
                p.envoi = moi.clone();
            }
            change |= b.modifier_piste(p, maintenant).is_ok();
        }
    }
    let depuis = jours(&b.reglages.jour_essai).or_else(|| {
        // Le jeu est écrit avec des pistes créées de 40 jours avant à la veille.
        b.pistes
            .values()
            .map(|p| p.cree)
            .min()
            .map(|c| jours(&jour_de(c)).unwrap_or(0) + 40)
    });
    let ecart = depuis.map(|d| today - d).unwrap_or(0);
    if ecart > 0 {
        let pistes: Vec<Piste> = b.pistes.values().cloned().collect();
        for mut p in pistes {
            let Some(e) = p.echeance.as_deref().and_then(jours) else {
                continue;
            };
            p.echeance = Some(jour_de((e + ecart) * jour));
            change |= b.modifier_piste(p, maintenant).is_ok();
        }
    }
    // Un objectif donné par un collègue : de quoi montrer « Mon tableau ».
    if b.objectifs.is_empty() && !moi.is_empty() {
        let o = Objectif {
            id: "objectif-exemple".into(),
            pour: moi.clone(),
            pour_id: b.moi_id.clone(),
            par: EQUIPE[1].into(),
            nombre: 30,
            marque: b.marques.keys().next().cloned(),
            debut: jour_de(maintenant),
            echeance: jour_de((today + 9) * jour),
            cree: maintenant,
            modifie: maintenant,
            ..Default::default()
        };
        b.noter_fiche(&o);
        b.objectifs.insert(o.id.clone(), o);
        change = true;
    }
    if !moi.is_empty() && b.societes.values().all(|s| s.relation.is_none()) {
        raconter(b, today, maintenant);
        change = true;
    }
    if b.reglages.jour_essai != jour_de(maintenant) {
        let mut r = b.reglages.clone();
        r.jour_essai = jour_de(maintenant);
        b.enregistrer_reglages(r, maintenant);
        change = true;
    }
    change
}

/// Des relations racontées, comme au démarrage d'une agence : il y a longtemps qu'on ne s'est
/// pas parlé, et Reelin n'en savait rien.
fn raconter(b: &mut Base, today: i64, maintenant: i64) {
    let mois = |n: i64| jour_de((today - n * 30) * 86_400_000)[..7].to_owned();
    let moi = b.moi.clone();
    let ce_mois = civil(today).1;
    for (nom, ville, secteur, client, ressenti, projets, silence, note, prenom) in [
        (
            "Verrerie Solane",
            "Lyon",
            "Verre",
            true,
            Ressenti::Bonne,
            3,
            14,
            "Fidèle depuis le premier film",
            "Iris",
        ),
        (
            "Festival Lueurs",
            "Annecy",
            "Culture",
            true,
            Ressenti::Bonne,
            2,
            4,
            "Décide vite",
            "Maya",
        ),
        (
            "Moulins Tavernier",
            "Mâcon",
            "Agroalimentaire",
            true,
            Ressenti::Difficile,
            4,
            20,
            "Paie en retard",
            "Basile",
        ),
        (
            "Cycles Aubrac",
            "Grenoble",
            "Sport",
            false,
            Ressenti::Correcte,
            0,
            7,
            "Un devis demandé, jamais relancé",
            "Zoé",
        ),
        (
            "Papeterie Orme",
            "Valence",
            "Commerce",
            true,
            Ressenti::Correcte,
            1,
            9,
            "",
            "",
        ),
    ] {
        let rappels = if nom == "Festival Lueurs" {
            vec![Rappel {
                titre: "Festival".into(),
                mois: (ce_mois + 1) % 12 + 1,
                avant: 3,
            }]
        } else {
            vec![]
        };
        let s = b.enregistrer_societe(
            Societe {
                nom: nom.into(),
                ville: ville.into(),
                secteur: secteur.into(),
                client,
                relation: Some(Relation {
                    ressenti: Some(ressenti),
                    projets: (projets > 0).then_some(projets),
                    dernier: Some(mois(silence)),
                    connue_de: vec![moi.clone()],
                    note: note.into(),
                    par: moi.clone(),
                    quand: maintenant,
                    rappels,
                    ..Default::default()
                }),
                ..Default::default()
            },
            maintenant,
        );
        if let (Ok(s), false) = (s, prenom.is_empty()) {
            let _ = b.enregistrer_personne(
                Personne {
                    prenom: prenom.into(),
                    nom: "Exemple".into(),
                    societe: Some(s),
                    email: "relation@exemple.test".into(),
                    ..Default::default()
                },
                maintenant,
            );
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
    }

    #[test]
    fn rafraichi_pour_moi_et_pour_aujourdhui() {
        let jour = 86_400_000i64;
        let t0 = 1_797_000_000_000;
        let mut b = crate::Base::default();
        super::remplir(&mut b, t0);
        b.moi = "Dominique".into();
        let du_jour = |b: &crate::Base, t: i64| {
            let d = crate::rules::jour_de(t);
            b.pistes
                .values()
                .filter(|p| {
                    p.responsable == "Dominique" && p.echeance.as_deref() == Some(d.as_str())
                })
                .count()
        };
        // Trois jours plus tard, sans recalage : rien pour Dominique aujourd'hui.
        assert_eq!(du_jour(&b, t0 + 3 * jour), 0);
        assert!(super::rafraichir(&mut b, t0 + 3 * jour));
        assert!(du_jour(&b, t0 + 3 * jour) > 0);
        // Une seconde fois le même jour : rien ne bouge.
        let avant: Vec<_> = b.pistes.values().map(|p| p.echeance.clone()).collect();
        super::rafraichir(&mut b, t0 + 3 * jour + 3_600_000);
        let apres: Vec<_> = b.pistes.values().map(|p| p.echeance.clone()).collect();
        assert_eq!(avant, apres);
    }
}
