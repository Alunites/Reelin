//! Les e-mails de la prospection : les modèles par marque, le brouillon ouvert dans la messagerie
//! de la personne, l'envoi noté, et ce qu'une boîte reliée plus tard rangera sur les fiches.
//!
//! Reelin n'est pas une messagerie (D-19) : il ne garde que les échanges avec une personne déjà
//! suivie, dit à l'équipe qu'un message est parti ou arrivé, et n'en montre le texte que si son
//! auteur le partage. Rien ici ne touche au réseau : une boîte reliée remplit des [`Message`].

use crate::prospection::Regles;
use crate::rules;
use crate::texte::fold;
use crate::{Base, Echange, Personne, Piste, Refus, new_id};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modele {
    pub nom: String,
    pub objet: String,
    pub corps: String,
}

/// Ce qu'un modèle peut citer, entre accolades.
pub const CHAMPS: [&str; 6] = ["prénom", "nom", "société", "poste", "marque", "moi"];

impl Modele {
    /// De quoi commencer ; à réécrire avec les mots de la marque.
    pub fn exemples() -> Vec<Self> {
        let m = |nom: &str, objet: &str, corps: &str| Modele {
            nom: nom.into(),
            objet: objet.into(),
            corps: corps.into(),
        };
        vec![
            m(
                "Premier contact",
                "{société} et {marque}",
                "Bonjour {prénom},\n\nJe vous écris au nom de {marque}. [Ce qui vous a fait penser à {société}, en une phrase.]\n\nSeriez-vous disponible pour un court échange ?\n\nBien à vous,\n{moi}",
            ),
            m(
                "Relance",
                "Suite à mon message",
                "Bonjour {prénom},\n\nJe me permets de revenir vers vous après mon dernier message. Le sujet est-il d'actualité pour {société} ?\n\nSans retour de votre part, je ne vous relancerai pas.\n\nBien à vous,\n{moi}",
            ),
        ]
    }

    pub fn vide(&self) -> bool {
        [&self.nom, &self.objet, &self.corps]
            .iter()
            .all(|x| x.trim().is_empty())
    }
}

/// Un e-mail prêt à relire.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brouillon {
    pub adresse: String,
    pub objet: String,
    pub corps: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sens {
    #[default]
    Envoye,
    Recu,
}

/// Ce qui fait d'un échange un e-mail.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Courriel {
    pub sens: Sens,
    /// L'identifiant du message (Message-ID) ; vide : noté à la main.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub message: String,
}

/// Un message lu dans une boîte reliée, le temps de le ranger ; jamais gardé tel quel.
#[derive(Clone, Debug, Default)]
pub struct Message {
    pub id: String,
    pub de: String,
    /// Destinataires et copies.
    pub vers: Vec<String>,
    /// `AAAA-MM-JJ`.
    pub jour: String,
    pub objet: String,
    pub texte: String,
    /// Absence, accusé de réception, lettre d'information.
    pub automatique: bool,
}

fn adresse(a: &str) -> String {
    a.trim().to_lowercase()
}

/// Une seule adresse, de forme plausible.
pub fn adresse_valide(a: &str) -> bool {
    let a = a.trim();
    let Some((nom, domaine)) = a.split_once('@') else {
        return false;
    };
    !nom.is_empty()
        && domaine
            .split_once('.')
            .is_some_and(|(x, y)| !x.is_empty() && !y.is_empty())
        && !domaine.ends_with('.')
        && !a
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || ",;<>\"@".contains(c) && c != '@')
        && a.matches('@').count() == 1
}

/// Ce qui reste à compléter dans un texte : `{champ}` sans valeur, `[note à remplacer]`.
pub fn a_completer(texte: &str) -> Option<&str> {
    [('{', '}'), ('[', ']')]
        .into_iter()
        .filter_map(|(a, b)| {
            let i = texte.find(a)?;
            let j = i + texte[i..].find(b)?;
            Some((i, &texte[i..=j]))
        })
        .min_by_key(|(i, _)| *i)
        .map(|(_, x)| x)
}

/// Au-delà, des messageries coupent le texte ou refusent le lien (limite de Windows).
const LIEN_MAX: usize = 1900;

