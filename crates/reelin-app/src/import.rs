//! Ce qui entre de l'extérieur, lu en feuilles de texte : fichiers Excel et CSV de prospection,
//! ou bloc collé. Reconnaître, trier et faire entrer est le travail du moteur
//! (`reelin_core::importation`) ; rien n'entre sans être relu.

use reelin_core::importation::{Feuille, Ligne, separer_nom};
use std::path::Path;

/// Toutes les feuilles d'un classeur (Excel, LibreOffice), ou la seule d'un CSV.
pub fn lire_fichier(chemin: &Path) -> anyhow::Result<Vec<Feuille>> {
    reelin_socle::pieces::verifier_taille(chemin).map_err(anyhow::Error::msg)?;
    let nom = chemin
        .file_stem()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = chemin.extension().and_then(|e| e.to_str());
    if ext.is_some_and(|e| {
        ["csv", "tsv", "txt"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    }) {
        return Ok(vec![Feuille {
            nom,
            lignes: lire_csv(&texte(&std::fs::read(chemin)?)),
        }]);
    }
    use calamine::{Data, Reader, open_workbook_auto};
    let mut wb = open_workbook_auto(chemin)?;
    let case = |c: &Data| match c {
        // Une date est gardée en nombre de jours : le moteur la lit sans dépendre du fuseau.
        Data::DateTime(d) => d.as_f64().to_string(),
        Data::DateTimeIso(d) => d.clone(),
        Data::Error(_) => String::new(),
        c => c.to_string().trim().to_owned(),
    };
    let mut feuilles = vec![];
    for nom in wb.sheet_names() {
        // Une feuille de graphique n'a pas de cases : on la passe.
        let Ok(plage) = wb.worksheet_range(&nom) else {
            continue;
        };
        // Les lignes vides du haut comptent : les numéros affichés sont ceux d'Excel.
        let haut = plage.start().map_or(0, |(l, _)| l as usize);
        let lignes = std::iter::repeat_n(vec![], haut)
            .chain(plage.rows().map(|r| r.iter().map(case).collect()))
            .collect();
        feuilles.push(Feuille { nom, lignes });
    }
    Ok(feuilles)
}

/// Les personnes d'une fiche contact (.vcf), celle que partagent les téléphones.
pub fn lire_carte(chemin: &Path) -> Result<Vec<Ligne>, String> {
    reelin_socle::pieces::verifier_taille(chemin)?;
    let octets = std::fs::read(chemin).map_err(|e| format!("Fichier illisible : {e}"))?;
    let espace = cleis_core::SpaceId::new();
    let v: Vec<Ligne> = cleis_core::vcard::parse(&texte(&octets), espace)
        .iter()
        .filter(|c| c.kind == cleis_core::contact::ContactKind::Person)
        .enumerate()
        .map(|(i, c)| {
            let p = crate::contacts::personne(c, None, None);
            Ligne {
                numero: i + 1,
                prenom: p.prenom,
                nom: p.nom,
                poste: p.poste,
                societe: c.company.clone(),
                email: p.email,
                telephone: p.telephone,
                linkedin: p.linkedin,
                ..Default::default()
            }
        })
        .filter(|l| !l.nom.trim().is_empty())
        .collect();
    if v.is_empty() {
        return Err("Aucune personne dans ce fichier : il faut une fiche contact (.vcf).".into());
    }
    Ok(v)
}

/// Le texte d'un fichier : UTF-8, sinon l'encodage des anciens Excel (Windows-1252, dont les
/// lettres accentuées sont celles de Latin-1).
fn texte(octets: &[u8]) -> String {
    match std::str::from_utf8(octets) {
        Ok(s) => s.trim_start_matches('\u{feff}').to_owned(),
        Err(_) => octets
            .iter()
            .map(|b| match b {
                0x80 => '€',
                0x85 => '…',
                0x92 => '’',
                0x93 => '“',
                0x94 => '”',
                0x96 => '–',
                0x9c => 'œ',
                b => char::from(*b),
            })
            .collect(),
    }
}

/// Un CSV : séparateur trouvé seul, cases entre guillemets (points-virgules et retours à la
/// ligne compris).
fn lire_csv(texte: &str) -> Vec<Vec<String>> {
    let premiere = texte.lines().next().unwrap_or_default();
    let sep = [';', '\t', ',']
        .into_iter()
        .max_by_key(|s| premiere.matches(*s).count())
        .unwrap_or(';');
    let (mut lignes, mut ligne, mut case) = (vec![], vec![], String::new());
    let mut entre = false;
    let mut suite = texte.chars().peekable();
    while let Some(c) = suite.next() {
        match c {
            '"' if entre && suite.peek() == Some(&'"') => {
                suite.next();
                case.push('"');
            }
            '"' if entre || case.trim().is_empty() => entre = !entre,
            c if entre => case.push(c),
            c if c == sep => ligne.push(std::mem::take(&mut case).trim().to_owned()),
            '\r' => {}
            '\n' => {
                ligne.push(std::mem::take(&mut case).trim().to_owned());
                lignes.push(std::mem::take(&mut ligne));
            }
            c => case.push(c),
        }
    }
    if !case.is_empty() || !ligne.is_empty() {
        ligne.push(case.trim().to_owned());
        lignes.push(ligne);
    }
    lignes
}

/// Lit un bloc collé : une ligne par personne, champs séparés par `|`, `;` ou des tabulations
/// (Prénom NOM | Poste | Société | lien | note), ou un tableau JSON d'objets.
pub fn lire_bloc(texte: &str) -> Vec<Ligne> {
    let t = texte.trim();
    if t.starts_with('[')
        && let Ok(v) = serde_json::from_str::<Vec<serde_json::Value>>(t)
    {
        return v
            .iter()
            .enumerate()
            .filter_map(|(i, v)| depuis_json(i, v))
            .collect();
    }
    t.lines()
        .enumerate()
        .map(|(i, l)| (i, l.trim().trim_start_matches(['-', '*', '•', '|']).trim()))
        .filter(|(_, l)| !l.starts_with('#') && l.chars().any(char::is_alphanumeric))
        .filter_map(|(i, l)| {
            let sep = ['|', '\t', ';'].into_iter().find(|s| l.contains(*s))?;
            let mut champs = l.split(sep).map(str::trim).filter(|c| !c.is_empty());
            let (prenom, nom) = separer_nom(champs.next()?);
            if nom.eq_ignore_ascii_case("nom") {
                return None;
            }
            let mut p = Ligne {
                numero: i + 1,
                prenom,
                nom,
                ..Default::default()
            };
            for c in champs {
                let case = if c.contains("linkedin.com/") {
                    &mut p.linkedin
                } else if c.contains('@') && !c.contains(' ') {
                    &mut p.email
                } else if p.poste.is_empty() {
                    &mut p.poste
                } else if p.societe.is_empty() {
                    &mut p.societe
                } else {
                    &mut p.message
                };
                *case = c.to_owned();
            }
            Some(p)
        })
        .collect()
}

fn depuis_json(i: usize, v: &serde_json::Value) -> Option<Ligne> {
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
    (!nom.is_empty()).then(|| Ligne {
        numero: i + 1,
        prenom,
        nom,
        poste: g(&["poste", "title", "fonction"]),
        societe: g(&["societe", "société", "company", "entreprise"]),
        linkedin: g(&["linkedin", "profil", "url"]),
        email: g(&["email", "e-mail", "courriel"]),
        message: g(&["note", "message", "accroche"]),
        ..Default::default()
    })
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
    fn csv_avec_guillemets_et_vieil_encodage() {
        let l = lire_csv("Nom;Notes\n\"Duval\";\"deux ; lignes\net \"\"cité\"\"\"\nRoche;\n");
        assert_eq!(l.len(), 3);
        assert_eq!(l[1][1], "deux ; lignes\net \"cité\"");
        assert_eq!(l[2], ["Roche", ""]);
        assert_eq!(texte(b"Soci\xe9t\xe9"), "Société");
    }
}
