//! Cleis' folders on this computer (D-209). Windows: `%APPDATA%\Cleis` (and `%LOCALAPPDATA%\Cleis`
//! for the running copy's lock); macOS: `~/Library/Application Support/Cleis`. Up to 0.3.8 they
//! carried the publisher's name (`%APPDATA%\matv-studio\Cleis\data`,
//! `~/Library/Application Support/com.matv-studio.Cleis`): the first start of 0.3.9 moves
//! everything there to the new folder, checks it, and goes back if anything does not match.
//! Linux keeps its folders (`~/.local/share/cleis`).
//!
//! What moves: the vault and every file beside it (`vault.cleis.*`, backups, `appearance.json`).
//! What stays: a server hosted on this computer (`server`, `server-2`…), which a system service
//! may run from where it is; its folder is remembered by its full path. The lock of the running
//! copy is not moved (each version keeps its own).
//!
//! The check: before anything moves, the vault answers SQLite's `quick_check` and every file is
//! listed with its size; after, every file is there with the same size (and, when the folder had
//! to be copied rather than renamed, the same SHA-256), and the vault answers `quick_check` again.
//! Any difference: what was moved goes back, Cleis opens the vault where it was and says so.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

const APP: &str = "Cleis";

fn project() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("com", "matv-studio", "Cleis")
}

/// The publisher's name left out of the folders (Windows and macOS).
const RENAMED: bool = cfg!(any(windows, target_os = "macos"));

/// Where the vault and its files live.
pub fn data_dir() -> Option<PathBuf> {
    if RENAMED {
        directories::BaseDirs::new().map(|b| b.data_dir().join(APP))
    } else {
        project().map(|d| d.data_dir().to_path_buf())
    }
}

/// Where the running copy's lock lives (D-75).
pub fn local_dir() -> Option<PathBuf> {
    if RENAMED {
        directories::BaseDirs::new().map(|b| b.data_local_dir().join(APP))
    } else {
        project().map(|d| d.data_local_dir().to_path_buf())
    }
}

/// Theme and accent, read before the vault opens.
pub fn appearance_file() -> Option<PathBuf> {
    if RENAMED {
        data_dir().map(|d| d.join("appearance.json"))
    } else {
        project().map(|d| d.config_dir().join("appearance.json"))
    }
}

/// The folders of 0.3.8 and before (Windows and macOS only).
#[derive(Clone, Debug)]
pub struct Old {
    pub data: PathBuf,
    /// `appearance.json` (the data folder itself on macOS).
    pub config: PathBuf,
    /// The lock of a running 0.3.8 or earlier.
    pub local: PathBuf,
}

pub fn old() -> Option<Old> {
    if !RENAMED {
        return None;
    }
    let p = project()?;
    Some(Old {
        data: p.data_dir().to_path_buf(),
        config: p.config_dir().to_path_buf(),
        local: p.data_local_dir().to_path_buf(),
    })
}

/// What the start found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to move (a new install, or already moved).
    Nothing,
    /// Moved and checked: so many files.
    Moved(usize),
    /// Not moved (the reason, in English): the vault stays where it was.
    Kept(String),
}

/// Why the move did not happen, shown once the main window is open.
static NOTICE: Mutex<Option<String>> = Mutex::new(None);

pub fn take_notice() -> Option<String> {
    NOTICE.lock().ok().and_then(|mut n| n.take())
}

/// D-211: a vault kept elsewhere than the data folder (chosen at creation or moved later), and
/// a move asked for the next start. Written in the data folder (`location.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Location {
    pub vault: Option<PathBuf>,
    pub move_to: Option<PathBuf>,
}

fn location_file() -> Option<PathBuf> {
    data_dir().map(|d| d.join("location.json"))
}

