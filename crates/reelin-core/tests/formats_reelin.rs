//! Formats des fiches `r.…` (décision D-57, A5) : ce que Reelin écrit sur le serveur ne doit pas
//! changer sans le vouloir. Chaque fiche, remplie de valeurs fictives, est écrite en JSON et
//! comparée à `attendus/formats-reelin.txt` ; elle doit se relire à l'identique, et une fiche vide
//! ou ancienne doit se lire avec ses valeurs par défaut.
//!
//! Régénérer (seulement quand un format change volontairement, noté dans
//! `docs/FORMATS-REELIN.md`) : `REELIN_FIGER=1 cargo test -p reelin-core --test formats_reelin`.

use reelin_core::catalogue::{Catalogue, DossierCat, Fiche as FicheCat, OptionPrix, Prix};
use reelin_core::courriel::{self, Courriel, Sens};
use reelin_core::couts::CoutInterne;
use reelin_core::droits::{Droit, Perimetre, Profil, Profils};
use reelin_core::electronique as el;
use reelin_core::export::{Contenu, Modele, Periode};
use reelin_core::ia::{
    Branchement, Cle, ContactTrouve, Criteres, Depense, Proposition, Recherche, SocieteTrouvee,
    Sort, Tache,
};
use reelin_core::ids::{ContactId, MemberId, PageId, SpaceId};
use reelin_core::importation::{Champ, Complement, Correspondances, Lot, Traduit};
use reelin_core::marges::{Accord, Correction, Estimation};
use reelin_core::prospection::{
    Consignes, Droits, Membre, Objectif, Personnel, Regles, Terme, Version,
};
use reelin_core::temps::TempsValide;
use reelin_core::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fmt::Write as _;

fn ligne<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug + Fiche>(
    r: &mut String,
    f: &T,
) {
    let v = serde_json::to_value(f).unwrap();
    writeln!(r, "{}: {}", T::SORTE, canon(&v)).unwrap();
    let relue: T = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(&relue, f, "{} relue autrement", T::SORTE);
    let vide: T = serde_json::from_str("{}").unwrap();
    writeln!(
        r,
        "{} vide: {}",
        T::SORTE,
        canon(&serde_json::to_value(&vide).unwrap())
    )
    .unwrap();
}

/// JSON aux clés triées, quel que soit l'ordre que garde `serde_json` (l'option
/// `preserve_order`, tirée par une autre crate de l'espace de travail, change l'ordre).
fn canon(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Object(m) => {
            let mut cles: Vec<&String> = m.keys().collect();
            cles.sort();
            let champs: Vec<String> = cles
                .into_iter()
                .map(|k| format!("{}:{}", serde_json::Value::String(k.clone()), canon(&m[k])))
                .collect();
            format!("{{{}}}", champs.join(","))
        }
        serde_json::Value::Array(a) => {
            format!("[{}]", a.iter().map(canon).collect::<Vec<_>>().join(","))
        }
        autre => autre.to_string(),
    }
}

