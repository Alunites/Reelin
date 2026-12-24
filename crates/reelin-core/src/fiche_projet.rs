//! La fiche projet qui compose l'en-tête d'un devis : une rubrique par ligne (« Livrables : … »).
//! Le texte est la seule trace : il se retouche à la main et rien d'autre n'est gardé.

pub const RUBRIQUES: [&str; 7] = [
    "Livrables",
    "Durée",
    "Dates",
    "Lieux",
    "Formats",
    "Langues",
    "Livraison",
];

fn rubrique(ligne: &str) -> Option<(&'static str, &str)> {
    let (nom, reste) = ligne.split_once(':')?;
    let nom = RUBRIQUES.into_iter().find(|r| *r == nom.trim())?;
    Some((nom, reste.trim()))
}

/// Le texte avec les rubriques qui lui manquent, à remplir.
pub fn completer(texte: &str) -> String {
    let mut lignes: Vec<String> = texte.trim_end().lines().map(str::to_owned).collect();
    let deja: Vec<&str> = texte.lines().filter_map(|l| Some(rubrique(l)?.0)).collect();
    if deja.is_empty() && !lignes.is_empty() {
        lignes.push(String::new());
    }
    for r in RUBRIQUES {
        if !deja.contains(&r) {
            lignes.push(format!("{r} : "));
        }
    }
    lignes.join("\n")
}

/// Le texte sans les rubriques laissées vides.
pub fn epurer(texte: &str) -> String {
    texte
        .lines()
        .filter(|l| rubrique(l).is_none_or(|(_, v)| !v.is_empty()))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_rubriques_se_completent_et_les_vides_partent() {
        let t = completer("Un film de marque.");
        assert!(t.starts_with("Un film de marque.\n\nLivrables : \nDurée : "));
        let t = t.replace("Durée : ", "Durée : 90 secondes");
        assert_eq!(epurer(&t), "Un film de marque.\n\nDurée : 90 secondes");
        // Rouvrir la fiche ne double rien.
        let u = completer(&epurer(&t));
        assert_eq!(u.matches("Durée : ").count(), 1);
        assert_eq!(u.matches("Langues : ").count(), 1);
        assert_eq!(epurer(&completer("")), "");
    }
}
