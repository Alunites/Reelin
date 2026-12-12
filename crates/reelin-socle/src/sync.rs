//! Sync & backups (screens 13, 22, 23; D-50, D-58): the place where a copy of the vault is kept
//! in step, dated backups, export, emergency kit.
//!
//! This device's settings (place, last sync) live beside the vault file in `<vault>.sync.json`:
//! the folder of a sync place differs from one computer to the next.

use crate::app::{CleisApp, Phase, Session};
use crate::i18n::tr;
use gpui_kit::{AppContext, Context, PathPromptOptions};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    /// Any folder (NAS, Dropbox…).
    #[default]
    Folder,
    /// Folder kept by the OneDrive app.
    OneDrive,
    /// Folder kept by Google Drive for desktop.
    GoogleDrive,
    /// File in a GitHub repository (D-65).
    #[serde(rename = "github")]
    GitHub,
    /// File on an SSH server (D-65).
    Sftp,
    /// File on a server of one's own by WebDAV: a NAS, Nextcloud (D-174).
    #[serde(rename = "webdav")]
    WebDav,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Provider::Folder => "Folder",
            Provider::OneDrive => "OneDrive",
            Provider::GoogleDrive => "Google Drive",
            Provider::GitHub => "GitHub",
            Provider::Sftp => "SFTP",
            Provider::WebDav => "NAS",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncConfig {
    /// The copy kept in step: `<folder>/<vault file name>`.
    pub place: Option<PathBuf>,
    pub provider: Provider,
    pub auto: bool,
    /// Dated backups kept on this computer.
    pub keep: u32,
    pub last_sync: Option<i64>,
    pub last_error: Option<String>,
    pub last_backup: Option<i64>,
    /// GitHub or SFTP: where the file is; `place` is then its local copy (D-65).
    pub remote: Option<crate::remote::RemotePlace>,
    /// This device: its place secret is its own (audit L-8).
    pub device: String,
    /// GitHub: when this device last pruned the branch's history (audit L-9).
    pub last_prune: Option<i64>,
    /// The account key is beside the vault at the place (D-96): kept there while the vault has
    /// no password, taken away once it has one.
    #[serde(default)]
    pub key_sent: bool,
    /// Mockup 49f: the other places, kept in step after this one (the main place).
    pub copies: Vec<CopyPlace>,
    /// What the main place keeps (01/12/2026).
    pub kept: Kept,
    /// D-173: the place's file version as last read or written (not read again unchanged).
    pub version: Option<String>,
    /// Last try, successful or not: paces automatic syncs (not saved).
    #[serde(skip)]
    pub last_attempt: Option<i64>,
    /// A network sync is under way (not saved).
    #[serde(skip)]
    pub busy: bool,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            place: None,
            provider: Provider::Folder,
            auto: true,
            last_prune: None,
            key_sent: false,
            keep: 30,
            last_sync: None,
            last_error: None,
            last_backup: None,
            remote: None,
            device: uuid::Uuid::new_v4().to_string(),
            copies: vec![],
            kept: Kept::default(),
            version: None,
            last_attempt: None,
            busy: false,
        }
    }
}

/// What a place keeps (01/12/2026): the kinds of records it leaves out, and when that was
/// chosen. The choice is written in the place's file too: every computer syncing with it keeps
/// the same, the newer choice winning.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub left_out: Vec<String>,
    /// Milliseconds.
    pub at: i64,
}

/// What can be left out of a place, by what the person sees: (key, label, kinds). The vault's
/// items, its folders and settings always go.
pub const KEPT_GROUPS: &[(&str, &str, &[&str])] = &[
    ("contacts", "Contacts", &["contact", "ctype"]),
    (
        "calendar",
        "Calendar",
        &["event", "task", "reply", "group", "mirror"],
    ),
    ("pages", "Library pages", &["page"]),
    ("files", "Library files", &["blob"]),
];

impl Kept {
    pub fn left(&self) -> cleis_store::LeftOut {
        cleis_store::LeftOut {
            kinds: self.left_out.clone(),
            at: self.at,
        }
    }

    pub fn from_left(l: cleis_store::LeftOut) -> Self {
        Kept {
            left_out: l.kinds,
            at: l.at,
        }
    }

    /// A group kept (all its kinds).
    pub fn keeps(&self, group: &str) -> bool {
        KEPT_GROUPS
            .iter()
            .find(|g| g.0 == group)
            .is_none_or(|g| g.2.iter().all(|k| !self.left_out.iter().any(|l| l == k)))
    }

    /// A group kept or left out; pages left out take their files with them (a file without its
    /// page cannot be reached), files kept bring their pages back.
    pub fn set(&mut self, group: &str, keep: bool) {
        let mut groups = vec![group];
        match (group, keep) {
            ("pages", false) => groups.push("files"),
            ("files", true) => groups.push("pages"),
            _ => {}
        }
        for g in groups {
            let Some((_, _, kinds)) = KEPT_GROUPS.iter().find(|x| x.0 == g) else {
                continue;
            };
            self.left_out.retain(|l| !kinds.contains(&l.as_str()));
            if !keep {
                self.left_out.extend(kinds.iter().map(|k| (*k).to_owned()));
            }
        }
        self.at = (cleis_core::now() * 1000).max(self.at + 1);
    }

    /// The groups left out, by name (for the place's tooltip).
    pub fn left_names(&self) -> Vec<&'static str> {
        KEPT_GROUPS
            .iter()
            .filter(|g| !self.keeps(g.0))
            .map(|g| g.1)
            .collect()
    }
}