/// Les fiches de Reelin rangées avec la facturation (catalogue, coût interne, temps validé).
fn facturation(r: &mut String) {
    fn relue<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(
        r: &mut String,
        sorte: &str,
        f: &T,
    ) {
        let v = serde_json::to_value(f).unwrap();
        writeln!(r, "{sorte}: {}", canon(&v)).unwrap();
        assert_eq!(&serde_json::from_value::<T>(v).unwrap(), f, "{sorte}");
        assert!(serde_json::from_str::<T>("{}").is_ok(), "{sorte} vide");
    }
    let u = uuid::Uuid::from_u128;
    let space = SpaceId(u(1));
    relue(
        r,
        "r.catalog",
        &Catalogue {
            space,
            updated: 1,
            dossiers: vec![
                DossierCat {
                    id: "d".into(),
                    nom: "Frais".into(),
                    parent: None,
                    part: Some(100),
                },
                DossierCat {
                    id: "e".into(),
                    nom: "Repas".into(),
                    parent: Some("d".into()),
                    part: None,
                },
            ],
            fiches: vec![
                FicheCat {
                    id: "a".into(),
                    code: "FRA-001".into(),
                    dossier: Some("e".into()),
                    cout: Some(2),
                    texte: "t".into(),
                    nom_en: "n".into(),
                    texte_en: "te".into(),
                    marques: vec!["M".into()],
                    archivee: true,
                    historique: vec![Prix {
                        quand: 3,
                        qui: "Camille".into(),
                        avant: None,
                        apres: Some(4),
                    }],
                    plancher: Some(5),
                    plafond: Some(6),
                    options: vec![OptionPrix {
                        nom: "Paris".into(),
                        prix: 7,
                        cout: Some(8),
                    }],
                    accords: vec![reelin_core::catalogue::PrixAccord {
                        client: Some(ContactId(u(5))),
                        nom: "Client Exemple".into(),
                        prix: 9,
                        du: Some(20_000),
                        au: Some(20_365),
                    }],
                    provision: true,
                    rang: Some(5),
                },
                FicheCat::default(),
            ],
            part_defaut: Some(75),
            remise_max: Some(1500),
        },
    );
    relue(
        r,
        "r.costs",
        &CoutInterne {
            space,
            jour: Some(9),
            sur_facture: vec![MemberId(u(2))],
            solde: Some(11),
            solde_jour: 12,
            charges: 13,
            updated: 10,
        },
    );
    relue(
        r,
        "r.reminder",
        &reelin_core::relance::Relance {
            id: u(6).to_string(),
            space,
            facture: u(7),
            jour: 14,
            niveau: reelin_core::relance::Niveau::Demeure,
            par: Some(MemberId(u(2))),
            updated: 15,
        },
    );
    relue(
        r,
        "r.past",
        &reelin_core::anciens::Tranche {
            id: u(6).to_string(),
            space,
            updated: 15,
            rang: 50,
            contenu: "deflate en base64".into(),
        },
    );
    // Le contenu d'une tranche, avant compression.
    relue(
        r,
        "r.past (contenu)",
        &reelin_core::anciens::lire(&reelin_core::anciens_exemple::exemple(1), 20_817)
            .unwrap()
            .dossiers[0],
    );
    relue(
        r,
        "r.journal",
        &reelin_core::journal::Trace {
            id: "bquote-q1--2".into(),
            space,
            sorte: "bquote".into(),
            fiche: u(7).to_string(),
            quoi: "Devis D-2027-001".into(),
            dossier: Some(u(3).to_string()),
            par: Some(MemberId(u(2))),
            geste: reelin_core::journal::Geste::Modifie,
            champs: vec![reelin_core::journal::Champ {
                nom: "État".into(),
                avant: "envoyé".into(),
                apres: "signé".into(),
            }],
            updated: 16,
        },
    );
    relue(
        r,
        "r.time",
        &TempsValide {
            space,
            dossier: PageId(u(3)),
            membre: MemberId(u(2)),
            minutes: [("a".to_string(), 420), (String::new(), 60)].into(),
            propose: 400,
            valide: 11,
            par: Some(MemberId(u(4))),
            updated: 12,
        },
    );
    // Ce que Reelin ajoute à un devis (`bquote`).
    // Et à un achat (`bpurchase`).
    relue(
        r,
        "cachet",
        &reelin_core::intermittents::Cachet {
            metier: reelin_core::intermittents::Metier::Artiste,
            brut: 30_000,
            jours: 1500,
            coef: 1700,
        },
    );
    relue(
        r,
        "estimation",
        &Estimation {
            couts: [("l".to_string(), 13)].into(),
            precises: ["l".to_string()].into(),
            fige: Some(14),
            corrections: vec![Correction {
                quand: 15,
                qui: "Camille".into(),
                ligne: "Montage".into(),
                avant: 16,
                apres: 17,
            }],
        },
    );
    relue(
        r,
        "accord",
        &Accord {
            qui: "Camille".into(),
            quand: 18,
            donne: true,
            ecarts: ["devis:2000".to_string()].into(),
        },
    );
    relue(
        r,
        "r.terms",
        &reelin_core::devises::Conditions {
            delai: Some(reelin_core::facturer::Delai {
                jours: 45,
                fin_de_mois: true,
            }),
            id: u(5).to_string(),
            space,
            pays: "GB".into(),
            regime: reelin_core::devises::RegimeTva::Hors,
            mention: "m".into(),
            devise: "GBP".into(),
            langue: "en".into(),
            updated: 3,
        },
    );
    relue(
        r,
        "deplacement",
        &reelin_core::deplacement::Deplacement {
            destination: "Lyon".into(),
            km: 900,
            veille: true,
            lignes: vec!["l".into()],
            ..Default::default()
        },
    );
    relue(
        r,
        "r.template",
        &reelin_core::modeles::ModeleDevis {
            id: "m".into(),
            space,
            nom: "Clip".into(),
            lines: vec![Default::default()],
            objet: "o".into(),
            introduction: "i".into(),
            notes: "n".into(),
            remise: 500,
            operation: Default::default(),
            deposit: 30,
            payment: "p".into(),
            cree: 1,
            updated: 2,
        },
    );
    let statut = el::Evenement {
        lu_sur: "P".into(),
        statut: el::Statut::REFUSEE,
        quand: 3,
        motif: "TVA erronée".into(),
        origine: el::Origine::Reelin,
        montant: Some(4),
        a_transmettre: true,
    };
    relue(
        r,
        "r.transmission",
        &el::Envoi {
            id: u(2).to_string(),
            space,
            facture: u(2),
            plateforme: "P".into(),
            etape: el::Etape::Confie,
            flux: "f".into(),
            empreinte: "e".into(),
            tentatives: 1,
            prochain: 5,
            erreur: "x".into(),
            historique: vec![statut.clone(), el::Evenement::default()],
            cree: 1,
            updated: 2,
        },
    );
    relue(
        r,
        "r.received",
        &el::Recue {
            id: u(3).to_string(),
            space,
            flux: "f".into(),
            plateforme: "P".into(),
            lue: el::Lue {
                numero: "F-1".into(),
                type_code: "380".into(),
                date: Some(20_000),
                echeance: Some(20_030),
                vendeur: "Fournisseur Exemple".into(),
                vendeur_siren: "900990003".into(),
                vendeur_tva: "t".into(),
                acheteur: "Example Studio".into(),
                acheteur_siren: "s".into(),
                commande: "BC-2026-0001".into(),
                devise: "EUR".into(),
                ht: 100,
                tva: 20,
                ttc: 120,
                lignes: vec![("Location".into(), 100)],
                franchise: true,
            },
            fichier: Some(("c".into(), "f.pdf".into())),
            tri: el::Tri::Acceptee,
            achat: Some(u(4)),
            historique: vec![statut],
            cree: 1,
            updated: 2,
        },
    );
}

