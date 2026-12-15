//! L'entreprise ouverte sur ce poste (D-47, D-55) : le bac à sable (coffre local au mot de passe
//! fixe, données fictives) ou le vrai coffre de la personne, à mot de passe, qui rejoint
//! l'organisation sur le serveur Seamline. Les deux coffres ne se mélangent jamais : le bac à
//! sable ne reçoit pas les clés d'une vraie organisation. Changer d'entreprise relance Reelin.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lieu {
    /// Le bac à sable.
    Essai,
    /// Le vrai coffre et ses organisations.
    Reel,
}

impl Lieu {
    fn mot(self) -> &'static str {
        match self {
            Lieu::Essai => "essai",
            Lieu::Reel => "reel",
        }
    }

    fn depuis(mot: &str) -> Option<Self> {
        match mot.trim() {
            "essai" => Some(Lieu::Essai),
            "reel" => Some(Lieu::Reel),
            _ => None,
        }
    }
}

fn dossiers() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("fr", "Alunites", "Reelin")
}

fn fichier() -> Option<PathBuf> {
    dossiers().map(|d| d.config_dir().join("entreprise.txt"))
}

/// Le vrai coffre de ce poste (à mot de passe), distinct de celui du bac à sable.
pub fn chemin_reel() -> PathBuf {
    dossiers()
        .map(|d| d.data_dir().join("reelin.cleis"))
        .unwrap_or_else(|| std::env::temp_dir().join("reelin.cleis"))
}

/// L'entreprise à ouvrir : celle choisie la dernière fois, le bac à sable sinon.
pub fn lire() -> Lieu {
    fichier()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| Lieu::depuis(&t))
        .unwrap_or(Lieu::Essai)
}

pub fn ecrire(lieu: Lieu) -> anyhow::Result<()> {
    let f = fichier().ok_or_else(|| anyhow::anyhow!("dossier de réglages introuvable"))?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(f, lieu.mot())?;
    Ok(())
}

/// Le vrai coffre existe déjà sur ce poste.
pub fn coffre_reel_existe() -> bool {
    chemin_reel().exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mots_relus() {
        for l in [Lieu::Essai, Lieu::Reel] {
            assert_eq!(Lieu::depuis(l.mot()), Some(l));
        }
        assert_eq!(Lieu::depuis("autre"), None);
    }
}
