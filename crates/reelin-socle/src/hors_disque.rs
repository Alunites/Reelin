//! L'organisation hors du disque (décision locale L-11, comme Cleis 0.5.3 : D-299 de Cleis,
//! S-13 de Seamline). Une organisation jointe par un serveur n'est jamais gardée sur le poste :
//! ses espaces et ses fiches vivent en mémoire (`cleis_store` : base `vol`), relus du serveur à
//! chaque ouverture, les octets des fichiers lus à la demande (`Pull.lazy_blobs`, `/v1/pieces`).
//!
//! Un poste qui l'avait sur le disque (Reelin jusqu'à la 0.7.7) la quitte une fois, au premier
//! tour de synchronisation : ce que le serveur n'a pas lui est envoyé, puis tout est effacé du
//! fichier et relu en mémoire. Serveur injoignable : rien n'est effacé, on reprend au lancement
//! suivant. Logique reprise de `screens/leave_disk.rs` de Cleis 0.5.7 ; la carte qui montre
//! l'avancement attend sa maquette (`plan-connexion.md`).

use crate::app::Session;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Etape {
    /// Comparaison avec le serveur.
    Comparaison,
    /// Envoi de ce que le serveur n'a pas encore.
    Envoi,
    /// Effacement du fichier du poste.
    Effacement,
    /// Effacée du poste ; l'organisation revient du serveur, en mémoire.
    Relecture,
    Fini,
    /// Le serveur n'a pas répondu : rien n'est effacé.
    Injoignable,
}

#[derive(Clone, Debug)]
pub struct HorsDisque {
    /// La clé de l'organisation.
    pub org: String,
    pub nom: String,
    /// Fiches que le fichier du poste tenait au départ.
    pub sur_disque: u64,
    /// Fiches envoyées au serveur depuis.
    pub envoyees: u64,
    pub etape: Etape,
    /// La carte du passage fermée par la personne (le passage, lui, continue).
    pub ferme: bool,
}

/// Avant un tour de synchronisation de `cle` : une organisation d'un serveur dont des espaces
/// sont encore dans le fichier commence à le quitter ; une organisation qui n'y est plus reste
/// en mémoire tout de suite. Un dossier partagé (sans serveur) n'est pas concerné.
pub fn avant(s: &mut Session, cle: &str) {
    let Some(o) = s.org.as_ref() else { return };
    if o.m.in_folder() || s.vault.is_volatile_org(cle) {
        return;
    }
    match s.vault.org_spaces_on_disk(cle) {
        Ok(0) => s.vault.set_volatile(cle),
        Ok(_) => {
            if s.hors_disque.as_ref().is_none_or(|h| h.org != cle) {
                let sur_disque = s.vault.org_on_disk(cle).map(|x| x.0).unwrap_or(0);
                s.hors_disque = Some(HorsDisque {
                    org: cle.to_owned(),
                    nom: o.m.name.clone(),
                    sur_disque,
                    envoyees: 0,
                    etape: Etape::Comparaison,
                    ferme: false,
                });
            }
        }
        Err(_) => {}
    }
}

/// Après un tour qui a joint le serveur (`envoyees` : fiches qu'il a prises) : encore à envoyer,
/// ou tout est chez le serveur et effacé ici, ou la copie complète est revenue en mémoire.
pub fn apres(s: &mut Session, cle: &str, envoyees: usize, refus: bool) {
    let Some(h) = s.hors_disque.as_mut().filter(|h| h.org == cle) else {
        return;
    };
    if s.vault.is_volatile_org(cle) {
        if h.etape == Etape::Relecture {
            let encore = s.org.as_ref().is_some_and(|o| o.again);
            if !encore {
                h.etape = Etape::Fini;
            }
        }
        return;
    }
    h.envoyees += envoyees as u64;
    let en_attente = refus
        || s.vault.org_has_dirty(cle).unwrap_or(true)
        || !s
            .vault
            .org_unsent_purges(cle)
            .unwrap_or_default()
            .is_empty();
    if en_attente {
        h.etape = Etape::Envoi;
        if let Some(o) = s.org.as_mut() {
            o.again = true;
        }
        return;
    }
    h.etape = Etape::Effacement;
    match s.vault.forget_org_here(cle) {
        Ok(_) => {
            s.vault.set_volatile(cle);
            h.etape = Etape::Relecture;
            // Tout de nouveau, depuis le début, en mémoire.
            if let Some(o) = s.org.as_mut() {
                o.again = true;
                o.full.clear();
                o.full_after = None;
            }
        }
        Err(_) => h.etape = Etape::Envoi,
    }
}

/// Le serveur n'a pas répondu pendant le passage : rien n'est effacé.
pub fn injoignable(s: &mut Session, cle: &str) {
    if let Some(h) = s.hors_disque.as_mut().filter(|h| h.org == cle)
        && !s.vault.is_volatile_org(cle)
    {
        h.etape = Etape::Injoignable;
    }
}
