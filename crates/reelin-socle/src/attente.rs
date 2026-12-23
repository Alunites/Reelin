//! Ce qui n'est pas encore parti au serveur (audit du 24/12/2026). Une organisation vit en mémoire
//! (L-11) : une coupure, ou l'app quittée hors connexion, emportait les dernières modifications.
//! Elles sont maintenant gardées à côté du coffre jusqu'à ce que le serveur les ait, dans la forme
//! où il les reçoit : scellées par la clé de leur espace, que le poste n'a pas sans le serveur ou
//! un collègue. Le fichier disparaît dès que tout est parti.

use crate::app::{Session, SocleApp};
use cleis_core::org::Changes;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

fn chemin(coffre: &Path, org: &str) -> PathBuf {
    let mut p = coffre.as_os_str().to_owned();
    p.push(format!(".attente-{org}.json"));
    p.into()
}

/// Ce qu'une ouverture précédente n'a pas pu envoyer.
pub fn lire(coffre: &Path, org: &str) -> Changes {
    std::fs::read(chemin(coffre, org))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Les changements à envoyer : ceux d'une ouverture précédente, puis ceux de celle-ci.
fn a_envoyer(s: &Session) -> Option<(String, Changes)> {
    let o = s.org.as_ref()?;
    let org = o.m.key();
    let mut c = o.attente.clone();
    let rows = s.vault.org_dirty(&org).unwrap_or_default();
    c.rows
        .retain(|r| !rows.iter().any(|x| (&x.kind, &x.id) == (&r.kind, &r.id)));
    c.rows.extend(rows);
    c.purged
        .extend(s.vault.org_unsent_purges(&org).unwrap_or_default());
    Some((org, c))
}

/// Combien de fiches attendent le serveur (les morceaux de fichiers ne comptent pas).
pub fn combien(s: &Session) -> usize {
    a_envoyer(s).map_or(0, |(_, c)| {
        c.rows.iter().filter(|r| r.kind != "blob").count() + c.purged.len()
    })
}

fn ecrire(f: &Path, c: &Changes) -> std::io::Result<()> {
    use std::io::Write;
    let provisoire = f.with_extension("json.tmp");
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut w = o.open(&provisoire)?;
    w.write_all(&serde_json::to_vec(c)?)?;
    w.sync_all()?;
    std::fs::rename(&provisoire, f)
}

impl SocleApp {
    /// Met le fichier d'attente à jour : chaque seconde, avant de demander un numéro de facture et
    /// en quittant. N'écrit que si quelque chose a changé.
    pub fn garder_attente(&mut self) {
        if self.demo {
            return;
        }
        let coffre = self.path.clone();
        for org in self.org_keys() {
            self.in_org(&org, |app| {
                let Some(s) = app.session() else { return };
                // Gardée dans le fichier du poste : rien ne se perd.
                if !s.vault.is_volatile_org(&org) {
                    return;
                }
                let Some((_, c)) = a_envoyer(s) else { return };
                let mut h = std::collections::hash_map::DefaultHasher::new();
                for r in &c.rows {
                    (&r.kind, &r.id, r.changed).hash(&mut h);
                }
                c.purged.hash(&mut h);
                let marque = h.finish();
                let Some(o) = s.org.as_mut() else { return };
                if o.attente_ecrite == Some(marque) {
                    return;
                }
                let f = chemin(&coffre, &org);
                let r = if c.rows.is_empty() && c.purged.is_empty() {
                    match std::fs::remove_file(&f) {
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                        _ => Ok(()),
                    }
                } else {
                    ecrire(&f, &c)
                };
                match r {
                    Ok(()) => o.attente_ecrite = Some(marque),
                    Err(e) => eprintln!("Changements en attente non gardés : {e}"),
                }
            });
        }
    }
}