/// Prospection assistée (L-16, L-17, 23/12/2026).
fn prospection(r: &mut String) {
    let membre = Some("00000000-0000-0000-0000-000000000007".to_string());
    let terme = Terme {
        nombre: 20,
        echeance: "2027-01-22".into(),
        mot: "Salon".into(),
        par: "Alex".into(),
        quand: 17,
    };
    ligne(
        r,
        &Objectif {
            id: "o1".into(),
            pour: "Alex".into(),
            pour_id: membre.clone(),
            par: "Camille".into(),
            par_id: membre.clone(),
            nombre: 30,
            marque: Some("m1".into()),
            cible: Some(Cible::AncienClient),
            secteur: "Bio".into(),
            zone: "Lyon".into(),
            mot: "Mot".into(),
            debut: "2027-01-11".into(),
            echeance: "2027-01-15".into(),
            proposition: Some(terme.clone()),
            avant: vec![terme],
            clos: Some(18),
            cree: 17,
            modifie: 18,
        },
    );
    ligne(
        r,
        &Membre {
            id: "alex".into(),
            nom: "Alex".into(),
            membre: membre.clone(),
            partage: true,
            premium: true,
            signature: "Alex, Studio Exemple".into(),
            modifie: 19,
        },
    );
    let personne = Personnel {
        nom: "Alex".into(),
        id: membre.clone(),
    };
    ligne(
        r,
        &Droits {
            id: "droits".into(),
            total_equipe: true,
            ias: vec![Branchement {
                id: "ia1".into(),
                nom: "Claude".into(),
                modele: "claude-opus-5-6".into(),
                plafond: 5_000,
            }],
            priorites: Tache::TOUTES.map(|t| (t, vec!["ia1".to_string()])).into(),
            plafond_personne: 1_000,
            mcp: true,
            mcp_echanges: true,
            modifie: 20,
        },
    );
    ligne(
        r,
        &Profils {
            id: "profils".into(),
            profils: vec![Profil {
                id: "membre".into(),
                nom: "Membre".into(),
                droits: Droit::tous().collect(),
                personnes: vec![Personnel {
                    nom: "Alex".into(),
                    id: membre.clone(),
                }],
            }],
            defaut: "membre".into(),
            perimetres: vec![Perimetre {
                personne,
                marques: ["m1".to_string()].into(),
                dossiers: ["d1".to_string()].into(),
            }],
            marges_anciens: vec![Personnel {
                nom: "Sam".into(),
                id: None,
            }],
            modifie: 21,
        },
    );
    ligne(
        r,
        &Regles {
            id: "regles".into(),
            pme: (2, 4),
            grande: (5, 9),
            invitation_max: 290,
            invitation_gratuit: 0,
            message_max: 600,
            relance_jours: 8,
            communes: "Vouvoyer".into(),
            marques: [(
                "m1".to_string(),
                Consignes {
                    propose: "Films".into(),
                    signaux: "Salon".into(),
                    viser: "PME".into(),
                    ton: "Simple".into(),
                    jamais: "Prix".into(),
                },
            )]
            .into(),
            courriels: [(
                "m1".to_string(),
                vec![courriel::Modele {
                    nom: "Relance".into(),
                    objet: "Suite".into(),
                    corps: "Bonjour {prénom}".into(),
                }],
            )]
            .into(),
            versions: vec![Version {
                quand: 20,
                par: "Alex".into(),
                regles: serde_json::json!({"communes": "Tutoyer"}),
            }],
            modifie: 21,
        },
    );
    ligne(
        r,
        &Cle {
            id: "ia1".into(),
            secret: "valeur-fictive".into(),
            modifie: 22,
        },
    );
    ligne(
        r,
        &Depense {
            id: "u1".into(),
            ia: "ia1".into(),
            modele: "claude-opus-5-6".into(),
            par: "Alex".into(),
            par_id: membre.clone(),
            cout: 123_456,
            quand: 23,
            modifie: 23,
        },
    );
    ligne(
        r,
        &Recherche {
            id: "r1".into(),
            titre: "Bio · Lyon".into(),
            objectif: Some("o1".into()),
            criteres: Criteres {
                marque: "m1".into(),
                cible: Some(Cible::AncienClient),
                secteur: "Bio".into(),
                zone: "Lyon".into(),
                mot: "Mot".into(),
            },
            par: "Alex".into(),
            par_id: membre,
            ia: "Claude".into(),
            propositions: vec![Proposition {
                societe: SocieteTrouvee {
                    nom: "Société Exemple".into(),
                    activite: "Épicerie".into(),
                    taille: "40".into(),
                    lieu: "Lyon".into(),
                    site: "https://example-societe.com".into(),
                    pourquoi: "Ouvre un magasin".into(),
                    source: "https://example-societe.com/presse".into(),
                    source_date: "2027-01-05".into(),
                    angle: "Film d'ouverture".into(),
                    prestataires: "Agence".into(),
                    contre: "Budget".into(),
                    grande: true,
                },
                sort: Sort::Garde,
                contacts: vec![ContactTrouve {
                    prenom: "Claire".into(),
                    nom: "EXEMPLE".into(),
                    poste: "Responsable".into(),
                    linkedin: "https://www.linkedin.com/in/exemple-demo".into(),
                    source: "https://example-societe.com/equipe".into(),
                    raison: "Communication".into(),
                    priorite: "A".into(),
                    sort: Sort::Ecarte,
                }],
                cherchee: true,
            }],
            lot: Some("i1".into()),
            close: true,
            cree: 24,
            modifie: 25,
        },
    );
    ligne(
        r,
        &Piste {
            id: "l11".into(),
            objectif: Some("o1".into()),
            ..Default::default()
        },
    );
    ligne(
        r,
        &Echange {
            id: "e11".into(),
            envoi: Some(Statut::AInviter),
            ..Default::default()
        },
    );
    ligne(
        r,
        &Echange {
            id: "e12".into(),
            courriel: Some(Courriel {
                sens: Sens::Recu,
                message: "<1@exemple.fr>".into(),
            }),
            ..Default::default()
        },
    );
}

