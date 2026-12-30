//! Un export inventé de l'ancien logiciel, aux mêmes colonnes et aux mêmes formes que le vrai :
//! pour les essais, et pour la démonstration. Aucun nom, montant ni titre réel.

use crate::anciens::titres;
use crate::jours::{days, ymd};
use std::fmt::Write;

/// Une suite toujours pareille.
struct De(u64);
impl De {
    fn tirer(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % n
    }
}

const ACTIVITES: [(&str, &str); 8] = [
    ("Cadreur", "Tournage"),
    ("Ingénieur du son", "Tournage"),
    ("Location caméra", "Matériel"),
    ("Montage", "Post-production"),
    ("Étalonnage", "Post-production"),
    ("Motion design", "Post-production"),
    ("Conception", "Conseil"),
    ("Déplacement", "Frais"),
];

fn euros(c: i64) -> String {
    let s = if c < 0 { "-" } else { "" };
    format!("{s}{},{:02}", c.abs() / 100, c.abs() % 100)
}

fn jour(d: i64) -> String {
    let (a, m, j) = ymd(d);
    format!("{j:02}/{m:02}/{a}")
}

struct Ecrit<'a> {
    genre: &'a str,
    numero: String,
    date: i64,
    sorte: &'a str,
    vente: i64,
    cout: i64,
    pointage: String,
    etat: String,
}

