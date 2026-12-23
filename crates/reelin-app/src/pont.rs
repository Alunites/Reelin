//! L'application d'IA d'une personne parle à son Reelin ouvert (MCP, L-17).
//!
//! L'application lance `reelin --mcp`, un relais sans fenêtre : il porte ses lignes jusqu'à la
//! fenêtre ouverte, par une adresse de ce poste seulement. Un jeton neuf à chaque ouverture, dans
//! un fichier que seul l'utilisateur du poste lit, ferme la porte aux autres programmes du réseau
//! et aux pages web. Le relais ne garde rien et ne connaît aucune fiche.

use crate::app::{ReelinApp, maintenant};
use gpui_kit::Context;
use reelin_core::Base;
use reelin_core::mcp::{Connexion, repondre};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::mpsc;

/// Une ligne de MCP est petite ; au-delà, on raccroche.
const LIGNE_MAX: u64 = 4 << 20;

/// Une ligne reçue, et où répondre.
struct Demande {
    liaison: u64,
    ligne: String,
    reponse: std::sync::mpsc::Sender<Option<String>>,
}

/// La porte ouverte ; la lâcher la ferme.
pub struct Pont {
    port: u16,
    ferme: Arc<AtomicBool>,
    liaisons: HashMap<u64, Connexion>,
}

impl Drop for Pont {
    fn drop(&mut self) {
        self.ferme.store(true, Ordering::Relaxed);
        // Réveille l'attente, qui voit la fermeture.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
    }
}

/// Où le relais trouve la porte. Sa présence veut dire : ce poste a relié une application.
fn adresse() -> Option<PathBuf> {
    crate::store::dossier().map(|d| d.join("claude.json"))
}

fn ecrire_prive(chemin: &Path, texte: &str) -> std::io::Result<()> {
    if let Some(d) = chemin.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(chemin)?.write_all(texte.as_bytes())
}

/// Écoute sur ce poste ; chaque liaison a son fil.
fn ecouter(chemin: &Path) -> std::io::Result<(Pont, mpsc::UnboundedReceiver<Demande>)> {
    let porte = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = porte.local_addr()?.port();
    let jeton = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    ecrire_prive(chemin, &json!({"port": port, "jeton": jeton}).to_string())?;
    let (tx, rx) = mpsc::unbounded_channel();
    let ferme = Arc::new(AtomicBool::new(false));
    let fini = ferme.clone();
    std::thread::spawn(move || {
        for (n, flux) in porte.incoming().enumerate() {
            if fini.load(Ordering::Relaxed) {
                break;
            }
            if let Ok(flux) = flux {
                let (tx, jeton, fini) = (tx.clone(), jeton.clone(), fini.clone());
                std::thread::spawn(move || servir(flux, n as u64, &jeton, &tx, &fini));
            }
        }
    });
    Ok((
        Pont {
            port,
            ferme,
            liaisons: HashMap::new(),
        },
        rx,
    ))
}

fn lire_ligne(r: &mut impl BufRead) -> Option<String> {
    let mut l = String::new();
    let n = r.take(LIGNE_MAX).read_line(&mut l).ok()?;
    (n > 0 && l.ends_with('\n')).then(|| l.trim_end().to_owned())
}

fn servir(
    flux: TcpStream,
    liaison: u64,
    jeton: &str,
    tx: &mpsc::UnboundedSender<Demande>,
    ferme: &AtomicBool,
) {
    let Ok(mut sortie) = flux.try_clone() else {
        return;
    };
    // Qui ne se présente pas vite est raccroché.
    let attente = std::time::Duration::from_secs(5);
    let _ = flux.set_read_timeout(Some(attente));
    let mut entree = BufReader::new(flux);
    if lire_ligne(&mut entree).as_deref() != Some(jeton) {
        return;
    }
    if entree.get_ref().set_read_timeout(None).is_err() {
        return;
    }
    while let Some(ligne) = lire_ligne(&mut entree) {
        let (reponse, attendue) = std::sync::mpsc::channel();
        let d = Demande {
            liaison,
            ligne,
            reponse,
        };
        if ferme.load(Ordering::Relaxed) || tx.send(d).is_err() {
            return;
        }
        match attendue.recv() {
            Ok(Some(r)) if writeln!(sortie, "{r}").is_ok() => {}
            Ok(None) => {}
            _ => return,
        }
    }
}

impl ReelinApp {
    /// Rouvre la porte au démarrage si ce poste a relié une application.
    pub fn reprendre_pont(&mut self, cx: &mut Context<Self>) {
        if self.base.droits.mcp && adresse().is_some_and(|a| a.exists()) {
            self.ouvrir_pont(cx);
        }
    }

    pub fn ouvrir_pont(&mut self, cx: &mut Context<Self>) {
        // La démonstration ne touche ni aux réglages de ce poste ni à ses applications.
        if self.pont.is_some() || self.demo {
            return;
        }
        let Some(chemin) = adresse() else { return };
        let (pont, mut rx) = match ecouter(&chemin) {
            Ok(x) => x,
            Err(e) => {
                self.toast = Some(format!("Connexion impossible : {e}"));
                return;
            }
        };
        self.pont = Some(pont);
        cx.spawn(async move |this, cx| {
            while let Some(d) = rx.recv().await {
                let r = this.update(cx, |this, cx| this.repondre_ia(d.liaison, &d.ligne, cx));
                let Ok(r) = r else { return };
                let _ = d.reponse.send(r.map(|v| v.to_string()));
            }
        })
        .detach();
    }