fn rapport() -> String {
    let mut r = String::new();
    ligne(
        &mut r,
        &Marque {
            id: "m1".into(),
            nom: "Marque Exemple".into(),
            site: "https://example-marque.com".into(),
            couleur: "#153229".into(),
            habillage: Default::default(),
            modifie: 1,
        },
    );
    ligne(
        &mut r,
        &Societe {
            id: "s1".into(),
            nom: "Société Exemple".into(),
            siren: "900990001".into(),
            ville: "Lyon".into(),
            secteur: "Banque".into(),
            site: "https://example-societe.com".into(),
            note: "Note".into(),
            client: true,
            exclue: None,
            cible: None,
            relation: None,
            origine: None,
            lot: None,
            modifie: 2,
        },
    );
    ligne(
        &mut r,
        &Personne {
            id: "p1".into(),
            prenom: "Claire".into(),
            nom: "EXEMPLE".into(),
            poste: "Responsable".into(),
            societe: Some("s1".into()),
            email: "claire@example-societe.com".into(),
            telephone: "+33 9 99 00 00 01".into(),
            linkedin: "https://www.linkedin.com/in/exemple-demo".into(),
            opposee: Some(3),
            origine: None,
            lot: None,
            modifie: 4,
        },
    );
    for statut in Statut::TOUS {
        ligne(
            &mut r,
            &Piste {
                id: "l1".into(),
                personne: "p1".into(),
                marque: "m1".into(),
                statut,
                responsable: "Alex".into(),
                responsable_id: None,
                envoi: "Camille".into(),
                envoi_id: None,
                action: "Relancer".into(),
                echeance: Some("2027-01-15".into()),
                message: "Bonjour".into(),
                dossier: Some("d1".into()),
                priorite: String::new(),
                source: String::new(),
                a_verifier: false,
                objectif: None,
                motif: String::new(),
                origine: None,
                lot: None,
                cree: 5,
                modifie: 6,
            },
        );
    }
    ligne(
        &mut r,
        &Echange {
            id: "e1".into(),
            piste: Some("l1".into()),
            personne: Some("p1".into()),
            dossier: None,
            date: "2027-01-10".into(),
            texte: "Appel".into(),
            auteur: "Alex".into(),
            auteur_id: None,
            envoi: None,
            courriel: None,
            modifie: 7,
        },
    );
    ligne(
        &mut r,
        &Fait {
            id: "f1".into(),
            personne: Some("p1".into()),
            societe: None,
            texte: "Fait".into(),
            source: "https://example-societe.com/presse".into(),
            verifie_par: Some("Alex".into()),
            origine: None,
            modifie: 8,
        },
    );
    for etape in [
        Etape::AvantVente,
        Etape::AppelOffres,
        Etape::Signe,
        Etape::Production,
        Etape::Facture,
        Etape::Paye,
        Etape::Perdu,
    ] {
        ligne(
            &mut r,
            &Dossier {
                id: "d1".into(),
                numero: 6001,
                titre: "Film de marque".into(),
                societe: Some("s1".into()),
                contact: Some("p1".into()),
                marque: Some("m1".into()),
                etape,
                responsable: "Alex".into(),
                responsable_id: None,
                probabilite: 50,
                signature_visee: Some("2027-02-01".into()),
                action: "Envoyer le devis".into(),
                echeance: Some("2027-01-20".into()),
                cree: 9,
                modifie: 10,
            },
        );
    }
    ligne(
        &mut r,
        &Reglages {
            id: "reglages".into(),
            premier_dossier: 6000,
            dormant_jours: 365,
            relation_jours: [30, 152],
            entreprise: "Exemple Studio".into(),
            siren: "900990042".into(),
            tva_intra: "FR34900990042".into(),
            adresse: "8 rue de l'Exemple, 69002 Lyon".into(),
            iban: "FR76 9999".into(),
            debut_exercice: 11,
            objectifs: [("2026-27/1".to_string(), 1_000_000)].into_iter().collect(),
            objectifs_marge: [("2026-27/1".to_string(), 6_000)].into_iter().collect(),
            activites_anciennes: [("Tournages".to_string(), "Tournage".to_string())].into(),
            ajustements: true,
            jour_essai: "2027-01-01".into(),
            habillage: Default::default(),
            en_service: 12,
            modifie: 11,
        },
    );
    // Habillage des documents (19/12/2026) : un fichier, une marque habillée.
    ligne(
        &mut r,
        &Fichier {
            id: "logo-m1".into(),
            nom: "logo.png".into(),
            mime: "image/png".into(),
            donnees: "iVBORw0KGgo=".into(),
            taille: 8,
            integrable: None,
            modifie: 12,
        },
    );
    ligne(
        &mut r,
        &Marque {
            id: "m2".into(),
            nom: "Marque habillée".into(),
            site: String::new(),
            couleur: "#f3aa55".into(),
            habillage: Habillage {
                logo: Some("logo-m1".into()),
                couleur: String::new(),
                mention: "Marque by Exemple Studio".into(),
                pied: "example-marque.com".into(),
                cgv_propres: true,
                cgv: "Article 1.".into(),
                police: None,
                police_titres: None,
            },
            modifie: 13,
        },
    );
    // Identifiants de membres (D-57, A4, ajoutés le 15/12/2026) : écrits seulement s'ils sont
    // connus, pour que les fiches d'avant restent identiques.
    let membre = Some("00000000-0000-0000-0000-000000000007".to_string());
    ligne(
        &mut r,
        &Piste {
            id: "l9".into(),
            responsable: "Alex".into(),
            responsable_id: membre.clone(),
            envoi: "Alex".into(),
            envoi_id: membre.clone(),
            ..Default::default()
        },
    );
    ligne(
        &mut r,
        &Echange {
            id: "e9".into(),
            auteur: "Alex".into(),
            auteur_id: membre.clone(),
            ..Default::default()
        },
    );
    ligne(
        &mut r,
        &Dossier {
            id: "d9".into(),
            responsable: "Alex".into(),
            responsable_id: membre,
            ..Default::default()
        },
    );
    // Provenance (D-57, ajoutée le 15/12/2026) : écrite seulement pour un import, une IA ou un
    // robot.
    for o in [
        Origine::Saisie,
        Origine::Import,
        Origine::Ia,
        Origine::Robot,
    ] {
        ligne(
            &mut r,
            &Piste {
                id: "l8".into(),
                origine: Some(o),
                ..Default::default()
            },
        );
    }
    ligne(
        &mut r,
        &Personne {
            id: "p8".into(),
            origine: Some(Origine::Ia),
            ..Default::default()
        },
    );
    ligne(
        &mut r,
        &Societe {
            id: "s8".into(),
            origine: Some(Origine::Import),
            ..Default::default()
        },
    );
    ligne(
        &mut r,
        &Fait {
            id: "f8".into(),
            origine: Some(Origine::Ia),
            ..Default::default()
        },
    );
    // Imports de tableaux (23/12/2026) : champs écrits seulement quand ils servent.
    let lot = Some("i1".to_string());
    ligne(
        &mut r,
        &Societe {
            id: "s10".into(),
            cible: Some(Cible::AncienClient),
            lot: lot.clone(),
            ..Default::default()
        },
    );
    // Relations (26/12/2026) : écrites seulement quand elles sont racontées ou réglées.
    ligne(
        &mut r,
        &Societe {
            id: "s11".into(),
            relation: Some(reelin_core::relations::Relation {
                ressenti: Some(reelin_core::relations::Ressenti::Bonne),
                projets: Some(3),
                dernier: Some("2025-10".into()),
                connue_de: vec!["Alex".into()],
                note: "Fidèle".into(),
                par: "Alex".into(),
                quand: 5,
                rappels: vec![reelin_core::relations::Rappel {
                    titre: "Portes ouvertes".into(),
                    mois: 5,
                    avant: 4,
                }],
                pas_avant: Some("2027-01-28".into()),
                taire: true,
            }),
            ..Default::default()
        },
    );
    ligne(
        &mut r,
        &Reglages {
            relation_jours: [61, 122],
            ..Default::default()
        },
    );
    ligne(
        &mut r,
        &Personne {
            id: "p10".into(),
            lot: lot.clone(),
            ..Default::default()
        },
    );
    ligne(
        &mut r,
        &Piste {
            id: "l10".into(),
            priorite: "A".into(),
            a_verifier: true,
            lot,
            ..Default::default()
        },
    );
    ligne(
        &mut r,
        &Lot {
            id: "i1".into(),
            fichier: "tableau.xlsx".into(),
            par: "Alex".into(),
            pistes: 3,
            completees: vec![Complement {
                personne: "p1".into(),
                champ: "poste".into(),
                valeur: "DG".into(),
            }],
            annule: Some(15),
            reparti: vec![],
            cree: 14,
            modifie: 15,
        },
    );
    ligne(
        &mut r,
        &Correspondances {
            id: "import".into(),
            colonnes: [("qui".to_string(), Champ::Responsable)].into(),
            statuts: [("vu".to_string(), Traduit::EnDiscussion)].into(),
            marques: [("m".to_string(), "m1".to_string())].into(),
            personnes: [("cam".to_string(), "Camille".to_string())].into(),
            modifie: 16,
        },
    );
    prospection(&mut r);
    ligne(
        &mut r,
        &Modele {
            id: "x".into(),
            nom: "Comptable".into(),
            contenu: Contenu::Achats,
            colonnes: vec!["ht".into()],
            etats: vec!["Payé".into()],
            marques: vec!["m".into()],
            periode: Periode::MoisDernier,
            csv: true,
            justificatifs: true,
            cree: 1,
            modifie: 2,
        },
    );
    facturation(&mut r);
    writeln!(r, "sortes chargées: {:?}", Base::SORTES).unwrap();
    // Une fiche inconnue ou mal formée n'empêche pas de charger les autres.
    let mut b = Base::default();
    b.charger(
        "r.lead",
        serde_json::json!({"id": "l2", "statut": "inconnu"}),
    );
    b.charger(
        "r.lead",
        serde_json::json!({"id": "l3", "statut": "invitee", "champ_futur": 1}),
    );
    b.charger("r.inconnue", serde_json::json!({"id": "x"}));
    writeln!(
        r,
        "pistes chargées: {:?}",
        b.pistes.keys().collect::<Vec<_>>()
    )
    .unwrap();
    r
}

#[test]
fn les_fiches_gardent_leur_format() {
    let chemin =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/attendus/formats-reelin.txt");
    let obtenu = rapport();
    if std::env::var_os("REELIN_FIGER").is_some() {
        std::fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        std::fs::write(&chemin, &obtenu).unwrap();
        return;
    }
    let attendu = std::fs::read_to_string(&chemin).expect("fichier attendu présent");
    assert!(
        obtenu == attendu,
        "un format de fiche a changé :\n{}",
        diff(&obtenu, &attendu)
    );
}

fn diff(a: &str, b: &str) -> String {
    a.lines()
        .zip(b.lines())
        .enumerate()
        .find(|(_, (x, y))| x != y)
        .map(|(i, (x, y))| format!("ligne {} :\n  obtenu  {x}\n  attendu {y}", i + 1))
        .unwrap_or_else(|| format!("longueurs {} et {}", a.len(), b.len()))
}
