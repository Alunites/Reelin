//! Le coffre local de Reelin : les fiches scellées comme dans Cleis (cleis-store), une sorte
//! `r.…` par type. Version de test : un coffre sur ce poste, sans organisation ; le branchement au
//! serveur de Cleis viendra ensuite (D-08, D-31).

use cleis_core::SpaceId;
use cleis_store::{LockedVault, Vault};
use reelin_core::Base;
use std::path::{Path, PathBuf};

/// Coffre de test : mot de passe fixe, données fictives seulement.
const MOT_DE_PASSE_TEST: &str = "reelin-test-local";

pub struct Store {
    vault: Vault,
    space: SpaceId,
    pub chemin: PathBuf,
}

impl Store {
    /// Le coffre de test de ce poste, ou un coffre de démonstration neuf.
    pub fn ouvrir(demo: bool) -> anyhow::Result<(Self, bool)> {
        let chemin = if demo {
            std::env::temp_dir().join(format!("reelin-demo-{}.cleis", std::process::id()))
        } else {
            let dirs = directories::ProjectDirs::from("fr", "Alunites", "Reelin")
                .ok_or_else(|| anyhow::anyhow!("dossier de l'app introuvable"))?;
            std::fs::create_dir_all(dirs.data_dir())?;
            dirs.data_dir().join("reelin-test.cleis")
        };
        Self::ouvrir_a(&chemin, demo)
    }

    pub fn ouvrir_a(chemin: &Path, rapide: bool) -> anyhow::Result<(Self, bool)> {
        let neuf = !chemin.exists();
        let vault = if neuf {
            let kdf = if rapide {
                cleis_crypto::KdfParams::insecure_for_tests()
            } else {
                cleis_crypto::KdfParams::default()
            };
            Vault::create(chemin, MOT_DE_PASSE_TEST, kdf)?
        } else {
            LockedVault::open(chemin)?.unlock(MOT_DE_PASSE_TEST)?
        };
        let space = vault.home_space();
        Ok((
            Store {
                vault,
                space,
                chemin: chemin.to_owned(),
            },
            neuf,
        ))
    }

    pub fn charger(&self, base: &mut Base) -> anyhow::Result<()> {
        for sorte in Base::SORTES {
            for v in self.vault.reelin::<serde_json::Value>(sorte)? {
                base.charger(sorte, v);
            }
        }
        Ok(())
    }

    pub fn ecrire(&self, base: &mut Base) -> anyhow::Result<usize> {
        let items = base.prendre_a_ecrire();
        let n = items.len();
        for (sorte, id, v) in items {
            let quand = v.get("modifie").and_then(|m| m.as_i64()).unwrap_or(0);
            self.vault.put_reelin(sorte, &id, self.space, quand, &v)?;
        }
        Ok(n)
    }
}

fn fichier_moi() -> Option<PathBuf> {
    directories::ProjectDirs::from("fr", "Alunites", "Reelin")
        .map(|d| d.config_dir().join("moi.txt"))
}

/// Le nom de la personne sur ce poste (en attendant la connexion par compte).
pub fn lire_moi() -> Option<String> {
    let t = std::fs::read_to_string(fichier_moi()?).ok()?;
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

pub fn ecrire_moi(nom: &str) {
    if let Some(f) = fichier_moi() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, nom);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_dans_le_coffre() {
        let dir = std::env::temp_dir().join(format!("reelin-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let chemin = dir.join("t.cleis");
        let _ = std::fs::remove_file(&chemin);
        let (s, neuf) = Store::ouvrir_a(&chemin, true).unwrap();
        assert!(neuf);
        let mut b = Base::default();
        reelin_core::demo::remplir(&mut b, 1_797_000_000_000);
        let n = s.ecrire(&mut b).unwrap();
        assert!(n > 50);
        drop(s);
        let (s, neuf) = Store::ouvrir_a(&chemin, true).unwrap();
        assert!(!neuf);
        let mut b2 = Base::default();
        s.charger(&mut b2).unwrap();
        assert_eq!(b2.pistes.len(), b.pistes.len());
        assert_eq!(b2.dossiers, b.dossiers);
        assert_eq!(b2.personnes, b.personnes);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
