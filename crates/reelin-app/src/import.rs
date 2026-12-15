//! Ce qui entre de l'extérieur : un bloc préparé par un LLM (propositions à valider une par une)
//! et les fichiers Excel ou CSV de prospection. Rien n'entre sans être relu (règle du projet).

use reelin_core::{Base, Origine, Personne, Piste, Refus, Societe, Statut, rules};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposition {
    pub prenom: String,
    pub nom: String,
    pub poste: String,
    pub societe: String,
    pub linkedin: String,
    pub email: String,
    pub note: String,
    /// Une ligne refusée par les règles avant même d'être relue.
    pub refus: Option<String>,
    /// Bloc collé (proposition d'un LLM) ou fichier importé (D-57).
    pub origine: Origine,
}

/// Lit un bloc collé : une ligne par personne, champs séparés par `|`, `;` ou des tabulations
/// (Prénom NOM | Poste | Société | lien | note), ou un tableau JSON d'objets.
pub fn lire_bloc(texte: &str) -> Vec<Proposition> {
    let t = texte.trim();
    if t.starts_with('[')
        && let Ok(v) = serde_json::from_str::<Vec<serde_json::Value>>(t)
    {
        return v.iter().filter_map(depuis_json).collect();
    }
    t.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|l| !l.chars().all(|c| matches!(c, '-' | '|' | ':' | ' ')))
        .filter_map(|l| {
            let l = l.trim_start_matches(['-', '*', '•']).trim();
            let sep = ['|', '\t', ';'].into_iter().find(|s| l.contains(*s))?;
            let champs: Vec<String> = l
                .split(sep)
                .map(|c| c.trim().to_owned())
                .filter(|c| !c.is_empty())
                .collect();
            let (prenom, nom) = separer_nom(champs.first()?);
            if nom.is_empty() || nom.eq_ignore_ascii_case("nom") {
                return None;
            }
            let mut p = Proposition {
                prenom,
                nom,
                origine: Origine::Ia,
                ..Default::default()
            };
            for c in champs.iter().skip(1) {
                if c.contains("linkedin.com/") {
                    p.linkedin = c.clone();
                } else if c.contains('@') && !c.contains(' ') {
                    p.email = c.clone();
                } else if p.poste.is_empty() {
                    p.poste = c.clone();
                } else if p.societe.is_empty() {
                    p.societe = c.clone();
                } else {
                    p.note = c.clone();
                }
            }
            Some(p)
        })
        .collect()
}

