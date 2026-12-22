//! L'entreprise ouverte sur ce poste (D-47, D-55, D-60) : le bac à sable (coffre local au mot de
//! passe fixe, données fictives) ou l'un des vrais coffres de la personne, à mot de passe, chacun
//! rejoint à une organisation sur un serveur Seamline (Alunites, l'entreprise d'essai « Crayon à
//! papier »…). Un vrai coffre par entreprise : les fiches de Reelin ne disent pas de quelle
//! organisation elles viennent, et un coffre partagé par deux organisations les mêlerait. Le bac
//! à sable ne reçoit jamais les clés d'une vraie organisation. Changer d'entreprise relance
//! Reelin.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lieu {
    /// Le bac à sable.
    Essai,
    /// Un vrai coffre et son organisation (lequel : `coffre_actif`).
    Reel,
}

/// Ce qui est noté dans `entreprise.txt` : « essai », « reel » (le premier vrai coffre) ou
/// « reel:<id> » (un autre).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choix {
    pub lieu: Lieu,
    /// Le vrai coffre : vide pour le premier (`reelin.cleis`), sinon `reelin-<id>.cleis`.
    pub coffre: String,
}

impl Choix {
    fn mot(&self) -> String {
        match self.lieu {
            Lieu::Essai => "essai".into(),
            Lieu::Reel if self.coffre.is_empty() => "reel".into(),
            Lieu::Reel => format!("reel:{}", self.coffre),
        }
    }

    fn depuis(mot: &str) -> Option<Self> {
        let mot = mot.trim();
        match mot {
            "essai" => Some(Choix {
                lieu: Lieu::Essai,
                coffre: String::new(),
            }),
            "reel" => Some(Choix {
                lieu: Lieu::Reel,
                coffre: String::new(),
            }),
            _ => {
                let id = mot.strip_prefix("reel:")?;
                id_valide(id).then(|| Choix {
                    lieu: Lieu::Reel,
                    coffre: id.to_owned(),
                })
            }
        }
    }
}

/// Un identifiant de coffre : quelques lettres ou chiffres, rien qui sorte du dossier.
fn id_valide(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Une entreprise connue de ce poste (registre `entreprises.json`) : son nom et son serveur,
/// notés à chaque ouverture, et la marque « essai » posée dans Réglages › Organisations
/// et connexions.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fiche {
    /// Le coffre (vide : le premier).
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub nom: String,
    #[serde(default)]
    pub adresse: String,
    /// Entreprise d'essai : badge TEST (D-60).
    #[serde(default)]
    pub essai: bool,
}

fn dossiers() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("fr", "Alunites", "Reelin")
}

fn fichier() -> Option<PathBuf> {
    dossiers().map(|d| d.config_dir().join("entreprise.txt"))
}

fn fichier_registre() -> Option<PathBuf> {
    dossiers().map(|d| d.config_dir().join("entreprises.json"))
}

/// Une organisation ajoutée depuis les Réglages, pas encore ouverte : son invitation, gardée
/// jusqu'au redémarrage qui la rejoint, puis effacée (`effacer_attente`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attente {
    /// Le coffre à créer.
    pub id: String,
    /// Le coffre de ce poste dont le mot de passe ouvrira aussi celui-ci.
    pub habituel: Option<String>,
    pub organisation: String,
    pub adresse: String,
    pub code: String,
    #[serde(default)]
    pub nom: String,
    #[serde(default)]
    pub email: String,
}

fn fichier_attentes() -> Option<PathBuf> {
    dossiers().map(|d| d.config_dir().join("organisations-a-rejoindre.json"))
}

