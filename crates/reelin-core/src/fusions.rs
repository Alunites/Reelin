//! Dossiers fusionnés (D-05), quand plusieurs postes fusionnent sans se voir : une seule règle dit
//! quel dossier reste, la même sur tous les postes.

use std::collections::BTreeMap;

/// `vers` dit dans quel dossier chacun a été fusionné. Rend, pour chaque doublon, le dossier qui
/// reste au bout de la chaîne. Deux dossiers fusionnés l'un dans l'autre : le plus petit
/// identifiant reste.
pub fn finales<T: Ord + Copy>(vers: &BTreeMap<T, T>) -> BTreeMap<T, T> {
    vers.iter()
        .filter_map(|(de, suivant)| {
            let (mut chemin, mut ici) = (vec![*de], *suivant);
            let reste = loop {
                if let Some(i) = chemin.iter().position(|x| *x == ici) {
                    break *chemin[i..].iter().min()?;
                }
                match vers.get(&ici) {
                    Some(n) => {
                        chemin.push(ici);
                        ici = *n;
                    }
                    None => break ici,
                }
            };
            (reste != *de).then_some((*de, reste))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(v: &[(u8, u8)]) -> Vec<(u8, u8)> {
        finales(&v.iter().copied().collect()).into_iter().collect()
    }

    #[test]
    fn une_chaine_et_une_boucle_gardent_un_dossier() {
        assert_eq!(f(&[(1, 2)]), [(1, 2)]);
        assert_eq!(f(&[(1, 2), (2, 3)]), [(1, 3), (2, 3)]);
        // Fusionnés l'un dans l'autre, et un troisième qui y mène.
        assert_eq!(f(&[(1, 2), (2, 1)]), [(2, 1)]);
        assert_eq!(f(&[(1, 3), (3, 2), (2, 3)]), [(1, 2), (3, 2)]);
        assert_eq!(f(&[(1, 1)]), []);
    }
}