/// A place besides the main one (mockup 49f): it gets what the main place holds, merged at
/// each sync right after it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyPlace {
    /// Names its secret and its local copy.
    pub id: String,
    pub provider: Provider,
    /// The copy itself (a folder), or the local copy of a remote file.
    pub place: PathBuf,
    #[serde(default)]
    pub remote: Option<crate::remote::RemotePlace>,
    #[serde(default)]
    pub last_sync: Option<i64>,
    #[serde(default)]
    pub last_error: Option<String>,
    /// What it keeps (01/12/2026).
    #[serde(default)]
    pub kept: Kept,
    /// D-173: its file's version as last read or written.
    #[serde(default)]
    pub version: Option<String>,
    /// A network sync is under way (not saved).
    #[serde(skip)]
    pub busy: bool,
}

impl CopyPlace {
    /// Where it is, as shown.
    pub fn label(&self) -> String {
        self.remote
            .as_ref()
            .map_or_else(|| self.place.display().to_string(), |r| r.label())
    }
}

/// A folder place (D-173): merged, then the Library's pieces moved beside its vault file.
pub fn folder_round(
    vault: &mut cleis_store::Vault,
    place: &Path,
    left: &cleis_store::LeftOut,
) -> Result<(cleis_store::SyncReport, cleis_store::LeftOut), String> {
    let (r, kept, plan) = vault
        .sync_with_place(place, left, true)
        .map_err(|e| e.to_string())?;
    if !plan.is_empty() {
        for (id, space, sealed) in crate::remote::carry_out_folder(place, &plan)? {
            vault
                .put_piece(&id, &space, &sealed)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok((r, kept))
}

/// Local copy of a copy place's remote file.
pub fn copy_cache(vault: &Path, id: &str) -> PathBuf {
    let mut p = vault.as_os_str().to_owned();
    p.push(format!(".remote-{id}"));
    PathBuf::from(p)
}

/// Minutes between automatic syncs while Cleis is open.
pub const AUTO_EVERY_SECS: i64 = 5 * 60;

pub fn config_path(vault: &Path) -> PathBuf {
    let mut p = vault.as_os_str().to_owned();
    p.push(".sync.json");
    PathBuf::from(p)
}

pub fn load_config(vault: &Path) -> SyncConfig {
    let mut c: SyncConfig = std::fs::read(config_path(vault))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if c.device.is_empty() {
        c.device = uuid::Uuid::new_v4().to_string();
        save_config(vault, &c);
    }
    c
}

impl SyncConfig {
    /// Name of this device's place secret in the vault (audit L-8).
    pub fn secret_key(&self) -> String {
        format!("{}:{}", crate::remote::SECRET_SETTING, self.device)
    }

    /// The same for a copy place (mockup 49f).
    pub fn copy_secret_key(&self, id: &str) -> String {
        format!("{}:{}:{id}", crate::remote::SECRET_SETTING, self.device)
    }

    pub fn copy_secret(&self, vault: &cleis_store::Vault, id: &str) -> crate::remote::Secret {
        vault
            .org_setting::<Option<crate::remote::Secret>>(&self.copy_secret_key(id))
            .ok()
            .flatten()
            .flatten()
            .unwrap_or_default()
    }

    /// This device's place secret (or the one shared by an earlier version).
    pub fn secret(&self, vault: &cleis_store::Vault) -> crate::remote::Secret {
        vault
            .org_setting::<Option<crate::remote::Secret>>(&self.secret_key())
            .ok()
            .flatten()
            .flatten()
            .or_else(|| {
                vault
                    .org_setting::<crate::remote::Secret>(crate::remote::SECRET_SETTING)
                    .ok()
                    .flatten()
            })
            .unwrap_or_default()
    }
}

pub fn save_config(vault: &Path, c: &SyncConfig) {
    if let Ok(b) = serde_json::to_vec_pretty(c) {
        let _ = std::fs::write(config_path(vault), b);
    }
}

/// Local copy of a GitHub / SFTP place's file.
pub fn remote_cache(vault: &Path) -> PathBuf {
    let mut p = vault.as_os_str().to_owned();
    p.push(".remote");
    PathBuf::from(p)
}

pub fn backups_dir(vault: &Path) -> PathBuf {
    vault
        .parent()
        .map(|d| d.join("backups"))
        .unwrap_or_else(|| PathBuf::from("backups"))
}

/// Dated backups, newest first.
pub fn backups(vault: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let mut v: Vec<_> = std::fs::read_dir(backups_dir(vault))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "cleis"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((e.path(), m.len(), m.modified().ok()?))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}

pub(crate) fn stamp(ts: i64) -> String {
    let (y, m, d) = crate::format::civil(ts.div_euclid(86_400));
    let s = ts.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}-{:02}{:02}{:02}",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

/// Vault files in a folder chosen on a new device (screen 22), most recent first.
pub fn find_vaults(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<(PathBuf, std::time::SystemTime)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "cleis"))
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.modified().ok()?)))
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    v.into_iter().map(|(p, _)| p).collect()
}