pub fn location() -> Location {
    location_file()
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save_location(l: &Location) -> Result<(), String> {
    let f = location_file().ok_or("no data folder")?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    if l == &Location::default() {
        let _ = std::fs::remove_file(&f);
        return Ok(());
    }
    let b = serde_json::to_vec_pretty(l).map_err(|e| e.to_string())?;
    crate::remote::write_atomic(&f, &b)
}

/// The vault in the data folder.
pub fn default_vault() -> PathBuf {
    data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("vault.cleis")
}

/// At start, before the vault is chosen: the old folder moved into the new one when the new one
/// holds no vault yet (D-209), then a move asked from Settings (D-211). Gives the vault to open.
pub fn start() -> PathBuf {
    let mut loc = location();
    let mut vault = match &loc.vault {
        Some(v) => v.clone(),
        None => moved_from_old(),
    };
    if let Some(to) = loc.move_to.take() {
        match move_vault(&vault, &to) {
            Outcome::Moved(n) => {
                vault = to.join(vault.file_name().unwrap_or("vault.cleis".as_ref()));
                log(&to, &format!("vault moved here: {n} files"));
                if let Some(d) = data_dir() {
                    log(&d, &format!("vault moved to {}: {n} files", to.display()));
                }
            }
            Outcome::Kept(why) => {
                if let Some(d) = data_dir() {
                    log(&d, &format!("vault not moved to {}: {why}", to.display()));
                }
                if let Ok(mut n) = NOTICE.lock() {
                    *n = Some(why);
                }
            }
            Outcome::Nothing => {}
        }
        loc.vault = (vault != default_vault()).then(|| vault.clone());
        let _ = save_location(&loc);
    }
    vault
}

/// D-209 at start: the vault to open once the old folder is dealt with.
fn moved_from_old() -> PathBuf {
    let new = data_dir().unwrap_or_else(|| PathBuf::from("."));
    let vault = new.join("vault.cleis");
    let Some(old) = old() else {
        return vault;
    };
    match migrate(&old, &new) {
        Outcome::Kept(why) => {
            log(&new, &format!("not moved: {why}"));
            if let Ok(mut n) = NOTICE.lock() {
                *n = Some(why);
            }
            old.data.join("vault.cleis")
        }
        Outcome::Moved(n) => {
            log(
                &new,
                &format!("moved {n} files from {}", old.data.display()),
            );
            vault
        }
        Outcome::Nothing => vault,
    }
}

/// A line in `migration.log` of the new folder (no secrets: names and sizes only).
fn log(dir: &Path, line: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("migration.log"))
    {
        let _ = writeln!(f, "{} {line}", cleis_core::now());
    }
}

/// Entries of the old data folder that stay there.
fn stays(name: &str, path: &Path) -> bool {
    name == "instance.lock"
        || name == "instance.port"
        || name == "migration.log"
        // A server hosted here: a service may run it from this folder.
        || (path.is_dir() && path.join("server.db").exists())
}

/// Every file under `p` (or `p` itself), with its size, relative to `base`.
fn files(base: &Path, p: &Path, out: &mut Vec<(PathBuf, u64)>) -> std::io::Result<()> {
    let m = std::fs::symlink_metadata(p)?;
    if m.is_dir() {
        for e in std::fs::read_dir(p)? {
            files(base, &e?.path(), out)?;
        }
    } else {
        out.push((p.strip_prefix(base).unwrap_or(p).to_path_buf(), m.len()));
    }
    Ok(())
}

fn sha_file(p: &Path) -> std::io::Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().into())
}

fn quick_check(vault: &Path) -> Result<(), String> {
    cleis_store::quick_check(vault)
}

/// Moves `from` to `to`: renamed (same disk), else copied, every file's SHA-256 compared, then
/// the original removed. `true`: renamed.
fn move_entry(from: &Path, to: &Path) -> Result<bool, String> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(true);
    }
    copy_tree(from, to).map_err(|e| e.to_string())?;
    let mut list = vec![];
    files(from, from, &mut list).map_err(|e| e.to_string())?;
    for (rel, _) in &list {
        let (a, b) = if rel.as_os_str().is_empty() {
            (from.to_path_buf(), to.to_path_buf())
        } else {
            (from.join(rel), to.join(rel))
        };
        if sha_file(&a).map_err(|e| e.to_string())? != sha_file(&b).map_err(|e| e.to_string())? {
            let _ = remove(to);
            return Err(format!("{} differs once copied", rel.display()));
        }
    }
    remove(from).map_err(|e| e.to_string())?;
    Ok(false)
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

fn remove(p: &Path) -> std::io::Result<()> {
    if p.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}

