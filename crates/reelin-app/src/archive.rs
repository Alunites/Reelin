//! Export complet de l'entreprise, côté app (décision D-57, étape 11) : les fiches lues dans la
//! session (Reelin, facturation, contacts, lignes de projets) et les justificatifs d'achat,
//! rangés dans une `reelin_core::archive::Archive`, puis chiffrés par un mot de passe choisi à
//! l'export (Argon2id et AES-256-GCM de Seamline). Le fichier n'est jamais écrit en clair.
//!
//! La reprise ajoute à l'entreprise ouverte les fiches d'une archive qui n'y sont pas, sans
//! toucher à celles qui y sont (`reelin_core::archive::reprise`). La page des Réglages est dans
//! `screens/sauvegarde.rs`.

use reelin_core::archive::{Archive, Fichier, Reprise, verifier};
use reelin_core::facturation::Purchase;
use reelin_core::{Base, Fiche};
use reelin_socle::app::Session;
use reelin_socle::billing::{self as b, Rec, VersCleis};
use seamline_crypto::{KdfParams, derive_master_key, open, random_bytes, seal};

/// En-tête d'un fichier d'archive chiffré.
const ENTETE: &[u8] = b"REELIN-ARCHIVE-1\n";

fn fiches<R: Rec>(a: &mut Archive, liste: &[R]) {
    for r in liste {
        if let Ok(v) = serde_json::to_value(r) {
            a.ajouter(R::KIND, &r.key(), &r.space().to_string(), v);
        }
    }
}

fn reelin<'a, T: Fiche + serde::Serialize + 'a>(
    a: &mut Archive,
    liste: impl IntoIterator<Item = &'a T>,
) {
    for f in liste {
        if let Ok(v) = serde_json::to_value(f) {
            a.ajouter(T::SORTE, f.id(), "reelin", v);
        }
    }
}

/// Le justificatif d'un achat, lu et déchiffré : son nom et son contenu (absent s'il n'est pas
/// encore arrivé).
pub fn justificatif(s: &Session, p: &Purchase) -> Option<(String, Vec<u8>)> {
    let (cle, nom) = p.file.as_ref()?;
    Some((
        nom.clone(),
        reelin_socle::screens::bill_docs::lire_fichier(s, p.space.c(), cle)?,
    ))
}

/// Toute l'entreprise ouverte, en clair (à chiffrer avant de l'écrire).
pub fn exporter(s: &Session, base: &Base, entreprise: &str, maintenant: i64) -> Archive {
    let mut a = toutes_les_fiches(s, base, entreprise, maintenant);
    let bi = &s.billing;
    let joints = (bi.purchases.iter().map(|p| (p.space, &p.file)))
        .chain(bi.recues.iter().map(|r| (r.space, &r.fichier)))
        .chain(bi.invoices.iter().map(|i| (i.space, &i.pdf)));
    for (espace, fichier) in joints {
        if let Some((cle, nom)) = fichier
            && let Some(octets) = reelin_socle::screens::bill_docs::lire_fichier(s, espace.c(), cle)
        {
            a.fichiers.retain(|x| x.cle != *cle);
            a.fichiers.push(Fichier::de(cle, nom, &octets));
        }
    }
    a
}