fn depuis_json(v: &serde_json::Value) -> Option<Proposition> {
    let g = |k: &[&str]| {
        k.iter()
            .find_map(|k| v.get(*k).and_then(|x| x.as_str()))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let (mut prenom, mut nom) = (
        g(&["prenom", "prénom", "first_name"]),
        g(&["nom", "last_name"]),
    );
    if nom.is_empty() {
        (prenom, nom) = separer_nom(&g(&["name", "nom_complet", "personne"]));
    }
    if nom.is_empty() {
        return None;
    }
    Some(Proposition {
        prenom,
        nom,
        poste: g(&["poste", "title", "fonction"]),
        societe: g(&["societe", "société", "company", "entreprise"]),
        linkedin: g(&["linkedin", "profil", "url"]),
        email: g(&["email", "e-mail", "courriel"]),
        note: g(&["note", "message", "accroche"]),
        refus: None,
        origine: Origine::Ia,
    })
}

/// « Claire DUVAL » → (Claire, DUVAL) ; le nom est la partie en majuscules, sinon le dernier mot.
pub fn separer_nom(s: &str) -> (String, String) {
    let mots: Vec<&str> = s.split_whitespace().collect();
    if mots.is_empty() {
        return (String::new(), String::new());
    }
    let est_maj =
        |w: &str| w.chars().any(char::is_alphabetic) && w.chars().all(|c| !c.is_lowercase());
    if let Some(i) = mots
        .iter()
        .position(|w| est_maj(w) && w.chars().count() > 1)
        && i > 0
    {
        return (mots[..i].join(" "), mots[i..].join(" "));
    }
    if mots.len() == 1 {
        return (String::new(), mots[0].to_owned());
    }
    (
        mots[..mots.len() - 1].join(" "),
        mots[mots.len() - 1].to_owned(),
    )
}

/// Marque les propositions que les règles refusent déjà (opposée, autre marque, en double).
pub fn controler(base: &Base, marque: &str, props: &mut [Proposition]) {
    for p in props.iter_mut() {
        p.refus = None;
        if let Some(id) = personne_existante(base, p)
            && let Err(e) = rules::peut_ouvrir_piste(base, &id, marque, None)
        {
            p.refus = Some(e.to_string());
        }
        if p.refus.is_none()
            && let Some(id) = personne_existante(base, p)
            && base
                .pistes
                .values()
                .any(|l| l.personne == id && l.marque == marque && l.statut.ouverte())
        {
            p.refus = Some("Déjà en piste pour cette marque.".into());
        }
    }
}

fn societe_id(base: &Base, nom: &str) -> Option<String> {
    base.societes
        .values()
        .find(|s| s.nom.eq_ignore_ascii_case(nom.trim()))
        .map(|s| s.id.clone())
}

pub fn personne_existante(base: &Base, p: &Proposition) -> Option<String> {
    let lien = p.linkedin.trim().trim_end_matches('/');
    base.personnes
        .values()
        .find(|x| {
            (!lien.is_empty() && x.linkedin.trim_end_matches('/') == lien)
                || (x.nom == rules::nom(&p.nom)
                    && x.prenom == rules::prenom(&p.prenom)
                    && (p.societe.is_empty() || x.societe == societe_id(base, &p.societe)))
        })
        .map(|x| x.id.clone())
}

/// Une proposition validée par un humain devient une piste « À inviter ».
pub fn valider(
    base: &mut Base,
    p: &Proposition,
    marque: &str,
    responsable: &str,
    aujourdhui: &str,
    quand: i64,
) -> Result<String, Refus> {
    let societe = if p.societe.trim().is_empty() {
        None
    } else if let Some(id) = societe_id(base, &p.societe) {
        Some(id)
    } else {
        Some(base.enregistrer_societe(
            Societe {
                nom: p.societe.clone(),
                origine: Some(p.origine),
                ..Default::default()
            },
            quand,
        )?)
    };
    let personne = match personne_existante(base, p) {
        Some(id) => id,
        None => base.enregistrer_personne(
            Personne {
                prenom: p.prenom.clone(),
                nom: p.nom.clone(),
                poste: p.poste.clone(),
                societe,
                email: p.email.clone(),
                linkedin: p.linkedin.clone(),
                origine: Some(p.origine),
                ..Default::default()
            },
            quand,
        )?,
    };
    base.nouvelle_piste(
        Piste {
            personne,
            marque: marque.to_owned(),
            statut: Statut::AInviter,
            responsable: responsable.to_owned(),
            responsable_id: base.moi_id.clone(),
            envoi: responsable.to_owned(),
            envoi_id: base.moi_id.clone(),
            action: "Inviter".into(),
            echeance: Some(aujourdhui.to_owned()),
            message: p.note.clone(),
            origine: Some(p.origine),
            ..Default::default()
        },
        quand,
    )
}

/// Lit un fichier Excel (première feuille) ou CSV ; les colonnes sont retrouvées par leur en-tête.
pub fn lire_fichier(chemin: &Path) -> anyhow::Result<Vec<Proposition>> {
    let lignes: Vec<Vec<String>> = match chemin
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .as_deref()
    {
        Some("csv") | Some("txt") => {
            let texte = std::fs::read_to_string(chemin)?;
            let texte = texte.trim_start_matches('\u{feff}');
            let sep = if texte
                .lines()
                .next()
                .is_some_and(|l| l.matches(';').count() > l.matches(',').count())
            {
                ';'
            } else {
                ','
            };
            texte
                .lines()
                .map(|l| {
                    l.split(sep)
                        .map(|c| c.trim().trim_matches('"').to_owned())
                        .collect()
                })
                .collect()
        }
        _ => {
            use calamine::{Reader, open_workbook_auto};
            let mut wb = open_workbook_auto(chemin)?;
            let nom = wb
                .sheet_names()
                .first()
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("classeur vide"))?;
            let range = wb.worksheet_range(&nom)?;
            range
                .rows()
                .map(|r| r.iter().map(|c| c.to_string().trim().to_owned()).collect())
                .collect()
        }
    };
    Ok(depuis_tableau(&lignes))
}