/// Reads everything again from the vault (after a sync brought changes).
pub fn reload(s: &mut Session) -> cleis_store::Result<()> {
    // The boxes being typed in stay (and keep the keyboard) unless the item itself changed
    // elsewhere (27/11/2026: a sync no longer takes the focus away).
    let entry_at = s
        .editor
        .as_ref()
        .and_then(|ed| s.entries.iter().find(|e| e.id == ed.entry))
        .map(|e| (e.id, e.updated));
    let contact_at = s
        .contacts_ui
        .editor
        .as_ref()
        .and_then(|ed| s.contacts.iter().find(|c| c.id == ed.contact))
        .map(|c| (c.id, c.updated));
    s.entries = s.vault.entries()?;
    s.trash = s.vault.trashed_entries()?;
    s.contacts = s.vault.contacts()?;
    s.spaces = s.vault.spaces()?;
    s.columns = s.vault.vault_columns()?;
    s.columns.extend(s.vault.contact_columns()?);
    s.contact_types = s.vault.contact_types()?;
    crate::screens::contact_types::load_shared(s);
    s.contact_trash = s.vault.trashed_contacts()?;
    // D-225: the settings changed here and those changed on another computer, both kept.
    let theirs = s.vault.preferences()?;
    let merged = cleis_core::settings::Preferences::merged(&s.prefs, &theirs);
    if merged != theirs {
        s.vault.put_preferences(&merged)?;
    }
    // A profile changed on another computer is sent to the organization again.
    if merged.profile != s.prefs.profile
        && let Some(o) = s.org.as_mut()
    {
        o.profile_sent = false;
    }
    s.prefs = merged;
    crate::screens::agenda_org::take_calendars(s);
    crate::screens::agenda_org::reload(s);
    crate::screens::library::reload(s);
    crate::billing::reload(s);
    if entry_at.is_none_or(|(id, at)| !s.entries.iter().any(|e| e.id == id && e.updated == at)) {
        s.editor = None;
    }
    if contact_at.is_none_or(|(id, at)| !s.contacts.iter().any(|c| c.id == id && c.updated == at)) {
        s.contacts_ui.editor = None;
    }
    s.refilter();
    crate::org::hide_org_entries(s);
    if s.editor
        .as_ref()
        .is_some_and(|ed| s.selected != Some(ed.entry))
    {
        s.editor = None;
    }
    Ok(())
}

impl CleisApp {
    fn save_sync(&mut self) {
        let path = self.path.clone();
        if let Some(s) = self.session() {
            save_config(&path, &s.sync);
        }
    }