/// The move itself (folders given: tests).
pub fn migrate(old: &Old, new: &Path) -> Outcome {
    let old_vault = old.data.join("vault.cleis");
    if new.join("vault.cleis").exists() || !old_vault.exists() {
        return Outcome::Nothing;
    }
    // 1. What moves, and the check before.
    let mut moving: Vec<(PathBuf, PathBuf)> = vec![];
    let Ok(rd) = std::fs::read_dir(&old.data) else {
        return Outcome::Kept("its folder cannot be read".into());
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let p = e.path();
        if !stays(&name, &p) {
            moving.push((p, new.join(&name)));
        }
    }
    // Windows: the appearance was in its own folder.
    let look = old.config.join("appearance.json");
    if old.config != old.data && look.exists() {
        moving.push((look, new.join("appearance.json")));
    }
    if let Some((_, to)) = moving.iter().find(|(_, to)| to.exists()) {
        return Outcome::Kept(format!("{} is already there", to.display()));
    }
    let count = match move_checked(
        &moving,
        &old_vault,
        &new.join("vault.cleis"),
        &old.data,
        new,
    ) {
        Outcome::Moved(n) => n,
        other => return other,
    };
    // 5. What is left of the old folders: nothing but a hosted server, or nothing at all.
    let _ = std::fs::remove_file(old.data.join("instance.lock"));
    let _ = std::fs::remove_file(old.data.join("instance.port"));
    for d in [&old.config, &old.data] {
        let _ = std::fs::remove_dir(d);
    }
    if let Some(parent) = old.data.parent() {
        // Windows: `matv-studio\Cleis\data` → `matv-studio\Cleis`, then `matv-studio`.
        let _ = std::fs::remove_dir(parent);
        if let Some(pp) = parent.parent() {
            let _ = std::fs::remove_dir(pp);
        }
    }
    Outcome::Moved(count)
}

