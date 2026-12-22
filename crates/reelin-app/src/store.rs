//! Où Reelin range ses données : dans le coffre de la session de Cleis qu'il embarque (D-38).
//! Ses fiches propres sont des sortes `r.…` ; personnes et sociétés sont des contacts de Cleis
//! (`contacts.rs`). Version de test : un coffre sur ce poste ; au branchement, la même session
//! ouvrira l'organisation du serveur (D-08).

use cleis_core::SpaceId;
use cleis_store::Vault;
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

/// Lit les fiches de Reelin (sortes `r.…`) du coffre de la session, puis les contacts (D-38).
/// Rend `true` si le coffre n'a encore aucune piste (premier lancement).
pub fn charger(
    vault: &Vault,
    contacts: &[cleis_core::Contact],
    base: &mut Base,
) -> anyhow::Result<bool> {
    let mut vide = true;
    for sorte in Base::SORTES {
        for v in vault.reelin::<serde_json::Value>(sorte)? {
            if sorte == "r.lead" {
                vide = false;
            }
            base.charger(sorte, v);
        }
    }
    crate::contacts::relire(base, contacts);
    Ok(vide)
}

/// Écrit les fiches de Reelin notées à écrire dans `space`, et rend les notes (les personnes et
/// sociétés y sont, pour leurs contacts).
pub fn ecrire_fiches(
    vault: &Vault,
    space: SpaceId,
    base: &mut Base,
) -> anyhow::Result<Vec<(&'static str, String, serde_json::Value)>> {
    let items = base.prendre_a_ecrire();
    for (sorte, id, v) in &items {
        let quand = v.get("modifie").and_then(|m| m.as_i64()).unwrap_or(0);
        vault.put_reelin(sorte, id, space, quand, v)?;
    }
    Ok(items)
}

/// Enregistre ce qui a changé dans la session de Cleis : fiches de Reelin, contacts, et le
/// passage des nouveaux clients au dossier partagé.
pub fn ecrire(
    app: &mut reelin_socle::app::SocleApp,
    base: &mut Base,
    cx: &mut gpui_kit::Context<reelin_socle::app::SocleApp>,
) -> anyhow::Result<usize> {
    if base.a_ecrire.is_empty() {
        return Ok(0);
    }
    let prospection = app
        .reelin_prospection(cx)
        .ok_or_else(|| anyhow::anyhow!("dossier Prospection introuvable"))?;
    // D-55 : l'espace « Reelin » de l'organisation pour le vrai coffre ; le coffre lui-même pour
    // le bac à sable.
    let space = app
        .reelin_espace_fiches(cx)
        .ok_or_else(|| anyhow::anyhow!("espace des fiches introuvable"))?;
    let s = app
        .session()
        .ok_or_else(|| anyhow::anyhow!("coffre fermé"))?;
    let notes = ecrire_fiches(&s.vault, space, base)?;
    let w = crate::contacts::preparer(base, &notes, &s.contacts, prospection);
    let n = notes.len();
    for c in w.contacts {
        if !app.reelin_put_contact(c) {
            anyhow::bail!("contact non enregistré");
        }
    }
    if !w.a_partager.is_empty()
        && let Some(to) = app.reelin_dossier_partage()
    {
        app.reelin_deplacer(w.a_partager, to, cx);
    }
    Ok(n)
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

fn fichier_canal() -> Option<PathBuf> {
    directories::ProjectDirs::from("fr", "Alunites", "Reelin")
        .map(|d| d.config_dir().join("canal.txt"))
}

fn fichier_onglets() -> Option<PathBuf> {
    directories::ProjectDirs::from("fr", "Alunites", "Reelin")
        .map(|d| d.config_dir().join("onglets.txt"))
}

/// L'ordre des onglets du haut sur ce poste (vide : l'ordre habituel).
pub fn lire_onglets() -> String {
    fichier_onglets()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .unwrap_or_default()
}

pub fn ecrire_onglets(ordre: &str) {
    if let Some(f) = fichier_onglets() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, ordre);
    }
}

/// Le circuit des versions de ce poste : bêta (pré-versions comprises) ou stable (D-47).
pub fn lire_canal_beta() -> bool {
    fichier_canal()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .is_some_and(|t| t.trim() == "beta")
}

pub fn ecrire_canal_beta(beta: bool) {
    if let Some(f) = fichier_canal() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, if beta { "beta" } else { "stable" });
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
        let v = Vault::create(
            &chemin,
            "x",
            seamline_crypto::KdfParams::insecure_for_tests(),
        )
        .unwrap();
        let space = v.home_space();
        let mut b = Base::default();
        reelin_core::demo::remplir(&mut b, 1_797_000_000_000);
        let notes = ecrire_fiches(&v, space, &mut b).unwrap();
        assert!(notes.len() > 50);
        let w = crate::contacts::preparer(&b, &notes, &[], space);
        for c in &w.contacts {
            v.put_contact(c).unwrap();
        }
        let contacts = v.contacts().unwrap();
        let mut b2 = Base::default();
        assert!(!charger(&v, &contacts, &mut b2).unwrap());
        assert_eq!(b2.pistes.len(), b.pistes.len());
        assert_eq!(b2.dossiers, b.dossiers);
        assert_eq!(b2.personnes.len(), b.personnes.len());
        assert_eq!(b2.societes.len(), b.societes.len());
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