/// Les fiches, sans les justificatifs.
pub fn toutes_les_fiches(s: &Session, base: &Base, entreprise: &str, maintenant: i64) -> Archive {
    let mut a = Archive::nouvelle(entreprise, maintenant);
    reelin(&mut a, std::iter::once(&base.reglages));
    reelin(&mut a, base.marques.values());
    reelin(&mut a, base.societes.values());
    reelin(&mut a, base.personnes.values());
    reelin(&mut a, base.pistes.values());
    reelin(&mut a, base.echanges.values());
    reelin(&mut a, base.faits.values());
    reelin(&mut a, base.dossiers.values());
    reelin(&mut a, base.fichiers.values());
    reelin(&mut a, base.lots.values());
    reelin(&mut a, std::iter::once(&base.correspondances));
    reelin(&mut a, base.objectifs.values());
    reelin(&mut a, base.membres.values());
    reelin(&mut a, std::iter::once(&base.droits));
    reelin(&mut a, std::iter::once(&base.profils));
    reelin(&mut a, std::iter::once(&base.regles));
    reelin(&mut a, base.recherches.values());
    reelin(&mut a, base.depenses.values());
    reelin(&mut a, base.modeles.values());
    // Les clés des IA (`r.key`) restent dans le coffre : une archive se transmet.
    for c in &s.contacts {
        if let Ok(v) = serde_json::to_value(c) {
            let dossier = (s.spaces.iter())
                .find(|sp| sp.id == c.space)
                .map(|sp| sp.name.as_str())
                .unwrap_or_default();
            a.ajouter("contact", &c.id.to_string(), dossier, v);
        }
    }
    let bi = &s.billing;
    fiches(&mut a, &bi.markers);
    fiches(&mut a, &bi.settings);
    fiches(&mut a, &bi.rates);
    fiches(&mut a, &bi.quotes);
    fiches(&mut a, &bi.invoices);
    fiches(&mut a, &bi.purchases);
    fiches(&mut a, &bi.projects);
    fiches(&mut a, &bi.shared);
    fiches(&mut a, &bi.catalogue);
    fiches(&mut a, &bi.couts);
    fiches(&mut a, &bi.temps);
    fiches(&mut a, &bi.emissions);
    fiches(&mut a, &bi.orders);
    fiches(&mut a, &bi.modeles);
    fiches(&mut a, &bi.conditions);
    fiches(&mut a, &bi.envois);
    fiches(&mut a, &bi.recues);
    fiches(&mut a, &bi.relances);
    fiches(&mut a, &bi.anciens);
    fiches(&mut a, &bi.journal);
    for p in b::projects_et_doublons(s) {
        a.ajouter(
            "projet",
            &p.page.to_string(),
            "",
            serde_json::json!({
                "no": p.no,
                "name": p.name,
                "client": p.client,
                "due": p.due,
                "done": p.done,
            }),
        );
    }
    a
}

/// Les fiches de Reelin d'une reprise, chargées et notées à écrire. Rend leur nombre.
pub fn reprendre_base(base: &mut Base, r: &Reprise) -> usize {
    let mut n = 0;
    for l in &r.fiches {
        if let Some(sorte) = Base::SORTES.into_iter().find(|s| *s == l.sorte) {
            base.charger(sorte, l.contenu.clone());
            base.a_ecrire.push((sorte, l.id.clone(), l.contenu.clone()));
            n += 1;
        }
    }
    n
}

/// L'archive chiffrée par le mot de passe (en-tête, sel, réglages Argon2id, puis le JSON scellé).
pub fn chiffrer(a: &Archive, mot_de_passe: &str) -> Result<Vec<u8>, String> {
    if mot_de_passe.chars().count() < 12 {
        return Err("Mot de passe trop court : 12 caractères au moins.".into());
    }
    let clair = a.en_json().map_err(|e| e.to_string())?;
    let sel: [u8; 16] = random_bytes().map_err(|e| e.to_string())?;
    let p = KdfParams::default();
    let cle = derive_master_key(mot_de_passe, &sel, p).map_err(|e| e.to_string())?;
    let scelle = seal(&cle.encryption, ENTETE, &clair).map_err(|e| e.to_string())?;
    let mut out = ENTETE.to_vec();
    out.extend_from_slice(&sel);
    for v in [p.memory_kib, p.iterations, p.parallelism] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&scelle);
    Ok(out)
}