/// D-211: the vault and what lives beside it (its `vault.cleis.*` files, the backups) moved into
/// `to`, with the same check as D-209.
pub fn move_vault(vault: &Path, to: &Path) -> Outcome {
    let Some(from) = vault.parent() else {
        return Outcome::Kept("the vault has no folder".into());
    };
    let name = vault
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if !vault.exists() {
        return Outcome::Kept("the vault is not where it was".into());
    }
    if same_dir(from, to) {
        return Outcome::Nothing;
    }
    let mut moving: Vec<(PathBuf, PathBuf)> = vec![];
    let Ok(rd) = std::fs::read_dir(from) else {
        return Outcome::Kept("its folder cannot be read".into());
    };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n == name || n.starts_with(&format!("{name}.")) || n.starts_with(&format!("{name}-")) {
            moving.push((e.path(), to.join(&n)));
        }
    }
    let backups = crate::sync::backups_dir(vault);
    if backups.is_dir() {
        moving.push((backups, to.join("backups")));
    }
    if let Some((_, t)) = moving.iter().find(|(_, t)| t.exists()) {
        return Outcome::Kept(format!("{} is already there", t.display()));
    }
    if let Err(e) = std::fs::create_dir_all(to) {
        return Outcome::Kept(e.to_string());
    }
    move_checked(&moving, vault, &to.join(&name), from, to)
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Moves each `(from, to)`, checked before and after (the vault answers `quick_check`, every
/// file arrives at its size); any difference puts everything back. The sync places' local
/// copies under `old_dir` follow to `new_dir`.
fn move_checked(
    moving: &[(PathBuf, PathBuf)],
    old_vault: &Path,
    new_vault: &Path,
    old_dir: &Path,
    new: &Path,
) -> Outcome {
    if let Err(e) = quick_check(old_vault) {
        return Outcome::Kept(e);
    }
    let mut before: Vec<(PathBuf, u64)> = vec![];
    for (from, _) in moving {
        let mut l = vec![];
        if let Err(e) = files(from, from, &mut l) {
            return Outcome::Kept(e.to_string());
        }
        before.extend(l.into_iter().map(|(r, n)| (from.join(r), n)));
    }
    if let Err(e) = std::fs::create_dir_all(new) {
        return Outcome::Kept(e.to_string());
    }
    // 2. The move; anything wrong puts back what was moved.
    let mut done: Vec<(PathBuf, PathBuf)> = vec![];
    let undo = |done: &[(PathBuf, PathBuf)]| {
        for (from, to) in done.iter().rev() {
            let _ = move_entry(to, from);
        }
    };
    for (from, to) in moving {
        match move_entry(from, to) {
            Ok(_) => done.push((from.clone(), to.clone())),
            Err(e) => {
                undo(&done);
                return Outcome::Kept(e);
            }
        }
    }
    // 3. The check after: every file there with its size, the vault sound.
    for (path, size) in &before {
        let Some((from, to)) = moving.iter().find(|(f, _)| path.starts_with(f)) else {
            continue;
        };
        let rel = path.strip_prefix(from).unwrap_or(Path::new(""));
        let now = if rel.as_os_str().is_empty() {
            to.clone()
        } else {
            to.join(rel)
        };
        let same = std::fs::metadata(&now).is_ok_and(|m| m.len() == *size);
        if !same {
            undo(&done);
            return Outcome::Kept(format!("{} did not arrive whole", now.display()));
        }
    }
    if let Err(e) = quick_check(new_vault) {
        undo(&done);
        return Outcome::Kept(e);
    }
    // 4. Paths written beside the vault: the local copies of the sync places.
    let mut c = crate::sync::load_config(new_vault);
    let mut changed = false;
    let mut follow = |p: &mut PathBuf| {
        if let Ok(rel) = p.strip_prefix(old_dir) {
            *p = new.join(rel);
            changed = true;
        }
    };
    if let Some(p) = c.place.as_mut() {
        follow(p);
    }
    for copy in &mut c.copies {
        follow(&mut copy.place);
    }
    if changed {
        crate::sync::save_config(new_vault, &c);
    }
    Outcome::Moved(before.len())
}

/// The old running copy's lock folder, once it has gone (Windows; on macOS it is the old data
/// folder, emptied by the move).
pub fn tidy_old_local(old: &Old) {
    if old.local == old.data {
        return;
    }
    let _ = std::fs::remove_file(old.local.join("instance.lock"));
    let _ = std::fs::remove_file(old.local.join("instance.port"));
    let _ = std::fs::remove_dir(&old.local);
    if let Some(parent) = old.local.parent() {
        let _ = std::fs::remove_dir(parent);
        if let Some(pp) = parent.parent() {
            let _ = std::fs::remove_dir(pp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault_at(p: &Path) {
        let c = rusqlite::Connection::open(p).unwrap();
        c.execute_batch("CREATE TABLE t(x); INSERT INTO t VALUES (1);")
            .unwrap();
    }

    fn layout(root: &Path) -> (Old, PathBuf) {
        let old = Old {
            data: root.join("Roaming/matv-studio/Cleis/data"),
            config: root.join("Roaming/matv-studio/Cleis/config"),
            local: root.join("Local/matv-studio/Cleis/data"),
        };
        std::fs::create_dir_all(&old.data).unwrap();
        std::fs::create_dir_all(&old.config).unwrap();
        (old, root.join("Roaming/Cleis"))
    }

    #[test]
    fn moved_checked_and_paths_followed() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = layout(dir.path());
        vault_at(&old.data.join("vault.cleis"));
        std::fs::write(old.data.join("vault.cleis.unlock"), b"u").unwrap();
        std::fs::write(old.data.join("vault.cleis.remote"), b"copy").unwrap();
        std::fs::create_dir_all(old.data.join("backups")).unwrap();
        std::fs::write(old.data.join("backups/vault-1.cleis"), b"b").unwrap();
        std::fs::create_dir_all(old.data.join("server")).unwrap();
        std::fs::write(old.data.join("server/server.db"), b"s").unwrap();
        std::fs::write(old.data.join("instance.lock"), b"").unwrap();
        std::fs::write(old.config.join("appearance.json"), b"{}").unwrap();
        let c = crate::sync::SyncConfig {
            place: Some(old.data.join("vault.cleis.remote")),
            device: "d".into(),
            ..Default::default()
        };
        crate::sync::save_config(&old.data.join("vault.cleis"), &c);

        assert_eq!(migrate(&old, &new), Outcome::Moved(6));
        for f in [
            "vault.cleis",
            "vault.cleis.unlock",
            "vault.cleis.remote",
            "backups/vault-1.cleis",
            "appearance.json",
        ] {
            assert!(new.join(f).exists(), "{f}");
        }
        // The hosted server stays where its service may run it; nothing else is left.
        assert!(old.data.join("server/server.db").exists());
        assert!(!old.data.join("vault.cleis").exists());
        assert!(!old.config.exists());
        let c = crate::sync::load_config(&new.join("vault.cleis"));
        assert_eq!(c.place, Some(new.join("vault.cleis.remote")));
        // Once moved, nothing more to do.
        assert_eq!(migrate(&old, &new), Outcome::Nothing);
    }

    #[test]
    fn everything_moved_leaves_no_old_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = layout(dir.path());
        vault_at(&old.data.join("vault.cleis"));
        assert_eq!(migrate(&old, &new), Outcome::Moved(1));
        assert!(!dir.path().join("Roaming/matv-studio").exists());
    }

    #[test]
    fn a_damaged_vault_or_a_clash_moves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = layout(dir.path());
        std::fs::write(old.data.join("vault.cleis"), b"not a database").unwrap();
        assert!(matches!(migrate(&old, &new), Outcome::Kept(_)));
        assert!(old.data.join("vault.cleis").exists());
        assert!(!new.join("vault.cleis").exists());

        let dir = tempfile::tempdir().unwrap();
        let (old, new) = layout(dir.path());
        vault_at(&old.data.join("vault.cleis"));
        std::fs::write(old.data.join("vault.cleis.device"), b"a").unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("vault.cleis.device"), b"b").unwrap();
        assert!(matches!(migrate(&old, &new), Outcome::Kept(_)));
        assert!(old.data.join("vault.cleis").exists());
        assert!(!new.join("vault.cleis").exists());
    }

    #[test]
    fn a_vault_already_in_the_new_folder_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = layout(dir.path());
        vault_at(&old.data.join("vault.cleis"));
        std::fs::create_dir_all(&new).unwrap();
        vault_at(&new.join("vault.cleis"));
        assert_eq!(migrate(&old, &new), Outcome::Nothing);
        assert!(old.data.join("vault.cleis").exists());
    }

    #[test]
    fn a_vault_moved_with_its_files_and_backups() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("data");
        std::fs::create_dir_all(from.join("backups")).unwrap();
        vault_at(&from.join("vault.cleis"));
        std::fs::write(from.join("vault.cleis.device"), b"d").unwrap();
        std::fs::write(from.join("vault.cleis.remote"), b"r").unwrap();
        std::fs::write(from.join("backups/vault-1.cleis"), b"b").unwrap();
        std::fs::write(from.join("appearance.json"), b"{}").unwrap();
        let c = crate::sync::SyncConfig {
            place: Some(from.join("vault.cleis.remote")),
            device: "d".into(),
            ..Default::default()
        };
        crate::sync::save_config(&from.join("vault.cleis"), &c);
        let to = dir.path().join("Documents/Coffre");
        assert_eq!(
            move_vault(&from.join("vault.cleis"), &to),
            Outcome::Moved(5)
        );
        for f in [
            "vault.cleis",
            "vault.cleis.device",
            "vault.cleis.remote",
            "backups/vault-1.cleis",
        ] {
            assert!(to.join(f).exists(), "{f}");
            assert!(!from.join(f).exists(), "{f}");
        }
        assert!(
            from.join("appearance.json").exists(),
            "Cleis' own files stay"
        );
        let c = crate::sync::load_config(&to.join("vault.cleis"));
        assert_eq!(c.place, Some(to.join("vault.cleis.remote")));
        // A clash moves nothing.
        std::fs::create_dir_all(dir.path().join("other")).unwrap();
        std::fs::write(dir.path().join("other/vault.cleis.device"), b"x").unwrap();
        assert!(matches!(
            move_vault(&to.join("vault.cleis"), &dir.path().join("other")),
            Outcome::Kept(_)
        ));
        assert!(to.join("vault.cleis").exists());
    }

    #[test]
    fn a_copy_across_disks_is_compared() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        std::fs::create_dir_all(a.join("sub")).unwrap();
        std::fs::write(a.join("sub/x"), b"x").unwrap();
        copy_tree(&a, &dir.path().join("b")).unwrap();
        assert_eq!(
            sha_file(&a.join("sub/x")).unwrap(),
            sha_file(&dir.path().join("b/sub/x")).unwrap()
        );
    }
}
