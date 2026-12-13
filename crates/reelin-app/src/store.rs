//! Le coffre local de Reelin : les fiches scellées comme dans Cleis (cleis-store), une sorte
//! `r.…` par type. Version de test : un coffre sur ce poste, sans organisation ; le branchement au
//! serveur de Cleis viendra ensuite (D-08, D-31).

use cleis_core::SpaceId;
use cleis_store::{LockedVault, Vault};
use reelin_core::Base;
use std::path::{Path, PathBuf};

/// Le dossier de l'app sur ce poste (Mac : `~/Library/Application Support/fr.Alunites.Reelin`).
pub fn dossier() -> Option<PathBuf> {
    directories::ProjectDirs::from("fr", "Alunites", "Reelin").map(|d| d.data_dir().to_path_buf())
}

/// Fichier posé par les Réglages : au démarrage suivant, les données de test sont effacées.
const DEMANDE_REINIT: &str = "reinitialiser";

/// Demande l'effacement des données de test, fait au prochain démarrage (fichiers fermés).
pub fn demander_reinitialisation() -> anyhow::Result<()> {
    let d = dossier().ok_or_else(|| anyhow::anyhow!("dossier de l'app introuvable"))?;
    std::fs::create_dir_all(&d)?;
    std::fs::write(d.join(DEMANDE_REINIT), b"")?;
    Ok(())
}

/// Au démarrage, avant l'ouverture des coffres : efface les coffres de test (et leurs fichiers
/// à côté) si une réinitialisation a été demandée. Rend le nombre de fichiers effacés.
pub fn reinitialiser_si_demande() -> usize {
    match dossier() {
        Some(d) => reinitialiser_dans(&d),
        None => 0,
    }
}

fn reinitialiser_dans(d: &Path) -> usize {
    let demande = d.join(DEMANDE_REINIT);
    if !demande.exists() {
        return 0;
    }
    let mut n = 0;
    if let Ok(entrees) = std::fs::read_dir(d) {
        for e in entrees.flatten() {
            let nom = e.file_name().to_string_lossy().to_string();
            if (nom.starts_with("reelin-test.cleis")
                || nom.starts_with("reelin-facturation-test.cleis"))
                && e.path().is_file()
                && std::fs::remove_file(e.path()).is_ok()
            {
                n += 1;
            }
        }
    }
    let _ = std::fs::remove_file(demande);
    n
}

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

    #[test]
    fn reinitialisation_efface_les_coffres_de_test() {
        let d = std::env::temp_dir().join(format!("reelin-reinit-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in [
            "reelin-test.cleis",
            "reelin-test.cleis-wal",
            "reelin-facturation-test.cleis",
            "autre.txt",
        ] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        assert_eq!(super::reinitialiser_dans(&d), 0, "rien sans demande");
        std::fs::write(d.join(super::DEMANDE_REINIT), b"").unwrap();
        assert_eq!(super::reinitialiser_dans(&d), 3);
        assert!(d.join("autre.txt").exists());
        assert!(!d.join(super::DEMANDE_REINIT).exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