    /// Répond à l'IA de la personne, avec les fiches ouvertes devant elle.
    fn repondre_ia(&mut self, liaison: u64, ligne: &str, cx: &mut Context<Self>) -> Option<Value> {
        if !self.charge || self.coffre_ferme(cx) {
            return sans_reelin(
                ligne,
                "Reelin est verrouillé : demande à la personne de l'ouvrir.",
            );
        }
        // Ce qui est en train d'être tapé passe avant.
        self.garder_message(cx);
        let mut c = self
            .pont
            .as_mut()?
            .liaisons
            .remove(&liaison)
            .unwrap_or_default();
        let r = repondre(
            &mut self.base,
            &mut c,
            ligne,
            &self.aujourdhui,
            maintenant(),
        );
        let lot = c.lot().map(str::to_owned);
        if let Some(p) = &mut self.pont {
            p.liaisons.insert(liaison, c);
        }
        // Une fenêtre cachée ne se redessine pas : on écrit sans l'attendre.
        if !self.base.a_jour() {
            if lot.is_some() {
                self.ajouts_ia = lot;
            }
            self.ecrire(cx);
        }
        cx.notify();
        r
    }

    /// Inscrit Reelin dans l'application Claude de ce poste, en gardant le reste de ses réglages.
    pub fn relier_claude(&mut self, cx: &mut Context<Self>) {
        self.ouvrir_pont(cx);
        if self.pont.is_none() {
            return;
        }
        self.toast = Some(match inscrire(&reglages_claude()) {
            Ok(()) => "Claude est relié : quitte-le et rouvre-le pour qu'il voie Reelin".into(),
            Err(e) => format!("Claude n'a pas pu être relié : {e}"),
        });
    }

    pub fn couper_claude(&mut self) {
        self.pont = None;
        if let Some(a) = adresse() {
            let _ = std::fs::remove_file(a);
        }
        self.toast = Some("Coupé : Claude ne peut plus rien voir ni ajouter".into());
    }
}

// ------------------------------------------------------------------ l'application Claude

/// Comment une application lance le relais.
fn lancement() -> Value {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "reelin".into());
    json!({"command": exe, "args": ["--mcp"]})
}

pub fn configuration() -> String {
    let c = json!({"mcpServers": {"reelin": lancement()}});
    serde_json::to_string_pretty(&c).unwrap_or_default()
}

fn reglages_claude() -> Option<PathBuf> {
    let d = directories::BaseDirs::new()?;
    Some(d.config_dir().join("Claude/claude_desktop_config.json"))
}

fn inscrire(chemin: &Option<PathBuf>) -> Result<(), String> {
    let chemin = chemin.as_ref().ok_or("dossier introuvable")?;
    if !chemin.parent().is_some_and(Path::exists) {
        return Err("l'application Claude n'est pas installée sur ce poste.".into());
    }
    let avant = match std::fs::read_to_string(chemin) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let mut v: Value = if avant.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&avant).map_err(|_| "ses réglages sont illisibles".to_owned())?
    };
    let racine = v.as_object_mut().ok_or("ses réglages sont illisibles")?;
    racine
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("ses réglages sont illisibles")?
        .insert("reelin".into(), lancement());
    let texte = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    // À côté puis renommé : une coupure ne laisse pas des réglages à moitié écrits.
    let neuf = chemin.with_extension("json.reelin");
    ecrire_prive(&neuf, &texte).map_err(|e| e.to_string())?;
    std::fs::rename(&neuf, chemin).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ le relais

/// Reelin fermé ou verrouillé : l'IA se présente et voit les outils, mais aucun n'agit.
fn sans_reelin(ligne: &str, pourquoi: &str) -> Option<Value> {
    let m: Value = serde_json::from_str(ligne).unwrap_or_default();
    if m["method"] != "tools/call" {
        return repondre(
            &mut Base::default(),
            &mut Connexion::default(),
            ligne,
            "",
            0,
        );
    }
    Some(json!({
        "jsonrpc": "2.0", "id": m["id"],
        "result": {"content": [{"type": "text", "text": pourquoi}], "isError": true}
    }))
}

struct Fil {
    entree: BufReader<TcpStream>,
    sortie: TcpStream,
}

impl Fil {
    /// Se relie à Reelin s'il est ouvert, et lui présente l'application.
    fn ouvrir(chemin: &Path, presentation: Option<&str>) -> Option<Self> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(chemin).ok()?).ok()?;
        let port = u16::try_from(v["port"].as_u64()?).ok()?;
        let flux = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).ok()?;
        let mut f = Fil {
            sortie: flux.try_clone().ok()?,
            entree: BufReader::new(flux),
        };
        writeln!(f.sortie, "{}", v["jeton"].as_str()?).ok()?;
        if let Some(p) = presentation {
            f.porter(p, true)?;
        }
        Some(f)
    }

    /// Porte une ligne ; la réponse n'est attendue que pour une question.
    fn porter(&mut self, ligne: &str, question: bool) -> Option<String> {
        writeln!(self.sortie, "{ligne}").ok()?;
        if question {
            lire_ligne(&mut self.entree)
        } else {
            Some(String::new())
        }
    }
}

