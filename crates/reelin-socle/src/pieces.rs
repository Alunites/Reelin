//! Ce qui touche au disque hors du coffre : noms de fichiers sûrs, pièces ouvertes avec une autre
//! application, lecture bornée des fichiers choisis.

use std::path::{Path, PathBuf};

/// Au-delà, un fichier choisi par la personne n'est pas lu (il figerait l'app).
pub const TAILLE_MAX: u64 = 30 * 1024 * 1024;

/// Ce qui s'ouvre d'un clic : documents et images, jamais ce qui peut lancer un programme.
const OUVRABLES: [&str; 20] = [
    "pdf", "xml", "png", "jpg", "jpeg", "gif", "webp", "heic", "tif", "tiff", "txt", "csv", "xlsx",
    "ods", "docx", "odt", "pptx", "odp", "eml", "rtf",
];

/// Un nom de fichier sans rien qui change de dossier.
pub fn nom_sur(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    s.trim().trim_start_matches('.').to_owned()
}

/// Si ce fichier peut s'ouvrir d'un clic avec l'application du poste.
pub fn ouvrable(nom: &str) -> bool {
    Path::new(nom)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| OUVRABLES.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn dossier() -> PathBuf {
    std::env::temp_dir().join(format!("reelin-pieces-{}", std::process::id()))
}

/// Écrit une pièce déchiffrée dans un dossier que seule cette personne lit, pour l'ouvrir avec
/// une autre application. Un dossier par pièce : deux pièces du même nom ne se recouvrent pas.
pub fn poser(id: &str, nom: &str, octets: &[u8]) -> std::io::Result<PathBuf> {
    let d = dossier().join(nom_sur(id));
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&d)?;
    let f = d.join(nom_sur(nom));
    std::fs::write(&f, octets)?;
    Ok(f)
}

/// Efface les pièces ouvertes, en quittant.
pub fn effacer() {
    let _ = std::fs::remove_dir_all(dossier());
}

/// Lit un fichier choisi par la personne, s'il n'est pas démesuré.
pub fn lire(chemin: &Path) -> Result<Vec<u8>, String> {
    verifier_taille(chemin)?;
    std::fs::read(chemin).map_err(|e| e.to_string())
}

pub fn verifier_taille(chemin: &Path) -> Result<(), String> {
    let n = std::fs::metadata(chemin).map_err(|e| e.to_string())?.len();
    if n > TAILLE_MAX {
        return Err(format!(
            "{} Mo, c'est trop lourd ({} Mo au plus)",
            n / 1024 / 1024,
            TAILLE_MAX / 1024 / 1024
        ));
    }
    Ok(())
}

impl crate::app::SocleApp {
    /// Le droit « exporter » de l'organisation, noté à son journal. Rend le refus à dire.
    pub fn exporter(
        &mut self,
        quoi: String,
        cx: &mut gpui_kit::Context<Self>,
    ) -> Result<(), &'static str> {
        let Some(s) = self.session() else {
            return Err("Reelin est verrouillé.");
        };
        // Hors organisation, les données sont à la personne seule.
        let Some(o) = &s.org else { return Ok(()) };
        if !o
            .me()
            .is_some_and(|m| m.export || cleis_core::org::is_admin_role(&m.role))
        {
            return Err("Votre organisation ne vous permet pas d'exporter.");
        }
        let espace = crate::billing::space(s);
        self.org_log(cleis_core::org::Action::Exported, espace, quoi, cx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_piece_ne_sort_pas_de_son_dossier() {
        assert_eq!(nom_sur("../a/b:c.pdf"), "-a-b-c.pdf");
        for nom in ["../../fuite.pdf", "/etc/fuite.pdf", "..\\fuite.pdf"] {
            let f = poser("../id", nom, b"x").unwrap();
            assert!(f.starts_with(dossier()), "{f:?}");
            assert!(!f.to_string_lossy().contains("/../"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(dossier()).unwrap().permissions().mode();
            assert_eq!(m & 0o777, 0o700);
        }
        effacer();
        assert!(!dossier().exists());
        assert!(ouvrable("Facture.PDF"));
        for nom in ["a.command", "a.exe", "a.app", "a.xlsm", "a.pdf.sh", "a"] {
            assert!(!ouvrable(nom), "{nom}");
        }
    }
}