fn lire_attentes(f: &Path) -> Vec<Attente> {
    std::fs::read_to_string(f)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Écrit les invitations en attente, lisibles par la personne seule (un code vaut une entrée) ;
/// sans invitation, pas de fichier.
fn ecrire_attentes(f: &Path, l: &[Attente]) -> anyhow::Result<()> {
    use std::io::Write;
    if l.is_empty() {
        return match std::fs::remove_file(f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    }
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(f)?.write_all(&serde_json::to_vec_pretty(l)?)?;
    Ok(())
}

/// L'invitation en attente du coffre `id`.
pub fn attente(id: &str) -> Option<Attente> {
    lire_attentes(&fichier_attentes()?)
        .into_iter()
        .find(|a| a.id == id)
}

/// Garde l'invitation jusqu'au redémarrage ; l'organisation apparaît dans la liste du poste.
pub fn noter_attente(a: Attente) -> anyhow::Result<()> {
    let f = fichier_attentes().ok_or_else(|| anyhow::anyhow!("dossier de réglages introuvable"))?;
    let mut l = lire_attentes(&f);
    l.retain(|x| x.id != a.id);
    let (id, nom, adresse) = (a.id.clone(), a.organisation.clone(), a.adresse.clone());
    l.push(a);
    ecrire_attentes(&f, &l)?;
    noter(&id, &nom, &adresse);
    Ok(())
}

/// Oublie l'invitation du coffre `id`, rejointe ou abandonnée.
pub fn effacer_attente(id: &str) {
    let Some(f) = fichier_attentes() else { return };
    let mut l = lire_attentes(&f);
    let n = l.len();
    l.retain(|a| a.id != id);
    if l.len() != n
        && let Err(e) = ecrire_attentes(&f, &l)
    {
        eprintln!("reelin: invitation à effacer : {e}");
    }
}

/// Abandonne une organisation pas encore rejointe : son invitation et sa ligne de la liste.
pub fn abandonner(id: &str) {
    effacer_attente(id);
    if !chemin_coffre(id).exists() {
        let mut r = lire_registre();
        r.retain(|f| f.id != id);
        ecrire_registre(&r);
    }
}

fn dossier_donnees() -> PathBuf {
    dossiers()
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(std::env::temp_dir)
}

/// Le fichier d'un vrai coffre dans `dossier`.
fn chemin_dans(dossier: &Path, id: &str) -> PathBuf {
    if id.is_empty() {
        dossier.join("reelin.cleis")
    } else {
        dossier.join(format!("reelin-{id}.cleis"))
    }
}

/// Le vrai coffre `id` de ce poste.
pub fn chemin_coffre(id: &str) -> PathBuf {
    chemin_dans(&dossier_donnees(), id)
}

/// Le vrai coffre choisi (à mot de passe), distinct de celui du bac à sable.
pub fn chemin_reel() -> PathBuf {
    chemin_coffre(&lire_choix().coffre)
}

/// L'entreprise à ouvrir : celle choisie la dernière fois, le bac à sable sinon.
pub fn lire_choix() -> Choix {
    fichier()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| Choix::depuis(&t))
        .unwrap_or(Choix {
            lieu: Lieu::Essai,
            coffre: String::new(),
        })
}

pub fn lire() -> Lieu {
    lire_choix().lieu
}

/// Le vrai coffre choisi (vide : le premier).
pub fn coffre_actif() -> String {
    lire_choix().coffre
}

fn ecrire_choix(c: &Choix) -> anyhow::Result<()> {
    let f = fichier().ok_or_else(|| anyhow::anyhow!("dossier de réglages introuvable"))?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(f, c.mot())?;
    Ok(())
}

/// Passe au bac à sable ou au vrai coffre déjà choisi.
pub fn ecrire(lieu: Lieu) -> anyhow::Result<()> {
    let mut c = lire_choix();
    c.lieu = lieu;
    ecrire_choix(&c)
}

/// Passe au vrai coffre `id`.
pub fn ecrire_coffre(id: &str) -> anyhow::Result<()> {
    ecrire_choix(&Choix {
        lieu: Lieu::Reel,
        coffre: id.to_owned(),
    })
}

/// Le vrai coffre choisi existe déjà sur ce poste.
pub fn coffre_reel_existe() -> bool {
    chemin_reel().exists()
}

/// Un identifiant libre pour un coffre de plus : 2, 3…
pub fn nouvel_id() -> String {
    nouvel_id_dans(&dossier_donnees())
}

fn nouvel_id_dans(dossier: &Path) -> String {
    let pris: Vec<String> = lire_registre().into_iter().map(|f| f.id).collect();
    (2..)
        .map(|n: u32| n.to_string())
        .find(|id| !pris.contains(id) && !chemin_dans(dossier, id).exists())
        .unwrap_or_else(|| "2".into())
}

fn lire_registre() -> Vec<Fiche> {
    fichier_registre()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn ecrire_registre(r: &[Fiche]) {
    if let Some(f) = fichier_registre() {
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(t) = serde_json::to_string_pretty(r) {
            let _ = std::fs::write(f, t);
        }
    }
}

/// Les vraies entreprises de ce poste : celles dont le coffre existe, celles qui attendent d'être
/// rejointes, et celle choisie (son coffre peut être en cours de création). Le premier coffre d'abord, puis par ordre d'ajout.
pub fn entreprises() -> Vec<Fiche> {
    liste(lire_registre(), &coffre_actif(), |id| {
        chemin_coffre(id).exists() || attente(id).is_some()
    })
}

fn liste(registre: Vec<Fiche>, actif: &str, existe: impl Fn(&str) -> bool) -> Vec<Fiche> {
    let mut out: Vec<Fiche> = vec![];
    let mut ids: Vec<String> = registre.iter().map(|f| f.id.clone()).collect();
    if !ids.iter().any(|i| i.is_empty()) {
        ids.insert(0, String::new());
    }
    if !ids.iter().any(|i| i == actif) {
        ids.push(actif.to_owned());
    }
    for id in ids {
        if out.iter().any(|f| f.id == id) || (!existe(&id) && id != actif) {
            continue;
        }
        let f = registre
            .iter()
            .find(|f| f.id == id)
            .cloned()
            .unwrap_or_else(|| Fiche {
                id: id.clone(),
                ..Default::default()
            });
        out.push(f);
    }
    out.sort_by_key(|f| !f.id.is_empty());
    out
}

/// Le serveur à proposer pour une organisation de plus : celui de l'organisation choisie, sinon
/// le premier connu ; sans le chemin d'une organisation hébergée (`/o/<nom>`).
pub fn serveur_connu() -> Option<String> {
    serveur_de(&entreprises(), &coffre_actif())
}

fn serveur_de(l: &[Fiche], actif: &str) -> Option<String> {
    l.iter()
        .filter(|f| !f.adresse.is_empty())
        .min_by_key(|f| f.id != actif)
        .map(|f| match f.adresse.split_once("/o/") {
            Some((hote, _)) => hote.to_owned(),
            None => f.adresse.clone(),
        })
}

/// La fiche du coffre `id` (vide si inconnue).
pub fn fiche(id: &str) -> Fiche {
    lire_registre()
        .into_iter()
        .find(|f| f.id == id)
        .unwrap_or_else(|| Fiche {
            id: id.to_owned(),
            ..Default::default()
        })
}

/// Note le nom et le serveur du coffre `id`, lus à son ouverture.
pub fn noter(id: &str, nom: &str, adresse: &str) {
    modifier(id, |f| {
        f.nom = nom.to_owned();
        f.adresse = adresse.to_owned();
    });
}

/// Marque le coffre `id` comme entreprise d'essai (badge TEST), ou l'inverse.
pub fn marquer_essai(id: &str, essai: bool) {
    modifier(id, |f| f.essai = essai);
}

fn modifier(id: &str, change: impl FnOnce(&mut Fiche)) {
    let mut r = lire_registre();
    let i = match r.iter().position(|f| f.id == id) {
        Some(i) => i,
        None => {
            r.push(Fiche {
                id: id.to_owned(),
                ..Default::default()
            });
            r.len() - 1
        }
    };
    let avant = r[i].clone();
    change(&mut r[i]);
    if r[i] != avant {
        ecrire_registre(&r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invitations_en_attente() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("reglages").join("attente.json");
        assert!(lire_attentes(&f).is_empty());
        let a = Attente {
            id: "2".into(),
            habituel: Some(String::new()),
            organisation: "Exemple Studio".into(),
            adresse: "127.0.0.1:8443".into(),
            code: "QJ7B".into(),
            nom: "Léa Martin".into(),
            email: "lea@example-studio.com".into(),
        };
        ecrire_attentes(&f, std::slice::from_ref(&a)).unwrap();
        assert_eq!(lire_attentes(&f), vec![a]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&f).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Plus rien à rejoindre : le code ne reste pas sur le poste.
        ecrire_attentes(&f, &[]).unwrap();
        assert!(!f.exists());
        ecrire_attentes(&f, &[]).unwrap();
    }

    #[test]
    fn serveur_propose() {
        let f = |id: &str, adresse: &str| Fiche {
            id: id.into(),
            adresse: adresse.into(),
            ..Default::default()
        };
        let l = [f("", "a.lan:8443"), f("2", "b.lan:8443/o/essai")];
        assert_eq!(serveur_de(&l, "2").as_deref(), Some("b.lan:8443"));
        assert_eq!(serveur_de(&l, "").as_deref(), Some("a.lan:8443"));
        assert_eq!(serveur_de(&[f("", "")], ""), None);
    }

    #[test]
    fn mots_relus() {
        for c in [
            Choix {
                lieu: Lieu::Essai,
                coffre: String::new(),
            },
            Choix {
                lieu: Lieu::Reel,
                coffre: String::new(),
            },
            Choix {
                lieu: Lieu::Reel,
                coffre: "2".into(),
            },
        ] {
            assert_eq!(Choix::depuis(&c.mot()), Some(c));
        }
        assert_eq!(Choix::depuis("autre"), None);
        // Rien qui sorte du dossier de l'app.
        assert_eq!(Choix::depuis("reel:../x"), None);
        assert_eq!(Choix::depuis("reel:"), None);
    }

    #[test]
    fn chemins() {
        let d = Path::new("/d");
        assert_eq!(chemin_dans(d, ""), Path::new("/d/reelin.cleis"));
        assert_eq!(chemin_dans(d, "2"), Path::new("/d/reelin-2.cleis"));
    }

    #[test]
    fn liste_des_entreprises() {
        let r = vec![
            Fiche {
                id: "3".into(),
                nom: "Crayon à papier".into(),
                essai: true,
                ..Default::default()
            },
            Fiche {
                id: "".into(),
                nom: "Alunites".into(),
                ..Default::default()
            },
            Fiche {
                id: "4".into(),
                nom: "Ancienne".into(),
                ..Default::default()
            },
        ];
        // Le coffre 4 n'existe plus : retiré ; le premier d'abord.
        let l = liste(r.clone(), "", |id| id != "4");
        let noms: Vec<&str> = l.iter().map(|f| f.nom.as_str()).collect();
        assert_eq!(noms, ["Alunites", "Crayon à papier"]);
        // Une entreprise en cours d'ajout (coffre pas encore créé) apparaît.
        let l = liste(r, "5", |id| id.is_empty() || id == "3");
        let ids: Vec<&str> = l.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, ["", "3", "5"]);
        // Aucun registre : le premier coffre seulement s'il existe.
        assert!(liste(vec![], "", |_| false).len() == 1);
        assert!(liste(vec![], "2", |_| false).iter().all(|f| f.id == "2"));
    }
}