/// L'archive relue : mauvais mot de passe, fichier modifié ou étranger refusés.
pub fn dechiffrer(octets: &[u8], mot_de_passe: &str) -> Result<Archive, String> {
    let reste = octets
        .strip_prefix(ENTETE)
        .ok_or("Ce fichier n'est pas une archive de Reelin.")?;
    if reste.len() < 28 {
        return Err("Archive tronquée.".into());
    }
    let sel: [u8; 16] = reste[..16].try_into().expect("16 octets");
    let lu = |i: usize| u32::from_le_bytes(reste[16 + 4 * i..20 + 4 * i].try_into().expect("4"));
    let p = KdfParams {
        memory_kib: lu(0),
        iterations: lu(1),
        parallelism: lu(2),
    };
    if p.memory_kib < KdfParams::FLOOR_MEMORY_KIB || p.iterations < KdfParams::FLOOR_ITERATIONS {
        return Err("Archive aux réglages de chiffrement trop faibles.".into());
    }
    let cle = derive_master_key(mot_de_passe, &sel, p).map_err(|e| e.to_string())?;
    let clair = open(&cle.encryption, ENTETE, &reste[28..])
        .map_err(|_| "Mot de passe faux, ou archive modifiée.".to_owned())?;
    Archive::depuis_json(&clair).map_err(|e| e.to_string())
}

/// Essai sans fenêtre (`--exporter FICHIER`, bac à sable seulement) : exporte, chiffre, relit et
/// vérifie ; rend le compte rendu.
pub fn essai(s: &Session, base: &Base, chemin: &str, maintenant: i64) -> Result<String, String> {
    let a = exporter(s, base, "Bac à sable", maintenant);
    let mot = std::env::var("REELIN_EXPORT_MOT_DE_PASSE")
        .unwrap_or_else(|_| "essai-export-fictif".into());
    let octets = chiffrer(&a, &mot)?;
    std::fs::write(chemin, &octets).map_err(|e| e.to_string())?;
    let relue = dechiffrer(&std::fs::read(chemin).map_err(|e| e.to_string())?, &mot)?;
    let v = verifier(&relue);
    let ecarts = reelin_core::archive::ecarts(&a, &relue);
    let clair_visible = octets
        .windows(a.entreprise.len())
        .any(|w| w == a.entreprise.as_bytes());
    Ok(format!(
        "fiches {} {:?}\nfichiers {}\nliens cassés {:?}\nfichiers manquants {:?}\nfichiers abîmés {:?}\ndoublons {:?}\nécarts après relecture {:?}\nmauvais mot de passe refusé {}\nnom de l'entreprise lisible dans le fichier {}",
        relue.fiches.len(),
        v.par_sorte,
        relue.fichiers.len(),
        v.liens_casses,
        v.fichiers_manquants,
        v.fichiers_abimes,
        v.doublons,
        ecarts,
        dechiffrer(&octets, "un autre mot de passe").is_err(),
        clair_visible,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chiffree_relue_et_protegee() {
        let mut a = Archive::nouvelle("Exemple Studio", 1);
        a.ajouter(
            "r.brand",
            "m1",
            "reelin",
            serde_json::json!({"nom": "Marque Exemple"}),
        );
        a.fichiers
            .push(Fichier::de("blob-1", "facture.pdf", b"%PDF exemple"));
        let mot = "mot de passe fictif d'essai";
        let o = chiffrer(&a, mot).unwrap();
        assert!(o.starts_with(ENTETE));
        assert!(
            !o.windows(14).any(|w| w == b"Exemple Studio"),
            "rien en clair"
        );
        assert_eq!(dechiffrer(&o, mot).unwrap(), a);
        assert!(dechiffrer(&o, "autre mot de passe fictif").is_err());
        let mut abime = o.clone();
        let n = abime.len() - 3;
        abime[n] ^= 1;
        assert!(dechiffrer(&abime, mot).is_err(), "modification détectée");
        assert!(dechiffrer(b"{}", mot).is_err());
        assert!(chiffrer(&a, "court").is_err());
    }
}