/// Retrouve la ligne d'en-tête (parmi les 10 premières) et lit les suivantes.
pub fn depuis_tableau(lignes: &[Vec<String>]) -> Vec<Proposition> {
    let norm = |s: &str| {
        s.to_lowercase()
            .replace(['é', 'è', 'ê'], "e")
            .replace(['-', '_'], " ")
            .trim()
            .to_owned()
    };
    let cherche = |entete: &[String], mots: &[&str]| {
        entete
            .iter()
            .position(|h| mots.iter().any(|m| norm(h) == *m || norm(h).starts_with(m)))
    };
    let Some((i, entete)) = lignes
        .iter()
        .enumerate()
        .take(10)
        .find(|(_, l)| cherche(l, &["nom", "name"]).is_some())
    else {
        return vec![];
    };
    let c_prenom = cherche(entete, &["prenom", "first name"]);
    let c_nom = entete
        .iter()
        .position(|h| {
            matches!(
                norm(h).as_str(),
                "nom" | "name" | "last name" | "nom de famille"
            )
        })
        .or_else(|| cherche(entete, &["nom"]));
    let c_poste = cherche(entete, &["poste", "fonction", "title", "titre"]);
    let c_societe = cherche(
        entete,
        &["societe", "entreprise", "company", "organisation"],
    );
    let c_lien = cherche(entete, &["linkedin", "profil", "lien", "url"]);
    let c_mail = cherche(entete, &["e mail", "email", "mail", "courriel"]);
    let get =
        |l: &Vec<String>, c: Option<usize>| c.and_then(|c| l.get(c)).cloned().unwrap_or_default();
    lignes[i + 1..]
        .iter()
        .filter_map(|l| {
            let mut prenom = get(l, c_prenom);
            let mut nom = get(l, c_nom);
            if c_prenom.is_none() {
                (prenom, nom) = separer_nom(&nom);
            }
            if nom.trim().is_empty() {
                return None;
            }
            Some(Proposition {
                prenom,
                nom,
                poste: get(l, c_poste),
                societe: get(l, c_societe),
                linkedin: get(l, c_lien),
                email: get(l, c_mail),
                origine: Origine::Import,
                ..Default::default()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloc_en_lignes() {
        let b = "| Nom | Poste | Société |\n|---|---|---|\n- Claire DUVAL | Directrice communication | Atelier Lumen | https://www.linkedin.com/in/x\nHugo Marchand ; Responsable marketing ; Transports Orion ; hugo@exemple.test\nligne sans séparateur";
        let p = lire_bloc(b);
        assert_eq!(p.len(), 2);
        assert_eq!(
            (p[0].prenom.as_str(), p[0].nom.as_str()),
            ("Claire", "DUVAL")
        );
        assert_eq!(p[0].linkedin, "https://www.linkedin.com/in/x");
        assert_eq!(p[1].societe, "Transports Orion");
        assert_eq!(p[1].email, "hugo@exemple.test");
    }

    #[test]
    fn bloc_json() {
        let p = lire_bloc(
            r#"[{"name":"Léa FONTAINE","title":"DG","company":"Ardéa"},{"prenom":"Marc","nom":"Blanchet"}]"#,
        );
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].nom, "FONTAINE");
        assert_eq!(p[1].prenom, "Marc");
    }

    #[test]
    fn tableau_par_entetes() {
        let l = vec![
            vec!["Fichier de prospection".into()],
            vec![
                "Prénom".into(),
                "NOM".into(),
                "Société".into(),
                "Profil LinkedIn".into(),
            ],
            vec![
                "Inès".into(),
                "Carré".into(),
                "Studio Oka".into(),
                "https://www.linkedin.com/in/y".into(),
            ],
            vec!["".into(), "".into(), "".into(), "".into()],
        ];
        let p = depuis_tableau(&l);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].societe, "Studio Oka");
    }

    #[test]
    fn validation_et_regles() {
        let mut b = Base::default();
        reelin_core::demo::remplir(&mut b, 1_797_000_000_000);
        let m = b.marques.keys().next().cloned().unwrap();
        let autre = b.marques.keys().nth(1).cloned().unwrap();
        let mut props = lire_bloc("Nouvelle PERSONNE | Fondatrice | Société Neuve");
        controler(&b, &m, &mut props);
        assert!(props[0].refus.is_none());
        valider(&mut b, &props[0], &m, "Sam", "2026-12-11", 1).unwrap();
        controler(&b, &autre, &mut props);
        assert!(props[0].refus.as_deref().unwrap().contains("déjà suivie"));
        controler(&b, &m, &mut props);
        assert!(props[0].refus.is_some());
    }

    #[test]
    fn provenance_notee() {
        let props = lire_bloc(
            "Claire EXEMPLE | Responsable | Société Exemple | https://www.linkedin.com/in/exemple-demo",
        );
        assert_eq!(props[0].origine, Origine::Ia);
        let mut base = Base {
            moi: "Alex".into(),
            moi_id: Some("m-7".into()),
            ..Default::default()
        };
        let id = valider(&mut base, &props[0], "m1", "Alex", "2027-01-04", 1).unwrap();
        let l = &base.pistes[&id];
        assert_eq!(
            (l.origine, l.responsable_id.as_deref()),
            (Some(Origine::Ia), Some("m-7"))
        );
        assert_eq!(base.personnes[&l.personne].origine, Some(Origine::Ia));
    }
}