/// `n` dossiers, de 2011 à la fin de 2026 ; les derniers sont encore ouverts.
pub fn exemple(n: u32) -> String {
    let mut de = De(7);
    let mut o = titres();
    o.push('\n');
    let (debut, fin) = (days(2011, 1, 10), days(2026, 12, 1));
    let mut serie = (0, 0);
    let mut factures = vec![];
    for i in 0..n {
        let depart = debut + (fin - debut) * i64::from(i) / i64::from(n);
        let client = de.tirer(40) + 1;
        let ouvert = i + 1 + n / 60 >= n;
        let devis = 10_000 + i;
        let mut lignes = vec![];
        for _ in 0..2 + de.tirer(7) {
            let a = de.tirer(8) as usize;
            let vente = (de.tirer(300) as i64 + 20) * 1_000 + de.tirer(100) as i64;
            lignes.push((a, vente));
        }
        let mut ecrire = |e: Ecrit, a: usize, de: &mut De| {
            let achat = e.sorte != "Vente";
            let fournisseur = de.tirer(30) + 1;
            let studio = ("Studio Exemple".to_owned(), "Camille Exemple".to_owned());
            let tiers = if achat {
                (
                    format!("Fournisseur Exemple {fournisseur}"),
                    format!("Personne Exemple {fournisseur}"),
                )
            } else {
                (
                    format!("Client Exemple {client}"),
                    format!("Contact Exemple {client}"),
                )
            };
            let (em, dest) = if achat && e.genre != "Cmd" {
                (tiers, studio)
            } else {
                (studio, tiers)
            };
            let texte = match de.tirer(6) {
                0 => "Deux jours sur place, matériel compris...".to_owned(),
                1 => format!(
                    "{:.<79}...",
                    "Un descriptif trop long pour la case, que l'export coupe "
                ),
                _ => String::new(),
            };
            let cases = [
                format!("{:04}", 2_500 + i),
                format!("Client Exemple {client}"),
                format!("Projet Exemple {}", i + 1),
                e.genre.to_owned(),
                e.numero,
                jour(e.date),
                if matches!(e.genre, "Dev" | "Cmd") {
                    "Budget"
                } else {
                    "Réalisé"
                }
                .to_owned(),
                ACTIVITES[a].0.to_owned(),
                ACTIVITES[a].1.to_owned(),
                euros(e.vente),
                euros(e.cout),
                euros(if e.sorte == "Coût interne" {
                    e.cout
                } else {
                    0
                }),
                "1".to_owned(),
                "0".to_owned(),
                "1,0000".to_owned(),
                "0,00".to_owned(),
                jour(e.date + 20),
                if ouvert {
                    "(sans date)".to_owned()
                } else {
                    jour(e.date + 25)
                },
                e.sorte.to_owned(),
                em.0,
                em.1,
                dest.0,
                dest.1,
                e.pointage,
                e.etat,
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                "1".to_owned(),
                texte,
                String::new(),
                if ouvert { "" } else { "Archivé" }.to_owned(),
                String::new(),
                String::new(),
            ];
            let _ = writeln!(o, "{}", cases.join("\t"));
        };
        for (a, vente) in &lignes {
            ecrire(
                Ecrit {
                    genre: "Dev",
                    numero: devis.to_string(),
                    date: depart,
                    sorte: "Vente",
                    vente: *vente,
                    cout: vente / 3,
                    pointage: String::new(),
                    etat: "Facturé".into(),
                },
                *a,
                &mut de,
            );
        }
        // Les achats : une commande, puis sa facture au même montant.
        for (k, (a, vente)) in lignes.iter().enumerate().skip(1).step_by(2) {
            for (genre, plus) in [("Cmd", 5), ("FcA", 30)] {
                ecrire(
                    Ecrit {
                        genre,
                        numero: format!("{}", 1_000 + i * 10 + k as u32),
                        date: depart + plus,
                        sorte: "Achat",
                        vente: 0,
                        cout: vente * 2 / 5,
                        pointage: format!("Dev{devis}"),
                        etat: format!("non réglées {}", jour(depart + plus + 30)),
                    },
                    *a,
                    &mut de,
                );
            }
        }
        for (genre, sorte, numero) in [
            ("Cmi", "Coût interne", (3_000 + i).to_string()),
            ("AJA", "Achat", String::new()),
        ] {
            if de.tirer(3) == 0 {
                ecrire(
                    Ecrit {
                        genre,
                        numero,
                        date: depart + 12,
                        sorte,
                        vente: 0,
                        cout: 25_500,
                        pointage: String::new(),
                        etat: "Livré".into(),
                    },
                    3,
                    &mut de,
                );
            }
        }
        // Les plus récents ne sont pas encore facturés.
        if !ouvert || i % 2 == 0 {
            factures.push((depart + 40, i, client, devis, lignes));
        }
    }
    // Numérotées dans l'ordre de leur date : une série par exercice, sans trou.
    let mut fin_de_fichier = String::new();
    for (date, i, client, devis, lignes) in factures {
        let (a, m, _) = ymd(date);
        let annee = if m >= 11 { a } else { a - 1 };
        serie = if serie.0 == annee {
            (annee, serie.1 + 1)
        } else {
            (annee, 1)
        };
        let avoir = i % 37 == 5;
        for (a, vente) in lignes {
            let vente = if avoir { -vente } else { vente };
            let ouvert = i + 1 + n / 60 >= n;
            let cases = [
                format!("{:04}", 2_500 + i),
                format!("Client Exemple {client}"),
                format!("Projet Exemple {}", i + 1),
                "FcV".to_owned(),
                format!("{:02}{:04}", annee % 100, serie.1),
                jour(date),
                "Réalisé".to_owned(),
                ACTIVITES[a].0.to_owned(),
                ACTIVITES[a].1.to_owned(),
                euros(vente),
                "0,00".to_owned(),
                "0,00".to_owned(),
                "1".to_owned(),
                "0".to_owned(),
                "1,0000".to_owned(),
                "0,00".to_owned(),
                jour(date),
                jour(date),
                "Vente".to_owned(),
                "Studio Exemple".to_owned(),
                "Camille Exemple".to_owned(),
                format!("Client Exemple {client}"),
                format!("Contact Exemple {client}"),
                format!("Dev{devis}"),
                format!("non réglées {}", jour(date + 30)),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                "1".to_owned(),
                String::new(),
                String::new(),
                if ouvert { "" } else { "Archivé" }.to_owned(),
                String::new(),
                String::new(),
            ];
            let _ = writeln!(fin_de_fichier, "{}", cases.join("\t"));
        }
    }
    o + &fin_de_fichier
}