/// L'adresse qui ouvre un brouillon dans la messagerie de la personne (RFC 6068). `true` : le
/// texte est trop long pour y tenir, il reste à coller.
pub fn lien(b: &Brouillon) -> (String, bool) {
    let code = |s: &str| {
        s.replace("\r\n", "\n")
            .replace('\n', "\r\n")
            .bytes()
            .map(|b| match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'@' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect::<String>()
    };
    let tete = format!(
        "mailto:{}?subject={}",
        code(b.adresse.trim()),
        code(&b.objet)
    );
    let entier = format!("{tete}&body={}", code(&b.corps));
    if entier.len() > LIEN_MAX {
        (tete, true)
    } else {
        (entier, false)
    }
}

impl Regles {
    /// Les modèles proposés pour une marque : les siens, puis ceux de toutes les marques.
    pub fn modeles_de(&self, marque: &str) -> Vec<&Modele> {
        let de = |m: &str| self.courriels.get(m).into_iter().flatten();
        let communs = (!marque.is_empty()).then(|| de("")).into_iter().flatten();
        de(marque).chain(communs).collect()
    }
}

impl Base {
    /// Le modèle qui convient à la prochaine action : une relance pour relancer, sinon le premier.
    pub fn modele_propose(&self, l: &Piste) -> Option<&Modele> {
        let v = self.regles.modeles_de(&l.marque);
        let relance = rules::est_relance(&l.action);
        v.iter()
            .find(|m| rules::est_relance(&m.nom) == relance)
            .copied()
            .or_else(|| (!relance).then(|| v.first().copied()).flatten())
    }

    /// Un modèle rempli pour une piste. Un champ sans valeur reste écrit, pour se voir.
    pub fn remplir(&self, l: &Piste, m: &Modele) -> Brouillon {
        let p = self.personnes.get(&l.personne).cloned().unwrap_or_default();
        let valeurs = [
            p.prenom.trim().to_owned(),
            p.nom.trim().to_owned(),
            self.nom_societe(p.societe.as_deref()),
            p.poste.trim().to_owned(),
            self.nom_marque(&l.marque).to_string(),
            self.moi.trim().to_owned(),
        ];
        // Une seule lecture : une valeur qui contiendrait des accolades n'est pas relue.
        let poser = |texte: &str| {
            let mut out = String::new();
            let mut reste = texte;
            while let Some(i) = reste.find('{') {
                out.push_str(&reste[..i]);
                reste = &reste[i..];
                let Some(j) = reste.find('}') else { break };
                let v = CHAMPS
                    .iter()
                    .position(|c| fold(c) == fold(&reste[1..j]))
                    .map(|k| valeurs[k].as_str())
                    .filter(|v| !v.is_empty());
                out.push_str(v.unwrap_or(&reste[..=j]));
                reste = &reste[j + 1..];
            }
            out + reste
        };
        Brouillon {
            adresse: p.email.trim().to_owned(),
            objet: poser(&m.objet),
            corps: poser(&m.corps),
        }
    }

    /// Ce qui empêche d'écrire ce message, dit à la personne.
    pub fn verifier_courriel(&self, piste: &str, b: &Brouillon) -> Result<(), Refus> {
        let l = self.pistes.get(piste).ok_or(Refus::Introuvable)?;
        let p = self.personnes.get(&l.personne).ok_or(Refus::Introuvable)?;
        if p.opposee.is_some() {
            return Err(Refus::NePlusContacter);
        }
        let non = |m: &str| Err(Refus::Champ(m.into()));
        if !adresse_valide(&b.adresse) {
            return non("Indiquez une adresse e-mail valide.");
        }
        if b.objet.trim().is_empty() || b.corps.trim().is_empty() {
            return non("L'objet et le texte sont à remplir.");
        }
        if let Some(x) = a_completer(&b.objet).or_else(|| a_completer(&b.corps)) {
            return Err(Refus::Champ(format!("À compléter : {x}")));
        }
        Ok(())
    }

    /// La personne dit avoir envoyé cet e-mail : il entre dans le suivi et la relance se prévoit.
    pub fn noter_courriel(
        &mut self,
        piste: &str,
        b: &Brouillon,
        partage: bool,
        aujourdhui: &str,
        quand: i64,
    ) -> Result<String, Refus> {
        self.verifier_courriel(piste, b)?;
        let l = self.pistes[piste].clone();
        let relance = self.deja_ecrit(&l);
        let e = Echange {
            id: new_id(),
            piste: Some(l.id.clone()),
            personne: Some(l.personne.clone()),
            date: aujourdhui.to_owned(),
            texte: ligne(Sens::Envoye, partage.then_some((&b.objet, &b.corps))),
            auteur: self.moi.clone(),
            auteur_id: self.moi_id.clone(),
            envoi: Some(l.statut),
            courriel: Some(Courriel::default()),
            modifie: quand,
            ..Default::default()
        };
        let (action, mot) = if relance {
            ("Fait nouveau, ou arrêt", "Relance notée : ce sera la seule")
        } else {
            ("Relancer", "E-mail noté, relance prévue")
        };
        self.prevoir(l, action, aujourdhui, quand)?;
        self.noter_fiche(&e);
        self.echanges.insert(e.id.clone(), e);
        Ok(mot.to_owned())
    }

    /// Range un message d'une boîte reliée (`moi` : ses adresses) sur les fiches des personnes
    /// suivies. Rend combien de fiches il touche : zéro, rien n'en est gardé.
    pub fn ranger_message(
        &mut self,
        moi: &[String],
        m: &Message,
        partage: bool,
        aujourdhui: &str,
        quand: i64,
    ) -> usize {
        if m.id.trim().is_empty() {
            return 0;
        }
        let envoye = moi.iter().any(|a| adresse(a) == adresse(&m.de));
        let (sens, autres): (_, Vec<String>) = if envoye {
            (Sens::Envoye, m.vers.iter().map(|a| adresse(a)).collect())
        } else {
            (Sens::Recu, vec![adresse(&m.de)])
        };
        let concernes: Vec<Personne> = self
            .personnes
            .values()
            .filter(|p| {
                let a = adresse(&p.email);
                p.opposee.is_none() && !a.is_empty() && autres.contains(&a)
            })
            .cloned()
            .collect();
        let mut touchees = 0;
        for p in concernes {
            // Le même message vu par deux boîtes, ou sur deux postes, reste une seule ligne.
            let id = identifiant(&m.id, &p.id);
            let deja = |e: &Echange| {
                e.id == id
                    || e.personne.as_deref() == Some(p.id.as_str())
                        && e.courriel.as_ref().is_some_and(|c| c.message == m.id)
            };
            if self.echanges.values().any(deja) {
                continue;
            }
            let piste = self.piste_ouverte(&p.id).cloned();
            let courriel = Courriel {
                sens,
                message: m.id.clone(),
            };
            // Déjà noté à la main ce jour-là par la même personne : la ligne se complète.
            let main = (sens == Sens::Envoye)
                .then(|| {
                    self.echanges.values().find(|e| {
                        e.personne.as_deref() == Some(p.id.as_str())
                            && e.date == m.jour
                            && e.auteur == self.moi
                            && e.courriel
                                .as_ref()
                                .is_some_and(|c| c.sens == Sens::Envoye && c.message.is_empty())
                    })
                })
                .flatten()
                .cloned();
            let e = match main {
                Some(e) => Echange {
                    courriel: Some(courriel),
                    modifie: e.modifie + 1,
                    ..e
                },
                None => Echange {
                    id,
                    piste: piste.as_ref().map(|l| l.id.clone()),
                    personne: Some(p.id.clone()),
                    date: m.jour.clone(),
                    texte: ligne(sens, partage.then_some((&m.objet, &m.texte))),
                    auteur: self.moi.clone(),
                    auteur_id: self.moi_id.clone(),
                    courriel: Some(courriel),
                    modifie: quand,
                    ..Default::default()
                },
            };
            self.noter_fiche(&e);
            self.echanges.insert(e.id.clone(), e);
            touchees += 1;
            if sens == Sens::Recu
                && !m.automatique
                && let Some(mut l) = piste
                && self.attend_reponse(&l, &m.jour)
            {
                // L'étape ne change pas : c'est la personne qui juge si la discussion s'ouvre.
                l.action = "Lire sa réponse".into();
                l.echeance = Some(aujourdhui.to_owned());
                let _ = self.modifier_piste(l, quand);
            }
        }
        touchees
    }

    /// Une relance est prévue, et rien n'est parti depuis ce jour-là.
    fn attend_reponse(&self, l: &Piste, jour: &str) -> bool {
        rules::est_relance(&l.action)
            && !self.echanges.values().any(|e| {
                e.piste.as_deref() == Some(l.id.as_str())
                    && e.envoi.is_some()
                    && e.date.as_str() > jour
            })
    }
}

fn ligne(sens: Sens, texte: Option<(&String, &String)>) -> String {
    let quoi = match sens {
        Sens::Envoye => "E-mail envoyé",
        Sens::Recu => "E-mail reçu",
    };
    match texte {
        Some((objet, corps)) => format!("{quoi} : {}\n« {} »", objet.trim(), corps.trim()),
        None => quoi.to_owned(),
    }
}

/// Le même sur tous les postes, pour un message et une personne.
fn identifiant(message: &str, personne: &str) -> String {
    let h = Sha256::digest(format!("courriel\n{message}\n{personne}"));
    let mut o = [0u8; 16];
    o.copy_from_slice(&h[..16]);
    uuid::Builder::from_random_bytes(o).into_uuid().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Marque, Societe, Statut};

    const JOUR: &str = "2026-12-23";

    fn base() -> (Base, String) {
        let mut b = Base {
            moi: "Alex".into(),
            ..Default::default()
        };
        b.enregistrer_marque(
            Marque {
                id: "m1".into(),
                nom: "Marque Une".into(),
                ..Default::default()
            },
            1,
        );
        let s = b
            .enregistrer_societe(
                Societe {
                    nom: "Société Exemple".into(),
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        let p = b
            .enregistrer_personne(
                Personne {
                    prenom: "Camille".into(),
                    nom: "ESSAI".into(),
                    email: "Camille@exemple.fr".into(),
                    societe: Some(s),
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        let l = b
            .nouvelle_piste(
                Piste {
                    personne: p,
                    marque: "m1".into(),
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        (b, l)
    }

    fn pret() -> Brouillon {
        Brouillon {
            adresse: "camille@exemple.fr".into(),
            objet: "Bonjour".into(),
            corps: "Un texte privé".into(),
        }
    }

    fn message(id: &str, de: &str, vers: &str) -> Message {
        Message {
            id: id.into(),
            de: de.into(),
            vers: vec![vers.into()],
            jour: JOUR.into(),
            objet: "Objet privé".into(),
            texte: "Texte privé".into(),
            ..Default::default()
        }
    }

    #[test]
    fn un_modele_se_remplit_et_dit_ce_qui_manque() {
        let (mut b, l) = base();
        let m = Modele {
            objet: "{Societe} et {marque}".into(),
            corps: "Bonjour {prénom}, {poste} {inconnu} { {moi}".into(),
            ..Default::default()
        };
        let r = b.remplir(&b.pistes[&l], &m);
        assert_eq!(r.adresse, "Camille@exemple.fr");
        assert_eq!(r.objet, "Société Exemple et Marque Une");
        assert!(r.corps.starts_with("Bonjour Camille, {poste} {inconnu}"));
        assert_eq!(a_completer(&r.corps), Some("{poste}"));
        assert!(b.verifier_courriel(&l, &r).is_err());
        // Une valeur n'est jamais relue comme un modèle.
        let p = b.pistes[&l].personne.clone();
        b.personnes.get_mut(&p).unwrap().prenom = "{moi}".into();
        let m = Modele {
            corps: "{prénom}".into(),
            ..Default::default()
        };
        assert_eq!(b.remplir(&b.pistes[&l], &m).corps, "{moi}");
    }

    #[test]
    fn le_modele_suit_la_prochaine_action() {
        let (mut b, l) = base();
        assert!(b.modele_propose(&b.pistes[&l]).is_none());
        b.regles.courriels.insert("".into(), Modele::exemples());
        let nom = |b: &Base| b.modele_propose(&b.pistes[&l]).unwrap().nom.clone();
        assert_eq!(nom(&b), "Premier contact");
        b.pistes.get_mut(&l).unwrap().action = "Relancer".into();
        assert_eq!(nom(&b), "Relance");
        let a_soi = Modele {
            nom: "Salon".into(),
            ..Default::default()
        };
        b.regles.courriels.insert("m1".into(), vec![a_soi]);
        b.pistes.get_mut(&l).unwrap().action.clear();
        assert_eq!(nom(&b), "Salon");
        assert_eq!(b.regles.modeles_de("m1").len(), 3);
        assert_eq!(b.regles.modeles_de("").len(), 2);
    }

    #[test]
    fn adresses() {
        for a in ["a@exemple.fr", " a.b+c@x.exemple.fr "] {
            assert!(adresse_valide(a), "{a}");
        }
        for a in [
            "",
            "a",
            "a@b",
            "@exemple.fr",
            "a@exemple.",
            "a@exemple.fr,b@exemple.fr",
            "a@b@exemple.fr",
            "a b@exemple.fr",
        ] {
            assert!(!adresse_valide(a), "{a}");
        }
    }

    #[test]
    fn le_lien_ne_laisse_passer_aucun_champ() {
        let mut b = Brouillon {
            adresse: "a@exemple.fr".into(),
            objet: "Été & co".into(),
            corps: "Ligne 1\nLigne 2?cc=x".into(),
        };
        assert_eq!(
            lien(&b),
            (
                "mailto:a@exemple.fr?subject=%C3%89t%C3%A9%20%26%20co&body=Ligne%201%0D%0ALigne%202%3Fcc%3Dx".into(),
                false
            )
        );
        b.corps = "é".repeat(1000);
        assert_eq!(
            lien(&b),
            (
                "mailto:a@exemple.fr?subject=%C3%89t%C3%A9%20%26%20co".into(),
                true
            )
        );
    }

    #[test]
    fn un_envoi_note_prevoit_une_seule_relance() {
        let (mut b, l) = base();
        b.noter_courriel(&l, &pret(), false, JOUR, 10).unwrap();
        assert_eq!(b.pistes[&l].action, "Relancer");
        assert_eq!(b.pistes[&l].statut, Statut::AInviter);
        let e = b.echanges.values().find(|e| e.courriel.is_some()).unwrap();
        assert_eq!(e.texte, "E-mail envoyé");
        assert_eq!(e.envoi, Some(Statut::AInviter));
        b.noter_courriel(&l, &pret(), true, JOUR, 20).unwrap();
        assert_eq!(b.pistes[&l].action, "Fait nouveau, ou arrêt");
        assert!(
            b.echanges
                .values()
                .any(|e| e.texte.contains("Un texte privé"))
        );
        let p = b.pistes[&l].personne.clone();
        b.ne_plus_contacter(&p, 30).unwrap();
        assert_eq!(
            b.noter_courriel(&l, &pret(), false, JOUR, 40),
            Err(Refus::NePlusContacter)
        );
    }

    #[test]
    fn seuls_les_messages_des_personnes_suivies_se_rangent() {
        let (mut b, l) = base();
        let moi = ["alex@agence.example".to_string()];
        let n = b.echanges.len();
        for (de, vers) in [
            ("inconnu@exemple.fr", "alex@agence.example"),
            ("alex@agence.example", "inconnu@exemple.fr"),
        ] {
            let m = message("x", de, vers);
            assert_eq!(b.ranger_message(&moi, &m, true, JOUR, 5), 0);
        }
        assert_eq!(b.echanges.len(), n);

        // Noté à la main, puis lu dans la boîte : une seule ligne, sans objet ni texte.
        b.noter_courriel(&l, &pret(), false, JOUR, 10).unwrap();
        let envoye = message("m1", "Alex@agence.example", "camille@exemple.fr");
        assert_eq!(b.ranger_message(&moi, &envoye, false, JOUR, 20), 1);
        assert_eq!(b.ranger_message(&moi, &envoye, false, JOUR, 30), 0);
        assert_eq!(
            b.echanges.values().filter(|e| e.courriel.is_some()).count(),
            1
        );

        // Une réponse automatique n'arrête rien ; une vraie réponse arrête la relance.
        let mut absence = message("m2", "camille@exemple.fr", "alex@agence.example");
        absence.automatique = true;
        assert_eq!(b.ranger_message(&moi, &absence, false, JOUR, 40), 1);
        assert_eq!(b.pistes[&l].action, "Relancer");
        let mut ancienne = message("m3", "camille@exemple.fr", "alex@agence.example");
        ancienne.jour = "2026-01-05".into();
        b.ranger_message(&moi, &ancienne, false, JOUR, 45);
        assert_eq!(b.pistes[&l].action, "Relancer");
        let reponse = message("m4", "camille@exemple.fr", "alex@agence.example");
        assert_eq!(b.ranger_message(&moi, &reponse, false, JOUR, 50), 1);
        assert_eq!(b.pistes[&l].action, "Lire sa réponse");
        assert_eq!(b.pistes[&l].echeance.as_deref(), Some(JOUR));
        assert_eq!(b.pistes[&l].statut, Statut::AInviter);
        assert!(b.echanges.values().all(|e| !e.texte.contains("privé")));

        // Le même message sur un autre poste : le même identifiant.
        let p = b.pistes[&l].personne.clone();
        assert!(b.echanges.contains_key(&identifiant("m4", &p)));
        // « Ne plus contacter » : plus rien ne se range.
        b.ne_plus_contacter(&p, 60).unwrap();
        let m = message("m5", "camille@exemple.fr", "alex@agence.example");
        assert_eq!(b.ranger_message(&moi, &m, false, JOUR, 70), 0);
    }
}