    /// Picks the folder of a sync place; the copy is `<folder>/<vault file name>`.
    pub fn choose_sync_folder(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(crate::trf!("Sync with {}", provider.name()).into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.set_sync_folder(&dir, provider, cx))
                    .ok();
            }
        })
        .detach();
    }

    pub fn set_sync_folder(&mut self, dir: &Path, provider: Provider, cx: &mut Context<Self>) {
        let name = self
            .path
            .file_name()
            .map(|n| n.to_owned())
            .unwrap_or_else(|| "vault.cleis".into());
        if let Some(s) = self.session() {
            if s.sync.place.is_some() {
                // Mockup 49f: a main place already: this one keeps a copy of it.
                s.sync.copies.push(CopyPlace {
                    id: uuid::Uuid::new_v4().to_string(),
                    provider,
                    place: dir.join(name),
                    remote: None,
                    last_sync: None,
                    last_error: None,
                    kept: Kept::default(),
                    version: None,
                    busy: false,
                });
            } else {
                s.sync.place = Some(dir.join(name));
                s.sync.provider = provider;
                s.sync.last_error = None;
            }
        }
        self.save_sync();
        self.sync_now(cx);
    }

    /// 01/12/2026: a group kept or left out of a place (`main` or a copy's id); the place is
    /// written again at once (the rows left out taken out of it).
    pub fn set_kept(&mut self, place: &str, group: &str, keep: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let kept = if place == "main" {
            Some(&mut s.sync.kept)
        } else {
            s.sync
                .copies
                .iter_mut()
                .find(|c| c.id == place)
                .map(|c| &mut c.kept)
        };
        let Some(kept) = kept else { return };
        kept.set(group, keep);
        self.save_sync();
        self.sync_now(cx);
        cx.notify();
    }

    /// Mockup 49f: a copy place becomes the main one; the main one becomes a copy.
    pub fn make_main(&mut self, id: &str, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let Some(s) = self.session() else { return };
        let Some(ix) = s.sync.copies.iter().position(|c| c.id == id) else {
            return;
        };
        let c = s.sync.copies.remove(ix);
        let main_secret = s.sync.secret(&s.vault);
        let copy_secret = s.sync.copy_secret(&s.vault, &c.id);
        // The main one, as a copy under the same id (its secret and local copy follow it).
        let old = s.sync.place.take().map(|place| CopyPlace {
            id: c.id.clone(),
            provider: s.sync.provider,
            place: if s.sync.remote.is_some() {
                copy_cache(&path, &c.id)
            } else {
                place
            },
            remote: s.sync.remote.take(),
            last_sync: s.sync.last_sync,
            last_error: s.sync.last_error.take(),
            kept: std::mem::take(&mut s.sync.kept),
            version: s.sync.version.take(),
            busy: false,
        });
        let (main_cache, cache) = (remote_cache(&path), copy_cache(&path, &c.id));
        let swap = main_cache.with_extension("swap");
        let _ = std::fs::rename(&main_cache, &swap);
        let _ = std::fs::rename(&cache, &main_cache);
        let _ = std::fs::rename(&swap, &cache);
        s.sync.provider = c.provider;
        s.sync.kept = c.kept.clone();
        s.sync.version = c.version.clone();
        s.sync.place = Some(if c.remote.is_some() {
            main_cache
        } else {
            c.place
        });
        s.sync.remote = c.remote;
        s.sync.last_sync = c.last_sync;
        s.sync.last_error = c.last_error;
        // D-96: the account key goes to the new main place at the next sync.
        s.sync.key_sent = false;
        let (mk, ck) = (s.sync.secret_key(), s.sync.copy_secret_key(&c.id));
        let has = |x: &crate::remote::Secret| !x.token.is_empty() || !x.key.is_empty();
        let _ = s
            .vault
            .set_org_setting(&mk, &has(&copy_secret).then_some(copy_secret));
        let _ = s
            .vault
            .set_org_setting(&ck, &has(&main_secret).then_some(main_secret));
        if let Some(o) = old {
            s.sync.copies.insert(0, o);
        }
        self.save_sync();
        self.sync_now(cx);
    }

    /// Mockup 49f: a copy place disconnected (its file there stays).
    pub fn disconnect_copy(&mut self, id: &str, cx: &mut Context<Self>) {
        let path = self.path.clone();
        if let Some(s) = self.session()
            && let Some(ix) = s.sync.copies.iter().position(|c| c.id == id)
        {
            let c = s.sync.copies.remove(ix);
            if c.remote.is_some() {
                let _ = std::fs::remove_file(copy_cache(&path, &c.id));
                let key = s.sync.copy_secret_key(&c.id);
                let _ = s
                    .vault
                    .set_org_setting(&key, &None::<crate::remote::Secret>);
            }
        }
        self.save_sync();
        cx.notify();
    }

    /// D-208: what Cleis keeps at a place (the vault's copy, its Library files, the account
    /// key; GitHub: the history) erased, then the place disconnected. `key`: `main` or a copy's
    /// id. The vault on this computer stays.
    pub fn erase_place(&mut self, key: &str, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let Some(s) = self.session() else { return };
        let (name, file, remote, secret) = if key == "main" {
            let Some(file) = s.sync.place.clone() else {
                return;
            };
            (
                s.sync.provider.name(),
                file,
                s.sync.remote.clone(),
                s.sync.secret(&s.vault),
            )
        } else {
            let Some(c) = s.sync.copies.iter().find(|c| c.id == key) else {
                return;
            };
            (
                c.provider.name(),
                c.place.clone(),
                c.remote.clone(),
                s.sync.copy_secret(&s.vault, &c.id),
            )
        };
        let local = if key == "main" {
            remote_cache(&path)
        } else {
            copy_cache(&path, key)
        };
        s.sync.busy = true;
        cx.notify();
        let task = cx.background_spawn(async move {
            match remote {
                Some(r) => {
                    // D-101: an ended GitHub App token renewed for this call.
                    let secret = match crate::remote::renewed(&r, &secret) {
                        Some(next) => next?,
                        None => secret,
                    };
                    crate::remote::erase(&r, &secret, &local).map_err(|e| e.to_string())
                }
                // Never the vault itself.
                None if file != path => crate::remote::erase_folder(&file),
                None => Ok(0),
            }
        });
        let key = key.to_owned();
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| {
                if let Some(s) = app.session() {
                    s.sync.busy = false;
                }
                match r {
                    Ok(n) => {
                        if key == "main" {
                            app.disconnect_sync(cx);
                        } else {
                            app.disconnect_copy(&key, cx);
                        }
                        app.toast(
                            crate::trf!(
                                "{}: data erased ({})",
                                tr(name),
                                crate::i18n::plural(n, "{} file", "{} files")
                            ),
                            cx,
                        );
                    }
                    Err(e) => app.toast(
                        crate::trf!("Not erased: {}", crate::i18n::tr_dynamic(&e)),
                        cx,
                    ),
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn disconnect_sync(&mut self, cx: &mut Context<Self>) {
        let cache = remote_cache(&self.path);
        if let Some(s) = self.session() {
            if s.sync.remote.take().is_some() {
                let _ = std::fs::remove_file(&cache);
                let key = s.sync.secret_key();
                let _ = s
                    .vault
                    .set_org_setting(&key, &None::<crate::remote::Secret>);
            }
            s.sync.place = None;
            s.sync.last_sync = None;
            s.sync.last_error = None;
        }
        // Mockup 49f: the first copy place becomes the main one.
        let next = self
            .session()
            .and_then(|s| s.sync.copies.first().map(|c| c.id.clone()));
        match next {
            Some(id) => self.make_main(&id, cx),
            None => {
                self.save_sync();
                cx.notify();
            }
        }
    }

    /// Merges with the place now. Takes milliseconds: the rows stay sealed.
    pub fn sync_now(&mut self, cx: &mut Context<Self>) {
        self.sync(false, cx);
    }

    /// `quiet`: automatic sync, only errors and received changes are shown.
    pub fn sync(&mut self, quiet: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(place) = s.sync.place.clone() else {
            return;
        };
        if s.sync.remote.is_some() {
            self.sync_remote(quiet, cx);
            return;
        }
        s.sync.last_attempt = Some(cleis_core::now());
        let left = s.sync.kept.left();
        let r = folder_round(&mut s.vault, &place, &left).map(|(r, kept)| {
            s.sync.kept = Kept::from_left(kept);
            r
        });
        self.sync_done(quiet, r, cx);
    }

    /// GitHub / SFTP (D-65): the file is read into a local copy, merged there, and sent back when
    /// this vault had something new. Another device's copy sent meanwhile: read and merge again.
    fn sync_remote(&mut self, quiet: bool, cx: &mut Context<Self>) {
        let cache = remote_cache(&self.path);
        let Some(s) = self.session() else { return };
        if s.sync.busy {
            return;
        }
        let Some(remote) = s.sync.remote.clone() else {
            return;
        };
        let secret = s.sync.secret(&s.vault);
        let key = s.sync.secret_key();
        let left = s.sync.kept.left();
        let known = s.sync.version.clone();
        s.sync.busy = true;
        s.sync.last_attempt = Some(cleis_core::now());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let outcome = remote_round(&this, cx, remote, secret, key, cache, left, known).await;
            let ok = outcome.is_ok();
            this.update(cx, |app, cx| {
                if let Some(s) = app.session() {
                    s.sync.busy = false;
                }
                let outcome = outcome.map(|(r, kept, version)| {
                    if let Some(s) = app.session() {
                        s.sync.kept = Kept::from_left(kept);
                        s.sync.version = version;
                    }
                    r
                });
                app.sync_done(quiet, outcome, cx);
                if ok {
                    app.prune_place(cx);
                    app.account_key_at_place(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Mockup 49f: after the main place, each copy place merged in turn (a folder at once, a
    /// remote file read, merged and sent back off the interface). Only failures are told.
    fn sync_copies(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let Some(s) = self.session() else { return };
        let mut received = 0;
        let mut remotes = vec![];
        for c in s.sync.copies.iter_mut() {
            match &c.remote {
                None => match folder_round(&mut s.vault, &c.place, &c.kept.left()) {
                    Ok((r, kept)) => {
                        c.kept = Kept::from_left(kept);
                        received += r.received;
                        c.last_sync = Some(cleis_core::now());
                        c.last_error = None;
                    }
                    Err(e) => {
                        c.last_error = Some(e.to_string());
                        s.toast = Some(
                            crate::trf!("Not synced with {}: {}", c.provider.name(), e).into(),
                        );
                    }
                },
                Some(r) if !c.busy => {
                    c.busy = true;
                    remotes.push((c.id.clone(), r.clone()));
                }
                Some(_) => {}
            }
        }
        if received > 0 {
            let _ = reload(s);
        }
        let jobs: Vec<_> = remotes
            .into_iter()
            .map(|(id, r)| {
                let secret = s.sync.copy_secret(&s.vault, &id);
                let key = s.sync.copy_secret_key(&id);
                let (left, known) = s
                    .sync
                    .copies
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| (c.kept.left(), c.version.clone()))
                    .unwrap_or_default();
                (
                    id.clone(),
                    r,
                    secret,
                    key,
                    copy_cache(&path, &id),
                    left,
                    known,
                )
            })
            .collect();
        for (id, remote, secret, key, cache, left, known) in jobs {
            cx.spawn(async move |this, cx| {
                let outcome =
                    remote_round(&this, cx, remote, secret, key, cache, left, known).await;
                this.update(cx, |app, cx| {
                    let path = app.path.clone();
                    let Some(s) = app.session() else { return };
                    let mut got = 0;
                    if let Some(c) = s.sync.copies.iter_mut().find(|c| c.id == id) {
                        c.busy = false;
                        match outcome {
                            Ok((r, kept, version)) => {
                                c.kept = Kept::from_left(kept);
                                c.version = version;
                                got = r.received;
                                c.last_sync = Some(cleis_core::now());
                                c.last_error = None;
                            }
                            Err(e) => {
                                s.toast = Some(
                                    crate::trf!("Not synced with {}: {}", c.provider.name(), e)
                                        .into(),
                                );
                                c.last_error = Some(e);
                            }
                        }
                    }
                    if got > 0 {
                        let _ = reload(s);
                    }
                    save_config(&path, &s.sync);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        self.save_sync();
        cx.notify();
    }

    /// D-96: without a password the vault's key is kept beside it in the account (a new computer
    /// signs in and opens it); with a password it is taken away.
    pub fn account_key_at_place(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let Some(s) = self.session() else { return };
        let Some(remote) = s.sync.remote.clone() else {
            return;
        };
        let secret = s.sync.secret(&s.vault);
        let want = !s.vault.has_password().unwrap_or(true);
        if want == s.sync.key_sent {
            return;
        }
        let key = if want {
            match crate::remote::AccountKey::make(&s.vault) {
                Ok(k) => Some(k),
                Err(_) => return,
            }
        } else {
            None
        };
        let task = cx.background_spawn(async move {
            match key {
                Some(k) => crate::remote::write_key(&remote, &secret, &k),
                None => crate::remote::remove_key(&remote, &secret),
            }
        });
        cx.spawn(async move |this, cx| {
            if task.await.is_ok() {
                this.update(cx, |app, _| {
                    if let Some(s) = app.session() {
                        s.sync.key_sent = want;
                        save_config(&path, &s.sync);
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    /// Audit L-9: once a week, the GitHub branch keeps only its last versions.
    fn prune_place(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let Some(s) = self.session() else { return };
        let now = cleis_core::now();
        let due = s
            .sync
            .last_prune
            .is_none_or(|t| now - t >= crate::remote::PRUNE_EVERY_DAYS * 86_400);
        let Some(remote) = s.sync.remote.clone().filter(|_| due) else {
            return;
        };
        if !matches!(remote, crate::remote::RemotePlace::GitHub { .. }) {
            return;
        }
        let secret = s.sync.secret(&s.vault);
        s.sync.last_prune = Some(now);
        save_config(&path, &s.sync);
        cx.background_spawn(async move {
            if let Err(e) = crate::remote::prune(&remote, &secret, crate::remote::KEEP_VERSIONS) {
                eprintln!("GitHub history not pruned: {e}");
            }
        })
        .detach();
    }

    fn sync_done(
        &mut self,
        quiet: bool,
        r: Result<cleis_store::SyncReport, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        match r {
            Ok(r) => {
                s.sync.last_sync = Some(cleis_core::now());
                s.sync.last_error = None;
                if r.received > 0
                    && let Err(e) = reload(s)
                {
                    s.sync.last_error = Some(e.to_string());
                }
                let msg: Option<String> = if r.created {
                    Some(tr("Copy created in the sync place").into())
                } else if r.received > 0 {
                    Some(crate::trf!("Synced · {} received", r.received))
                } else if quiet {
                    None
                } else if r.sent > 0 {
                    Some(crate::trf!("Synced · {} sent", r.sent))
                } else {
                    Some(tr("Up to date").into())
                };
                if let Some(m) = msg {
                    s.toast = Some(m.into());
                }
                let copies = !s.sync.copies.is_empty();
                self.note_device();
                self.save_sync();
                if copies {
                    self.sync_copies(cx);
                }
                cx.notify();
                return;
            }
            // D-172: the place holds another vault (made on another computer before this one
            // was connected): the person says what to do with the two.
            Err(e) if crate::screens::other_vault::is_other_vault(&e) => {
                s.sync.last_error = Some(e.to_string());
                self.other_vault_found(cx);
                return;
            }
            Err(e) => {
                s.sync.last_error = Some(e.to_string());
                s.toast = Some(crate::trf!("Not synced: {}", e).into());
            }
        }
        self.save_sync();
        cx.notify();
    }

    /// Called every second by the window ticker.
    pub fn auto_sync_due(&self) -> bool {
        let Phase::Main(s) = &self.phase else {
            return false;
        };
        s.sync.auto
            && s.sync.place.is_some()
            && s.gate.is_none()
            // A failing place is retried at the same pace, not every second.
            && s
                .sync
                .last_attempt
                .is_none_or(|t| cleis_core::now() - t >= AUTO_EVERY_SECS)
    }

    pub fn backup_now(&mut self, cx: &mut Context<Self>) {
        self.backup(false, cx);
    }

    pub fn backup(&mut self, quiet: bool, cx: &mut Context<Self>) {
        let vault_path = self.path.clone();
        let Some(s) = self.session() else { return };
        let dir = backups_dir(&vault_path);
        let now = cleis_core::now();
        let file = dir.join(format!("vault-{}.cleis", stamp(now)));
        let r = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|()| s.vault.copy_to(&file).map_err(|e| e.to_string()));
        match r {
            Ok(()) => {
                s.sync.last_backup = Some(now);
                let keep = s.sync.keep.max(1) as usize;
                for (old, _, _) in backups(&vault_path).into_iter().skip(keep) {
                    let _ = std::fs::remove_file(old);
                }
                if !quiet {
                    s.toast = Some(tr("Backed up").into());
                }
            }
            Err(e) => s.toast = Some(crate::trf!("Not backed up: {}", e).into()),
        }
        self.save_sync();
        cx.notify();
    }

    /// Daily backup while Cleis is open.
    pub fn auto_backup_due(&self) -> bool {
        let Phase::Main(s) = &self.phase else {
            return false;
        };
        !self.demo
            && !self.no_shortcuts
            && s.gate.is_none()
            && s.sync
                .last_backup
                .is_none_or(|t| cleis_core::now() - t >= 86_400)
    }

    /// Restores a backup: it is merged into the vault (nothing newer is lost).
    pub fn restore_backup(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        // Merge from a copy so the backup itself stays as it was.
        let tmp = std::env::temp_dir().join(format!(
            "cleis-restore-{}-{}.cleis",
            std::process::id(),
            cleis_core::now()
        ));
        let r = std::fs::copy(&file, &tmp)
            .map_err(|e| e.to_string())
            .and_then(|_| s.vault.sync_with(&tmp).map_err(|e| e.to_string()));
        let _ = std::fs::remove_file(&tmp);
        match r {
            Ok(rep) => {
                let _ = reload(s);
                s.toast = Some(crate::trf!("{} restored from the backup", rep.received).into());
            }
            Err(e) => s.toast = Some(crate::trf!("Not restored: {}", e).into()),
        }
        cx.notify();
    }

    /// Saves a copy of the vault (opened with the master password) where the user chooses.
    pub fn export_vault(&mut self, cx: &mut Context<Self>) {
        let dir = directories::UserDirs::new()
            .and_then(|d| d.download_dir().map(|p| p.to_owned()))
            .unwrap_or_else(std::env::temp_dir);
        let name = crate::trf!("Cleis export {}.cleis", stamp(cleis_core::now()));
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                this.update(cx, |this, cx| {
                    let msg = match this.session().map(|s| s.vault.copy_to(&path)) {
                        Some(Ok(())) => tr("Export saved").to_owned(),
                        Some(Err(e)) => crate::trf!("Not exported: {}", e),
                        None => return,
                    };
                    this.toast(msg, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    /// Emergency kit (PDF to print, mockups 56b and 56b2): everything to note and keep. The
    /// recovery key is printed only when it was just made (`recovery`): Cleis does not keep it.
    pub fn save_emergency_kit(
        &mut self,
        recovery: Option<zeroize::Zeroizing<String>>,
        cx: &mut Context<Self>,
    ) {
        let vault = self.path.clone();
        let Some(s) = self.session() else { return };
        let kit = kit_of(s, &vault, recovery.as_ref().map(|k| k.to_string()));
        let pdf = crate::kit::emergency_kit(&kit);
        let dir = directories::UserDirs::new()
            .and_then(|d| d.download_dir().map(|p| p.to_owned()))
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(tr("Cleis emergency kit.pdf")));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let r = std::fs::write(&path, pdf);
                this.update(cx, |this, cx| {
                    let msg = match r {
                        Ok(()) => tr("Emergency kit saved").to_owned(),
                        Err(e) => crate::trf!("Not saved: {}", e),
                    };
                    this.toast(msg, cx);
                })
                .ok();
            }
        })
        .detach();
    }
}

/// What the emergency kit prints, read from the session.
pub fn kit_of(s: &Session, vault: &Path, recovery: Option<String>) -> crate::kit::Kit {
    use crate::kit::{KitOrg, KitPlace};
    use crate::remote::RemotePlace;
    let computer = crate::org::computer_name();
    let has_password = s.vault.has_password().unwrap_or(true);
    let opens_with = match crate::opening::mode(vault) {
        _ if !has_password => tr("Recovery key").to_owned(),
        crate::opening::Mode::Password => tr("Master password").to_owned(),
        crate::opening::Mode::Hello => {
            crate::trf!("Master password, or Windows Hello on {}", computer)
        }
        crate::opening::Mode::Pin => crate::trf!("Master password, or a PIN on {}", computer),
        crate::opening::Mode::Nothing => {
            crate::trf!("Master password; nothing asked on {}", computer)
        }
    };
    let place_of = |role: &str,
                    provider: Provider,
                    place: &Path,
                    remote: Option<&RemotePlace>,
                    secret: crate::remote::Secret| {
        let mut p = KitPlace {
            role: role.to_owned(),
            kind: tr(provider.name()).to_owned(),
            at: remote.map_or_else(|| place.display().to_string(), |r| r.label()),
            ..Default::default()
        };
        match remote {
            Some(RemotePlace::GitHub { branch, .. }) => {
                p.fields.push((tr("Branch").to_owned(), branch.clone()));
                if !secret.token.is_empty() && secret.expires == 0 {
                    p.secret = Some((tr("Token").to_owned(), secret.token));
                } else {
                    p.note = Some(tr("Signs in with your GitHub account: no key to note").into());
                }
            }
            Some(RemotePlace::Sftp { host_key, .. }) => {
                if !host_key.is_empty() {
                    p.fields
                        .push((tr("Server key").to_owned(), host_key.clone()));
                }
                if !secret.key.is_empty() {
                    if !secret.token.is_empty() {
                        p.fields
                            .push((tr("Key passphrase").to_owned(), secret.token));
                    }
                    p.secret = Some((tr("Private key").to_owned(), secret.key));
                } else if !secret.token.is_empty() {
                    p.secret = Some((tr("Password").to_owned(), secret.token));
                }
            }
            Some(RemotePlace::WebDav { user, cert, .. }) => {
                p.fields.push((tr("User").to_owned(), user.clone()));
                if let Ok(h) = data_encoding::HEXLOWER.decode(cert.as_bytes()) {
                    p.fields.push((
                        tr("Server key").to_owned(),
                        cleis_crypto::fingerprint_of_hash(&h),
                    ));
                }
                if !secret.token.is_empty() {
                    p.secret = Some((tr("Password").to_owned(), secret.token));
                }
            }
            Some(RemotePlace::OneDrive { .. } | RemotePlace::GoogleDrive { .. }) => {
                p.note =
                    Some(tr("Signs in with this account in the browser: no key to note").into());
            }
            None => {}
        }
        p
    };
    let mut places = vec![];
    if let Some(place) = &s.sync.place {
        places.push(place_of(
            tr("Main place"),
            s.sync.provider,
            place,
            s.sync.remote.as_ref(),
            s.sync.secret(&s.vault),
        ));
    }
    for c in &s.sync.copies {
        places.push(place_of(
            tr("Copy"),
            c.provider,
            &c.place,
            c.remote.as_ref(),
            s.sync.copy_secret(&s.vault, &c.id),
        ));
    }
    let orgs = s
        .all_orgs()
        .map(|o| {
            let role = o.role();
            KitOrg {
                name: o.m.name.clone(),
                address: crate::org::server_shown(&o.m),
                server_keys: crate::org::server_keys(&o.m),
                role: role.map(|r| tr_role(&r.name)).unwrap_or_default(),
                recovery: role.is_some_and(|r| r.is_super())
                    && o.state
                        .as_ref()
                        .is_some_and(|st| st.org.recovery_public.is_some()),
            }
        })
        .collect();
    let backup_key = s
        .vault
        .org_setting::<Vec<u8>>("org_backup_key")
        .ok()
        .flatten()
        .map(|b| data_encoding::BASE32_NOPAD.encode(&b));
    crate::kit::Kit {
        owner: s.prefs.profile.name.clone(),
        computer,
        made: cleis_core::now(),
        vault: vault.display().to_string(),
        opens_with,
        has_password,
        recovery,
        recovery_made: s.vault.recovery_saved().ok().flatten().map(|ms| ms / 1000),
        open_code: s
            .prefs
            .open_code
            .as_ref()
            .map(|c| (c.secret.clone(), c.recovery.clone())),
        places,
        orgs,
        backup_key,
    }
}

/// A role's name as shown (the built-in ones translated).
fn tr_role(name: &str) -> String {
    crate::i18n::tr_dynamic(name)
}

/// One round with a remote place (D-65, D-104): its token renewed if due (kept under `key`),
/// then up to three times: read into `cache`, merged, sent back when this vault had something
/// new (another device's copy sent meanwhile: read and merge again).
#[allow(clippy::too_many_arguments)]
async fn remote_round(
    this: &gpui_kit::WeakEntity<CleisApp>,
    cx: &mut gpui_kit::AsyncApp,
    remote: crate::remote::RemotePlace,
    secret: crate::remote::Secret,
    key: String,
    cache: PathBuf,
    left: cleis_store::LeftOut,
    known: Option<String>,
) -> Result<
    (
        cleis_store::SyncReport,
        cleis_store::LeftOut,
        Option<String>,
    ),
    String,
> {
    let mut outcome: Result<
        (
            cleis_store::SyncReport,
            cleis_store::LeftOut,
            Option<String>,
        ),
        String,
    > = Err(String::new());
    let mut known = known;
    // D-101: a GitHub App token (8 hours) renewed first, kept for the next times.
    let mut secret = secret;
    let (r, sec) = (remote.clone(), secret.clone());
    if let Some(renewed) = cx
        .background_spawn(async move { crate::remote::renewed(&r, &sec) })
        .await
    {
        let next = renewed?;
        let kept = next.clone();
        this.update(cx, |app, _| {
            if let Some(s) = app.session() {
                let _ = s.vault.set_org_setting(&key, &Some(kept));
            }
        })
        .ok();
        secret = next;
    }
    for _ in 0..3 {
        let (r, c, sec, k) = (remote.clone(), cache.clone(), secret.clone(), known.clone());
        let version = match cx
            .background_spawn(async move { read_place(&r, &sec, &c, k.as_deref()) })
            .await
        {
            Ok(v) => v,
            Err(e) => return Err(e.to_string()),
        };
        let merged = this
            .update(cx, |app, _| {
                app.session().map(|s| {
                    s.vault
                        .sync_with_place(&cache, &left, true)
                        .map_err(|e| e.to_string())
                })
            })
            .ok()
            .flatten()
            .ok_or_else(|| tr("Cleis is locked").to_owned())?;
        let (rep, kept, plan) = merged?;
        // D-173: the Library's pieces moved beside the vault before it is written.
        if !plan.is_empty() {
            let (r, sec) = (remote.clone(), secret.clone());
            let got = cx
                .background_spawn(async move { crate::remote::carry_out(&r, &sec, &plan) })
                .await
                .map_err(|e| e.to_string())?;
            if !got.is_empty() {
                this.update(cx, |app, _| {
                    if let Some(s) = app.session() {
                        for (id, space, sealed) in &got {
                            let _ = s.vault.put_piece(id, space, sealed);
                        }
                    }
                })
                .ok();
            }
        }
        if rep.sent == 0 && !rep.created {
            return Ok((rep, kept, version));
        }
        let (r, c, sec) = (remote.clone(), cache.clone(), secret.clone());
        match cx
            .background_spawn(async move { crate::remote::upload(&r, &sec, &c, version) })
            .await
        {
            Ok(()) => return Ok((rep, kept, None)),
            Err(crate::remote::RemoteError::Conflict) => {
                outcome = Err(tr("the file kept changing; try again").into());
                known = None;
                continue;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    outcome
}

/// GitHub / SFTP sync run off the interface with the vault moved in (on lock, audit L-5): read,
/// merge, send back when this vault had something new; then the copy places (mockup 49f); the
/// vault is dropped at the end.
pub fn remote_sync_detached(
    mut vault: cleis_store::Vault,
    mut cfg: SyncConfig,
    vault_path: &Path,
) -> Result<(), String> {
    match (cfg.remote.clone(), cfg.place.clone()) {
        (Some(remote), _) => {
            let secret = cfg.secret(&vault);
            let left = cfg.kept.left();
            let (kept, version) = blocking_round(
                &mut vault,
                &remote,
                &secret,
                &remote_cache(vault_path),
                &left,
                cfg.version.clone(),
            )?;
            cfg.kept = Kept::from_left(kept);
            cfg.version = version;
        }
        (None, Some(place)) => {
            let left = cfg.kept.left();
            let (_, kept) = folder_round(&mut vault, &place, &left)?;
            cfg.kept = Kept::from_left(kept);
        }
        (None, None) => return Ok(()),
    }
    cfg.last_sync = Some(cleis_core::now());
    cfg.last_error = None;
    for i in 0..cfg.copies.len() {
        let c = cfg.copies[i].clone();
        let r = match &c.remote {
            Some(remote) => {
                let secret = cfg.copy_secret(&vault, &c.id);
                blocking_round(
                    &mut vault,
                    remote,
                    &secret,
                    &copy_cache(vault_path, &c.id),
                    &c.kept.left(),
                    c.version.clone(),
                )
            }
            None => folder_round(&mut vault, &c.place, &c.kept.left()).map(|(_, k)| (k, None)),
        };
        let c = &mut cfg.copies[i];
        match r {
            Ok((kept, version)) => {
                c.kept = Kept::from_left(kept);
                c.version = version;
                c.last_sync = Some(cleis_core::now());
                c.last_error = None;
            }
            Err(e) => c.last_error = Some(e),
        }
    }
    save_config(vault_path, &cfg);
    Ok(())
}

/// The place's file in `cache`: read again only when its version changed since `known`
/// (D-173). Its version given back.
fn read_place(
    remote: &crate::remote::RemotePlace,
    secret: &crate::remote::Secret,
    cache: &Path,
    known: Option<&str>,
) -> Result<crate::remote::Version, crate::remote::RemoteError> {
    if let Some(k) = known
        && cache.exists()
        && crate::remote::current_version(remote, secret)?.as_deref() == Some(k)
    {
        return Ok(Some(k.to_owned()));
    }
    crate::remote::download(remote, secret, cache)
}

/// [`remote_round`] without the interface: read, merge, the pieces moved, send back (three
/// tries); the file's version given back (`None` once written: read again next time).
fn blocking_round(
    vault: &mut cleis_store::Vault,
    remote: &crate::remote::RemotePlace,
    secret: &crate::remote::Secret,
    cache: &Path,
    left: &cleis_store::LeftOut,
    known: Option<String>,
) -> Result<(cleis_store::LeftOut, Option<String>), String> {
    let mut known = known;
    for _ in 0..3 {
        let version =
            read_place(remote, secret, cache, known.as_deref()).map_err(|e| e.to_string())?;
        let (rep, kept, plan) = vault
            .sync_with_place(cache, left, true)
            .map_err(|e| e.to_string())?;
        if !plan.is_empty() {
            let got = crate::remote::carry_out(remote, secret, &plan).map_err(|e| e.to_string())?;
            for (id, space, sealed) in got {
                vault
                    .put_piece(&id, &space, &sealed)
                    .map_err(|e| e.to_string())?;
            }
        }
        if rep.sent == 0 && !rep.created {
            return Ok((kept, version));
        }
        match crate::remote::upload(remote, secret, cache, version) {
            Ok(()) => return Ok((kept, None)),
            Err(crate::remote::RemoteError::Conflict) => {
                known = None;
                continue;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(tr("the file kept changing").to_owned())
}