/// `reelin --mcp` : porte les lignes entre l'application d'IA et la fenêtre de Reelin.
pub fn relais() {
    if let Some(chemin) = adresse() {
        relayer(&chemin, std::io::stdin().lock(), std::io::stdout().lock());
    }
}

fn relayer(chemin: &Path, mut entree: impl BufRead, mut sortie: impl Write) {
    let mut fil: Option<Fil> = None;
    let mut presentation: Option<String> = None;
    while let Some(ligne) = lire_ligne(&mut entree) {
        if ligne.is_empty() {
            continue;
        }
        let m: Value = serde_json::from_str(&ligne).unwrap_or_default();
        let question = m.get("id").is_some();
        let bonjour = m["method"] == "initialize";
        if bonjour {
            // Une nouvelle présentation : la liaison repart de zéro.
            presentation = Some(ligne.clone());
            fil = None;
        }
        // Reelin a redémarré, ou la liaison a sauté : deux reprises. Rejouer un ajout est sans
        // danger, un contact déjà connu est refusé.
        let mut r = None;
        for essai in 0..3 {
            if essai > 0 && chemin.exists() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if fil.is_none() {
                fil = Fil::ouvrir(chemin, presentation.as_deref().filter(|_| !bonjour));
            }
            r = fil.as_mut().and_then(|f| f.porter(&ligne, question));
            if r.is_some() {
                break;
            }
            fil = None;
        }
        if r.is_none() {
            r = sans_reelin(
                &ligne,
                "Reelin n'est pas ouvert sur ce poste : demande à la personne de l'ouvrir.",
            )
            .map(|v| v.to_string());
        }
        if question
            && let Some(r) = r
            && (writeln!(sortie, "{r}").is_err() || sortie.flush().is_err())
        {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier(nom: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("reelin-pont-{nom}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn passer(chemin: &Path, lignes: &[&str]) -> Vec<Value> {
        let mut sortie = vec![];
        let entree = lignes.iter().map(|l| format!("{l}\n")).collect::<String>();
        relayer(chemin, entree.as_bytes(), &mut sortie);
        String::from_utf8(sortie)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    const BONJOUR: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"Claude"}}}"#;
    const PRET: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    const APPEL: &str = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"voir_objectifs","arguments":{}}}"#;

    /// Reelin fermé : l'application voit les outils, et un appel dit quoi faire.
    #[test]
    fn ferme_il_le_dit() {
        let v = passer(&dossier("ferme").join("rien.json"), &[BONJOUR, PRET, APPEL]);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0]["result"]["serverInfo"]["name"], "reelin");
        assert_eq!(v[1]["result"]["isError"], true);
    }

    /// Ouvert : les lignes arrivent à la fenêtre, et sa réponse revient.
    #[test]
    fn ouvert_il_porte() {
        let chemin = dossier("ouvert").join("claude.json");
        let (pont, mut rx) = ecouter(&chemin).unwrap();
        std::thread::spawn(move || {
            let mut b = Base::default();
            b.droits.mcp = true;
            let mut c = Connexion::default();
            while let Some(d) = rx.blocking_recv() {
                let r = repondre(&mut b, &mut c, &d.ligne, "2026-12-23", 1);
                let _ = d.reponse.send(r.map(|v| v.to_string()));
            }
        });
        let v = passer(&chemin, &[BONJOUR, PRET, APPEL]);
        assert_eq!(v.len(), 2);
        assert_eq!(v[1]["result"]["isError"], false, "{v:?}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(&chemin).unwrap().permissions().mode();
            assert_eq!(m & 0o777, 0o600);
        }
        // Un autre programme, sans le jeton : raccroché sans réponse.
        let mut intrus = TcpStream::connect((Ipv4Addr::LOCALHOST, pont.port)).unwrap();
        writeln!(intrus, "GET / HTTP/1.1\n{APPEL}").unwrap();
        let mut recu = String::new();
        let _ = intrus.read_to_string(&mut recu);
        assert_eq!(recu, "");
    }

    /// Les autres réglages de Claude restent ; des réglages illisibles ne sont pas touchés.
    #[test]
    fn claude_garde_ses_reglages() {
        let f = dossier("claude").join("claude_desktop_config.json");
        std::fs::write(
            &f,
            r#"{"theme":"dark","mcpServers":{"autre":{"command":"x"}}}"#,
        )
        .unwrap();
        inscrire(&Some(f.clone())).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["mcpServers"]["autre"]["command"], "x");
        assert_eq!(v["mcpServers"]["reelin"]["args"][0], "--mcp");
        std::fs::write(&f, "{ cassé").unwrap();
        assert!(inscrire(&Some(f.clone())).is_err());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{ cassé");
    }
}
