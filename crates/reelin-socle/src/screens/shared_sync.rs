//! Shared sync (mockups 69c, 69c2, D-236): a vault's folders shared with others through a place
//! they all reach, without a server. It is an organization kept in a shared folder (D-78) whose
//! spaces mirror the folders ticked: a folder stays in the vault, its copy lives in the shared
//! sync, and what changes on one side is carried to the other.

use crate::app::{CleisApp, Session};
use crate::cloud::Cloud;
use crate::i18n::tr;
use crate::remote::{RemotePlace, Secret};
use crate::sync::Provider;
use crate::theme::*;
use crate::ui::*;
use cleis_core::library::PageDoc;
use cleis_core::{Contact, ContactId, Entry, EntryId, PageId, SpaceId};

type Timestamp = i64;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Window, div, px};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// The folder of the shared syncs at a place reached by an account.
pub const SHARE_DIR: &str = "Cleis-share";

/// What a shared sync shares from this vault (a setting of the vault, `shared_sync:<key>`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shared {
    /// A folder of the vault (Vault or Contacts), and its copy in the shared sync once made.
    pub spaces: Vec<(SpaceId, Option<SpaceId>)>,
    /// The items carried over (their id in the vault), with the date they had then: one
    /// missing on a side since was deleted there.
    pub seen: BTreeMap<uuid::Uuid, Timestamp>,
    /// Pages of the Library (top of their tree) shared with all the pages under them; their
    /// copies live in the shared sync's calendar space, as its Library does.
    pub pages: Vec<PageId>,
    /// Each page and its copy as last brought into line (`PageDoc::stamp`).
    pub page_seen: BTreeMap<uuid::Uuid, (u64, u64)>,
    /// A file page's content as last carried (its SHA-256).
    pub files: BTreeMap<uuid::Uuid, String>,
    /// My calendar shown to the shared sync's members, titles included ("Calendar" ticked).
    pub calendar: bool,
}

/// The share of My calendar with the organization `key` when it is a shared sync: its own
/// "Calendar" box, whatever the share chosen for other organizations.
pub fn calendar_share(s: &Session, key: &str) -> Option<cleis_core::work::Share> {
    let o = s.all_orgs().find(|o| o.m.key() == key)?;
    if !o.m.in_folder() {
        return None;
    }
    let c = shared_of(s, key)?;
    Some(if c.calendar {
        cleis_core::work::Share::Members
    } else {
        cleis_core::work::Share::Nobody
    })
}

/// The pages at the top of the private Library (its "folders"): id and title.
pub fn library_roots(s: &Session) -> Vec<(PageId, String)> {
    let home = s.vault.home_space();
    let mut out: Vec<(PageId, String, f64)> = s
        .vault
        .pages()
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, sp, _)| *sp == home)
        .filter_map(|(id, _, b)| {
            PageDoc::from_bytes(id, &b)
                .ok()
                .map(|d| (id, d.meta_info()))
        })
        .filter(|(_, m)| m.parent.is_none() && m.trashed.is_none() && !m.template)
        .map(|(id, m)| {
            let title = if m.title.trim().is_empty() {
                tr("Untitled").to_owned()
            } else {
                m.title
            };
            (id, title, m.order)
        })
        .collect();
    out.sort_by(|a, b| a.2.total_cmp(&b.2));
    out.into_iter().map(|(id, t, _)| (id, t)).collect()
}

pub fn setting(key: &str) -> String {
    format!("shared_sync:{key}")
}

pub fn shared_of(s: &Session, key: &str) -> Option<Shared> {
    s.vault.org_setting::<Shared>(&setting(key)).ok().flatten()
}

/// An item's id on the other side: the same bits turned by the shared sync's id, so both sides
/// find each other's copy without a table (and turning twice gives the id back).
pub fn pair(id: uuid::Uuid, org: uuid::Uuid) -> uuid::Uuid {
    let mask = seamline_crypto::sha256(org.as_bytes());
    let mut b = *id.as_bytes();
    for (i, x) in b.iter_mut().enumerate() {
        // The version and variant bits stay.
        let keep = match i {
            6 => 0xf0,
            8 => 0xc0,
            _ => 0,
        };
        *x ^= mask[i] & !keep;
    }
    uuid::Uuid::from_bytes(b)
}

/// A name as a folder's name at a place.
pub fn slug(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    if s.is_empty() { "share".into() } else { s }
}

/// The folder of the shared sync `dir` at the account's place.
pub fn share_place(c: Cloud, api: &str, account: &str, dir: &str) -> RemotePlace {
    match c {
        Cloud::Microsoft => RemotePlace::OneDrive {
            path: dir.into(),
            api: api.into(),
            account: account.into(),
            folder: None,
        },
        Cloud::Google => RemotePlace::GoogleDrive {
            name: dir.into(),
            api: api.into(),
            account: account.into(),
            folder: None,
        },
    }
}

pub enum SharePlace {
    Folder(PathBuf),
    Sftp,
    /// A place reached by its API (OneDrive and Google Drive through one account everybody
    /// signs in to, a NAS by WebDAV, GitHub): `base` is the folder of the shared syncs.
    Place {
        base: Box<RemotePlace>,
        secret: Secret,
        label: String,
    },
}

/// "OneDrive · share@example-studio.com", under the dialog's Place.
pub fn place_label(base: &RemotePlace) -> String {
    match base {
        RemotePlace::OneDrive { account, .. } => format!("OneDrive · {account}"),
        RemotePlace::GoogleDrive { account, .. } => format!("Google Drive · {account}"),
        RemotePlace::WebDav { url, .. } => format!("NAS · {url}"),
        RemotePlace::GitHub { repo, .. } => format!("GitHub · {repo}"),
        RemotePlace::Sftp { host, .. } => format!("SFTP · {host}"),
    }
}

/// How `Local::folder` names a shared sync kept at a place (shown in its card).
pub fn url_of(base: &RemotePlace, name: &str) -> PathBuf {
    let dir = match base {
        RemotePlace::GoogleDrive { name: n, .. } => n.clone(),
        RemotePlace::OneDrive { path, .. }
        | RemotePlace::WebDav { path, .. }
        | RemotePlace::GitHub { path, .. }
        | RemotePlace::Sftp { path, .. } => path.clone(),
    };
    let dir = dir.trim_matches('/');
    let at = match base {
        RemotePlace::OneDrive { account, .. } => format!("onedrive://{account}"),
        RemotePlace::GoogleDrive { account, .. } => format!("gdrive://{account}"),
        RemotePlace::WebDav { url, .. } => format!(
            "webdav://{}",
            url.trim_start_matches("https://").trim_end_matches('/')
        ),
        RemotePlace::GitHub { repo, .. } => format!("github://{repo}"),
        RemotePlace::Sftp { host, .. } => format!("sftp://{host}"),
    };
    PathBuf::from(format!("{at}/{dir}/{name}"))
}

/// Whether a card's place is kept by an API (its icon).
pub fn at_a_place(folder: &str) -> bool {
    ["onedrive://", "gdrive://", "webdav://", "github://"]
        .iter()
        .any(|p| folder.starts_with(p))
}

/// The shared syncs kept in the folder `base` (their names).
pub fn shares_in(base: &RemotePlace, secret: &Secret) -> Result<Vec<String>, String> {
    let names = crate::remote::names(base, secret).map_err(|e| e.to_string())?;
    let mut out: Vec<String> = match base {
        // No folders in Google's app data folder: `<name>-cleis-org.json`.
        RemotePlace::GoogleDrive { .. } => {
            let end = format!("-{}", crate::folder_org::ORG_FILE);
            names
                .iter()
                .filter_map(|n| n.strip_suffix(&end).map(str::to_owned))
                .collect()
        }
        _ => names.into_iter().filter(|n| !n.contains('.')).collect(),
    };
    out.sort();
    out.dedup();
    Ok(out)
}

/// Mockup 69c2: the dialog of a new shared sync, or of what one shares.
pub struct SharedForm {
    pub place: SharePlace,
    pub name: Entity<InputState>,
    /// SFTP: server, port, user, folder, password.
    pub sftp: Vec<Entity<InputState>>,
    pub ticks: BTreeSet<SpaceId>,
    /// The Library's pages ticked, and the pages it can share (read once, when it opens).
    pub pages: BTreeSet<PageId>,
    pub roots: Vec<(PageId, String)>,
    /// My calendar ticked.
    pub calendar: bool,
    /// "What is shared" of this shared sync, rather than a new one.
    pub edit: Option<String>,
    pub error: Option<SharedString>,
}

#[derive(Default)]
pub struct SharedUi {
    pub form: Option<SharedForm>,
    /// What the shared sync being made will share.
    pub pending: Option<(Vec<SpaceId>, Vec<PageId>, bool)>,
    /// Join: several shared syncs at the place signed in to, to choose from.
    pub choose: Option<(RemotePlace, Secret, Vec<String>)>,
}

/// The folders of the vault a shared sync can share: (Vault, Contacts).
fn own_folders(s: &Session) -> (Vec<&cleis_store::SpaceInfo>, Vec<&cleis_store::SpaceInfo>) {
    let own = |contacts: bool| {
        s.spaces
            .iter()
            .filter(|sp| !sp.calendar && sp.for_contacts == contacts && !s.is_org_space(sp.id))
            .collect::<Vec<_>>()
    };
    (own(false), own(true))
}

/// "Vault: Shared logins · Contacts: Suppliers" under a shared sync's name.
pub fn summary(s: &Session, key: &str) -> String {
    let Some(c) = shared_of(s, key) else {
        return String::new();
    };
    let (vault, contacts) = own_folders(s);
    let names = |list: &[&cleis_store::SpaceInfo]| {
        list.iter()
            .filter(|sp| c.spaces.iter().any(|(p, _)| *p == sp.id))
            .map(|sp| crate::i18n::tr_dynamic(&sp.name).to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut parts = vec![];
    let n = names(&vault);
    if !n.is_empty() {
        parts.push(format!("{}: {n}", tr("Vault")));
    }
    let pages: Vec<String> = library_roots(s)
        .into_iter()
        .filter(|(id, _)| c.pages.contains(id))
        .map(|(_, t)| t)
        .collect();
    if !pages.is_empty() {
        parts.push(format!("{}: {}", tr("Library"), pages.join(", ")));
    }
    if c.calendar {
        parts.push(format!("{}: {}", tr("Calendar"), tr("My calendar")));
    }
    let n = names(&contacts);
    if !n.is_empty() {
        parts.push(format!("{}: {n}", tr("Contacts")));
    }
    parts.join(" · ")
}

fn place_text(f: &SharedForm, cx: &gpui_kit::App) -> String {
    match &f.place {
        SharePlace::Folder(p) => p.display().to_string(),
        SharePlace::Sftp => "SFTP".into(),
        SharePlace::Place { label, .. } => {
            let name = slug(f.name.read(cx).value().as_ref());
            format!("{label} › {SHARE_DIR}/{name}")
        }
    }
}

pub fn dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let f = s.shared.form.as_ref()?;
    let (vault, contacts) = own_folders(s);
    let mut body = dialog_box(t).id("shared-form").child(
        div()
            .text_size(TEXT_LG)
            .line_height(px(20.))
            .font_weight(W_MEDIUM)
            .child(tr(if f.edit.is_some() {
                "What is shared"
            } else {
                "New shared sync"
            })),
    );
    if f.edit.is_none() {
        body = body.child(field(
            t,
            "Place",
            div()
                .id("shared-place")
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .truncate()
                .child(place_text(f, cx)),
        ));
        if matches!(f.place, SharePlace::Sftp) && f.sftp.len() == 5 {
            body = body
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .child(div().flex_1().child(field(
                            t,
                            "Server",
                            Input::new(&f.sftp[0]).id("shared-sftp-host"),
                        )))
                        .child(div().w(px(80.)).child(field(
                            t,
                            "Port",
                            Input::new(&f.sftp[1]).id("shared-sftp-port"),
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .child(div().flex_1().child(field(
                            t,
                            "User",
                            Input::new(&f.sftp[2]).id("shared-sftp-user"),
                        )))
                        .child(div().flex_1().child(field(
                            t,
                            "Folder",
                            Input::new(&f.sftp[3]).id("shared-sftp-path"),
                        ))),
                )
                .child(field(
                    t,
                    "Password",
                    Input::new(&f.sftp[4]).id("shared-sftp-pass"),
                ));
        }
        body = body.child(field(t, "Name", Input::new(&f.name).id("shared-name")));
    }
    let mut tree = div()
        .flex()
        .flex_col()
        .px(px(8.))
        .py(px(4.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD);
    tree = space_group(tree, f, "Vault", "key", &vault, t, cx);
    // The Library: its pages at the top, each with every page under it.
    if !f.roots.is_empty() {
        let ids: Vec<PageId> = f.roots.iter().map(|r| r.0).collect();
        let on = ids.iter().filter(|id| f.pages.contains(id)).count();
        let all = on == ids.len();
        tree = tree.child(
            group_head("Library", "book", on, ids.len(), t)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = this.session().and_then(|s| s.shared.form.as_mut()) {
                        for id in &ids {
                            if all {
                                f.pages.remove(id);
                            } else {
                                f.pages.insert(*id);
                            }
                        }
                    }
                    cx.notify();
                }))
                .test_support(),
        );
        for (id, title) in &f.roots {
            let id = *id;
            tree = tree.child(
                leaf(
                    format!("shared-page-{id}"),
                    f.pages.contains(&id),
                    "file",
                    title.clone(),
                    t,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = this.session().and_then(|s| s.shared.form.as_mut())
                        && !f.pages.remove(&id)
                    {
                        f.pages.insert(id);
                    }
                    cx.notify();
                }))
                .test_support(),
            );
        }
    }
    // The Calendar: My calendar, shown to the members with its titles.
    let cal = f.calendar;
    tree = tree
        .child(
            group_head("Calendar", "calendar", usize::from(cal), 1, t)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = this.session().and_then(|s| s.shared.form.as_mut()) {
                        f.calendar = !cal;
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .child(
            leaf(
                "shared-cal-mine".into(),
                cal,
                "calendar",
                tr("My calendar").into(),
                t,
            )
            .tooltip(tip(tr(
                "Its events and tasks, titles included, in the shared sync's calendar",
            )))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(f) = this.session().and_then(|s| s.shared.form.as_mut()) {
                    f.calendar = !cal;
                }
                cx.notify();
            }))
            .test_support(),
        );
    tree = space_group(tree, f, "Contacts", "users", &contacts, t, cx);
    body = body
        .child(field(t, "Shared", tree))
        .when_some(f.error.clone(), |d, e| {
            d.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.danger_text)
                    .child(crate::i18n::tr_dynamic(&e)),
            )
        })
        .child(
            div()
                .pt(px(8.))
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    button("shared-cancel", t, BtnKind::Default, false)
                        .child(tr("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.shared.form = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .child(
                    button("shared-go", t, BtnKind::Primary, false)
                        .child(tr(if f.edit.is_some() { "Save" } else { "Create" }))
                        .on_click(cx.listener(|this, _, _, cx| this.shared_go(cx)))
                        .test_support(),
                ),
        );
    Some(scrim(t).child(body.test_support()))
}

/// A tab's line in the dialog: its box (ticked, half or not), icon, name and count.
fn group_head(
    tab: &'static str,
    icon_name: &str,
    on: usize,
    of: usize,
    t: &Tokens,
) -> gpui_kit::Stateful<Div> {
    let all = on == of && of > 0;
    div()
        .id(SharedString::from(format!("shared-tab-{tab}")))
        .h(px(30.))
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .child(tick_box_some(t, all, on > 0 && !all))
        .child(icon(icon_name, 14., t.text_muted))
        .child(div().flex_1().font_weight(W_MEDIUM).child(tr(tab)))
        .child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(format!("{on}/{of}")),
        )
}

/// A folder's line under its tab.
fn leaf(
    id: String,
    ticked: bool,
    icon_name: &str,
    name: String,
    t: &Tokens,
) -> gpui_kit::Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .h(px(28.))
        .pl(px(22.))
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .child(tick_box_some(t, ticked, false))
        .child(icon(icon_name, 14., t.text_muted))
        .child(div().flex_1().truncate().child(name))
}

/// The Vault's or the Contacts' folders.
fn space_group(
    mut tree: Div,
    f: &SharedForm,
    tab: &'static str,
    icon_name: &str,
    list: &[&cleis_store::SpaceInfo],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    if list.is_empty() {
        return tree;
    }
    let ids: Vec<SpaceId> = list.iter().map(|sp| sp.id).collect();
    let on = ids.iter().filter(|id| f.ticks.contains(id)).count();
    let all = on == ids.len();
    tree = tree.child(
        group_head(tab, icon_name, on, ids.len(), t)
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(f) = this.session().and_then(|s| s.shared.form.as_mut()) {
                    for id in &ids {
                        if all {
                            f.ticks.remove(id);
                        } else {
                            f.ticks.insert(*id);
                        }
                    }
                }
                cx.notify();
            }))
            .test_support(),
    );
    for sp in list {
        let id = sp.id;
        tree = tree.child(
            leaf(
                format!("shared-folder-{id}"),
                f.ticks.contains(&id),
                sp.icon.as_deref().unwrap_or("folder"),
                crate::i18n::tr_dynamic(&sp.name).to_string(),
                t,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(f) = this.session().and_then(|s| s.shared.form.as_mut())
                    && !f.ticks.remove(&id)
                {
                    f.ticks.insert(id);
                }
                cx.notify();
            }))
            .test_support(),
        );
    }
    tree
}

impl CleisApp {
    /// The dialog of a new shared sync at `place` (mockup 69c2).
    pub fn open_shared_form(
        &mut self,
        place: SharePlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let make = |ph: &str, mask: bool, window: &mut Window, cx: &mut Context<Self>| {
            let ph = ph.to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(ph).masked(mask))
        };
        let name = make("Studio share", false, window, cx);
        name.update(cx, |i, cx| i.focus(window, cx));
        let sftp = if matches!(place, SharePlace::Sftp) {
            let port = make("22", false, window, cx);
            port.update(cx, |i, cx| i.set_value("22", window, cx));
            vec![
                make("nas.example-studio.com", false, window, cx),
                port,
                make("", false, window, cx),
                make("/share/cleis", false, window, cx),
                make("", true, window, cx),
            ]
        } else {
            vec![]
        };
        if let Some(s) = self.session() {
            s.place_menu = None;
            let roots = library_roots(s);
            s.shared.form = Some(SharedForm {
                place,
                name,
                sftp,
                ticks: BTreeSet::new(),
                pages: BTreeSet::new(),
                roots,
                calendar: false,
                edit: None,
                error: None,
            });
        }
        cx.notify();
    }

    /// "···" › What is shared: the same boxes, for a shared sync that exists.
    pub fn open_shared_edit(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| InputState::new(window, cx));
        if let Some(s) = self.session() {
            let c = shared_of(s, &key).unwrap_or_default();
            let roots = library_roots(s);
            s.place_menu = None;
            s.shared.form = Some(SharedForm {
                place: SharePlace::Sftp,
                name,
                sftp: vec![],
                ticks: c.spaces.iter().map(|(p, _)| *p).collect(),
                pages: c.pages.iter().copied().collect(),
                roots,
                calendar: c.calendar,
                edit: Some(key),
                error: None,
            });
        }
        cx.notify();
    }

    /// New shared sync › Folder (a folder of this computer, a network share, one kept in step
    /// by a drive's app).
    pub fn pick_shared_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.place_menu = None;
        }
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Choose folder").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                this.update_in(cx, |app, window, cx| {
                    app.open_shared_form(SharePlace::Folder(p), window, cx)
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// Signed in to the account everybody shares (Google Drive, OneDrive): a new shared sync
    /// there, or the one it holds to join.
    pub fn shared_signed(
        &mut self,
        c: Cloud,
        api: &str,
        g: crate::cloud::Grant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new = self.cloud_shared.take().unwrap_or(true);
        self.cloud = None;
        let secret = Secret {
            token: g.token,
            key: String::new(),
            refresh: g.refresh,
            expires: g.expires,
        };
        let base = share_place(c, api, &g.account, SHARE_DIR);
        if new {
            let label = place_label(&base);
            self.open_shared_form(
                SharePlace::Place {
                    base: Box::new(base),
                    secret,
                    label,
                },
                window,
                cx,
            );
            return;
        }
        let task = cx.background_spawn({
            let (base, secret) = (base.clone(), secret.clone());
            async move { shares_in(&base, &secret) }
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| match r {
                Ok(list) => app.shared_found(base, secret, list, cx),
                Err(e) => app.toast(crate::i18n::tr_dynamic(&e).to_string(), cx),
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Join: the shared syncs found at a place; one is taken at once, several are listed.
    pub fn shared_found(
        &mut self,
        base: RemotePlace,
        secret: Secret,
        list: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        match list.len() {
            0 => self.toast(tr("No shared sync at this place"), cx),
            1 => self.shared_join_at(base, secret, &list[0], cx),
            _ => {
                if let Some(s) = self.session() {
                    s.shared.choose = Some((base, secret, list));
                }
                cx.notify();
            }
        }
    }

    /// The shared sync `name` at the place, in the Join form (its code next).
    pub fn shared_join_at(
        &mut self,
        base: RemotePlace,
        secret: Secret,
        name: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.shared.choose = None;
        }
        let url = url_of(&base, name).display().to_string();
        if let Some(j) = self.join_form_mut() {
            j.remote = Some(crate::org::SftpSecret {
                secret,
                host_key: String::new(),
                place: Some(base.file(name)),
            });
            j.address_fill = Some(url);
        }
        self.new_shared_sync(false, cx);
    }

    /// Create (or Save, for what a shared sync shares).
    pub fn shared_go(&mut self, cx: &mut Context<Self>) {
        let demo = self.demo;
        let Some(s) = self.session() else { return };
        let Some(f) = s.shared.form.as_ref() else {
            return;
        };
        let ticks: Vec<SpaceId> = f.ticks.iter().copied().collect();
        let (pages, calendar): (Vec<PageId>, bool) =
            (f.pages.iter().copied().collect(), f.calendar);
        if let Some(key) = f.edit.clone() {
            let mut c = shared_of(s, &key).unwrap_or_default();
            c.spaces.retain(|(p, _)| ticks.contains(p));
            for p in ticks {
                if !c.spaces.iter().any(|(x, _)| *x == p) {
                    c.spaces.push((p, None));
                }
            }
            c.pages = pages;
            c.calendar = calendar;
            let _ = s.vault.set_org_setting(&setting(&key), &c);
            s.agenda.mirror_dirty = true;
            s.shared.form = None;
            self.in_org(&key, |app| app.shared_follow(cx));
            cx.notify();
            return;
        }
        let name = f.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            if let Some(f) = s.shared.form.as_mut() {
                f.error = Some(tr("Name the shared sync").into());
            }
            cx.notify();
            return;
        }
        if demo {
            s.shared.form = None;
            self.toast(tr("Not in the demo"), cx);
            return;
        }
        let me = match super::profile::effective(s).name.trim() {
            "" => crate::org::device_name(),
            n => n.to_owned(),
        };
        let v = |e: &Entity<InputState>| e.read(cx).value().trim().to_owned();
        let (folder, sign_in) = match &f.place {
            SharePlace::Folder(p) => {
                if p.join(crate::folder_org::ORG_FILE).is_file() {
                    if let Some(f) = s.shared.form.as_mut() {
                        f.error =
                            Some(tr("This folder already holds a shared sync: join it").into());
                    }
                    cx.notify();
                    return;
                }
                (p.clone(), None)
            }
            SharePlace::Sftp => {
                let place = crate::folder_store::SftpPlace {
                    host: v(&f.sftp[0]),
                    port: v(&f.sftp[1]).parse().unwrap_or(22),
                    user: v(&f.sftp[2]),
                    path: format!("/{}", v(&f.sftp[3]).trim_start_matches('/')),
                };
                if place.host.is_empty() || place.user.is_empty() {
                    if let Some(f) = s.shared.form.as_mut() {
                        f.error = Some(tr("Enter the server and the user").into());
                    }
                    cx.notify();
                    return;
                }
                let secret = crate::org::SftpSecret {
                    secret: Secret {
                        token: f.sftp[4].read(cx).value().to_string(),
                        ..Default::default()
                    },
                    host_key: String::new(),
                    place: None,
                };
                (PathBuf::from(place.url()), Some(secret))
            }
            SharePlace::Place { base, secret, .. } => {
                let dir = slug(&name);
                (
                    url_of(base, &dir),
                    Some(crate::org::SftpSecret {
                        secret: secret.clone(),
                        host_key: String::new(),
                        place: Some(base.file(&dir)),
                    }),
                )
            }
        };
        s.shared.form = None;
        s.shared.pending = Some((ticks, pages, calendar));
        self.org_create_in_folder(name, me, folder, sign_in, cx);
    }

    /// The shared sync just made: what it shares, kept under its key.
    pub fn shared_made(&mut self, key: &str) {
        let Some(s) = self.session() else { return };
        if let Some((ticks, pages, calendar)) = s.shared.pending.take() {
            let c = Shared {
                spaces: ticks.into_iter().map(|p| (p, None)).collect(),
                pages,
                calendar,
                ..Default::default()
            };
            let _ = s.vault.set_org_setting(&setting(key), &c);
            s.agenda.mirror_dirty = true;
        }
    }

    /// Carries what changed between the folders shared and their copies in the shared sync
    /// shown (`Session::org`): called before each of its syncs.
    pub fn shared_follow(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(o) = s.org.as_ref() else { return };
        if !o.m.in_folder() || o.state.is_none() || o.pin.is_some() {
            return;
        }
        let (key, org) = (o.m.key(), o.m.org);
        let Some(mut c) = shared_of(s, &key)
            .filter(|c| !c.spaces.is_empty() || !c.pages.is_empty() || c.calendar)
        else {
            return;
        };
        let before = c.clone();
        let mut changed = false;
        for i in 0..c.spaces.len() {
            let (p, there) = c.spaces[i];
            let Some(s) = self.session() else { return };
            let Some(info) = s.spaces.iter().find(|x| x.id == p).cloned() else {
                continue;
            };
            let o_space = match there {
                Some(id) => id,
                None => {
                    let Some(id) =
                        self.org_new_shared_space(info.name.clone(), info.for_contacts, cx)
                    else {
                        continue;
                    };
                    c.spaces[i].1 = Some(id);
                    id
                }
            };
            let Some(s) = self.session() else { return };
            // The copy is not in this vault (yet): nothing is carried, nothing is deleted.
            if !s.spaces.iter().any(|x| x.id == o_space) {
                continue;
            }
            changed |= if info.for_contacts {
                follow_contacts(s, &mut c, p, o_space, org)
            } else {
                follow_entries(s, &mut c, p, o_space, org)
            };
        }
        // The Library's pages and My calendar go to the shared sync's calendar space (its
        // Library is there too).
        let cal = if c.pages.is_empty() && !c.calendar {
            None
        } else {
            self.ensure_calendar(&key, cx)
        };
        let Some(s) = self.session() else { return };
        if let Some(cal) = cal.filter(|cal| s.vault.space_key(*cal).is_some()) {
            if !c.pages.is_empty() {
                changed |= follow_pages(s, &mut c, cal, org);
            }
            if c.calendar && !s.agenda.mirrors.iter().any(|m| m.space == Some(cal)) {
                s.agenda.mirror_dirty = true;
            }
        }
        if c != before {
            let _ = s.vault.set_org_setting(&setting(&key), &c);
        }
        if changed {
            crate::screens::library::reload(s);
            let _ = crate::sync::reload(s);
            s.refilter();
            cx.notify();
        }
    }
}

/// The pages under `root` (itself included) among `docs`, in `space`.
fn tree_of(
    docs: &BTreeMap<PageId, (SpaceId, PageDoc, cleis_core::library::Meta)>,
    root: PageId,
    space: SpaceId,
) -> BTreeSet<PageId> {
    docs.iter()
        .filter(|(_, (sp, _, _))| *sp == space)
        .filter(|(id, _)| {
            let mut at = Some(**id);
            for _ in 0..64 {
                match at {
                    Some(x) if x == root => return true,
                    Some(x) => at = docs.get(&x).and_then(|d| d.2.parent),
                    None => return false,
                }
            }
            false
        })
        .map(|(id, _)| *id)
        .collect()
}

/// A file's pieces, opened, when they make the file its description says.
fn file_bytes(s: &Session, id: PageId, info: &cleis_core::library::FileInfo) -> Option<Vec<u8>> {
    let mut all = vec![];
    for n in 0..info.chunks {
        let (space, sealed) = s.vault.sealed_blob(id, n).ok()??;
        let key = s.vault.blob_key(space).ok()?;
        all.extend(key.open(id, n, &sealed).ok()?);
    }
    let hex = data_encoding::HEXLOWER.encode(&seamline_crypto::sha256(&all));
    (hex == info.hash).then_some(all)
}

/// Writes a file's pieces for the page `id` of `space`.
fn put_file(s: &Session, id: PageId, space: SpaceId, bytes: &[u8]) -> bool {
    let Ok(key) = s.vault.blob_key(space) else {
        return false;
    };
    let _ = s.vault.purge_blobs(id, 0);
    for (n, piece) in bytes.chunks(cleis_core::library::CHUNK).enumerate() {
        let Ok(sealed) = key.seal(id, n as u32, piece) else {
            return false;
        };
        if s.vault
            .put_sealed_blob(space, id, n as u32, &sealed)
            .is_err()
        {
            return false;
        }
    }
    true
}

/// The Library's pages shared (each with the pages under it) carried both ways between this
/// vault's Library and the shared sync's: the copies are the same documents (their history
/// merges), under the paired ids; only the parent is turned from one side to the other.
fn follow_pages(s: &mut Session, c: &mut Shared, cal: SpaceId, org: uuid::Uuid) -> bool {
    let home = s.vault.home_space();
    let mut docs: BTreeMap<PageId, (SpaceId, PageDoc, cleis_core::library::Meta)> = s
        .vault
        .pages()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, sp, b)| {
            let d = PageDoc::from_bytes(id, &b).ok()?;
            let m = d.meta_info();
            Some((id, (sp, d, m)))
        })
        .collect();
    let there = |id: PageId| PageId(pair(id.0, org));
    let mut changed = false;
    for root in c.pages.clone() {
        let mine = tree_of(&docs, root, home);
        let theirs = tree_of(&docs, there(root), cal);
        let mut keys: BTreeSet<PageId> = mine.clone();
        keys.extend(theirs.iter().map(|x| there(*x)));
        // A parent on the other side (the top stays at the top).
        let turn = |p: Option<PageId>, id: PageId, to_copy: bool| -> Option<PageId> {
            if id == root || id == there(root) {
                return None;
            }
            p.map(|p| {
                let on_copy_side = theirs.contains(&p) || p == there(root);
                match (to_copy, on_copy_side) {
                    (true, false) | (false, true) => there(p),
                    _ => p,
                }
            })
        };
        for o in keys {
            let cid = there(o);
            let seen = c.page_seen.get(&o.0).copied();
            match (docs.contains_key(&o), docs.contains_key(&cid)) {
                (true, true) => {
                    let now = (docs[&o].1.stamp(), docs[&cid].1.stamp());
                    if seen == Some(now) {
                        continue;
                    }
                    let cb = docs[&cid].1.to_bytes();
                    let od = &mut docs.get_mut(&o).expect("there").1;
                    let _ = od.merge(&cb);
                    let p = od.meta_info().parent;
                    let _ = od.set_parent(turn(p, o, false));
                    let ob = od.to_bytes();
                    let cd = &mut docs.get_mut(&cid).expect("there").1;
                    let _ = cd.merge(&ob);
                    let p = cd.meta_info().parent;
                    let _ = cd.set_parent(turn(p, cid, true));
                    let (om, cm) = (docs[&o].1.meta_info(), docs[&cid].1.meta_info());
                    let _ = s
                        .vault
                        .put_page(o, docs[&o].0, om.updated, &docs[&o].1.to_bytes());
                    let _ = s
                        .vault
                        .put_page(cid, cal, cm.updated, &docs[&cid].1.to_bytes());
                    c.page_seen
                        .insert(o.0, (docs[&o].1.stamp(), docs[&cid].1.stamp()));
                    changed = true;
                }
                (true, false) if seen.is_some() => {
                    // Deleted for good in the shared sync.
                    let _ = s.vault.purge_page(o);
                    let _ = s.vault.purge_blobs(o, 0);
                    c.page_seen.remove(&o.0);
                    c.files.remove(&o.0);
                    changed = true;
                }
                (true, false) => {
                    let Ok(cd) = PageDoc::from_bytes(cid, &docs[&o].1.to_bytes()) else {
                        continue;
                    };
                    let _ = cd.set_parent(turn(docs[&o].2.parent, o, true));
                    let m = cd.meta_info();
                    let _ = s.vault.put_page(cid, cal, m.updated, &cd.to_bytes());
                    c.page_seen.insert(o.0, (docs[&o].1.stamp(), cd.stamp()));
                    docs.insert(cid, (cal, cd, m));
                    changed = true;
                }
                (false, true) if seen.is_some() => {
                    // Deleted for good here.
                    let _ = s.vault.purge_page(cid);
                    let _ = s.vault.purge_blobs(cid, 0);
                    c.page_seen.remove(&o.0);
                    c.files.remove(&o.0);
                    changed = true;
                }
                (false, true) => {
                    let Ok(od) = PageDoc::from_bytes(o, &docs[&cid].1.to_bytes()) else {
                        continue;
                    };
                    let _ = od.set_parent(turn(docs[&cid].2.parent, cid, false));
                    let m = od.meta_info();
                    let _ = s.vault.put_page(o, home, m.updated, &od.to_bytes());
                    c.page_seen.insert(o.0, (od.stamp(), docs[&cid].1.stamp()));
                    docs.insert(o, (home, od, m));
                    changed = true;
                }
                (false, false) => {}
            }
            // A file: its content follows its description (the side whose pieces make it).
            if let (Some(a), Some(b)) = (docs.get(&o), docs.get(&cid))
                && let Some(info) = a.1.meta_info().file
                && c.files.get(&o.0) != Some(&info.hash)
            {
                let (oa, ob) = (a.0, b.0);
                let done = match (file_bytes(s, o, &info), file_bytes(s, cid, &info)) {
                    (Some(_), Some(_)) => true,
                    (Some(bytes), None) => put_file(s, cid, ob, &bytes),
                    (None, Some(bytes)) => put_file(s, o, oa, &bytes),
                    // Not all there yet (still coming from a sync).
                    (None, None) => false,
                };
                if done {
                    c.files.insert(o.0, info.hash);
                }
            }
        }
    }
    changed
}

/// One kind of item carried both ways between a folder `p` and its copy `o`.
macro_rules! follow {
    ($name:ident, $ty:ty, $id:ident, $list:ident, $put:ident, $delete:ident) => {
        fn $name(s: &mut Session, c: &mut Shared, p: SpaceId, o: SpaceId, org: uuid::Uuid) -> bool {
            let mine: Vec<$ty> = s.$list.iter().filter(|e| e.space == p).cloned().collect();
            let theirs: Vec<$ty> = s.$list.iter().filter(|e| e.space == o).cloned().collect();
            let mut changed = false;
            for e in &mine {
                let there = $id(pair(e.id.0, org));
                let mut copy = e.clone();
                copy.id = there;
                copy.space = o;
                match theirs.iter().find(|x| x.id == there) {
                    Some(x) if *x == copy => {
                        c.seen.insert(e.id.0, e.updated);
                    }
                    // Changed on a side: the last change wins.
                    Some(x) if x.updated > e.updated => {
                        let mut back = x.clone();
                        back.id = e.id;
                        back.space = p;
                        if s.vault.$put(&back).is_ok() {
                            c.seen.insert(e.id.0, back.updated);
                            changed = true;
                        }
                    }
                    Some(_) => {
                        if s.vault.$put(&copy).is_ok() {
                            c.seen.insert(e.id.0, e.updated);
                            changed = true;
                        }
                    }
                    // Carried before and unchanged since: deleted in the shared sync.
                    None if c.seen.get(&e.id.0).is_some_and(|at| e.updated <= *at) => {
                        if s.vault.$delete(e.id).is_ok() {
                            c.seen.remove(&e.id.0);
                            changed = true;
                        }
                    }
                    None => {
                        if s.vault.$put(&copy).is_ok() {
                            c.seen.insert(e.id.0, e.updated);
                            changed = true;
                        }
                    }
                }
            }
            for x in &theirs {
                let here = $id(pair(x.id.0, org));
                if mine.iter().any(|e| e.id == here) {
                    continue;
                }
                // Carried before and unchanged since: deleted in the vault.
                if c.seen.get(&here.0).is_some_and(|at| x.updated <= *at) {
                    if s.vault.$delete(x.id).is_ok() {
                        c.seen.remove(&here.0);
                        changed = true;
                    }
                } else {
                    let mut back = x.clone();
                    back.id = here;
                    back.space = p;
                    if s.vault.$put(&back).is_ok() {
                        c.seen.insert(here.0, back.updated);
                        changed = true;
                    }
                }
            }
            changed
        }
    };
}

follow!(
    follow_entries,
    Entry,
    EntryId,
    entries,
    put_entry,
    delete_entry
);
follow!(
    follow_contacts,
    Contact,
    ContactId,
    contacts,
    put_contact,
    delete_contact
);

/// The menu of places of "New shared sync" and of "Join" (mockup 69c: the menu of "Add a
/// place").
pub fn place_menu(new: bool, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let item = |id: String,
                icon_name: &'static str,
                label: &'static str,
                tip_text: &'static str,
                p: Provider,
                cx: &mut Context<CleisApp>| {
        menu_item(id, t, Some(icon_name), tr(label).to_owned(), false)
            .tooltip(tip(crate::i18n::tr_dynamic(tip_text)))
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(s) = this.session() {
                    s.place_menu = None;
                }
                match p {
                    Provider::GoogleDrive | Provider::OneDrive => {
                        let c = if p == Provider::OneDrive {
                            Cloud::Microsoft
                        } else {
                            Cloud::Google
                        };
                        this.start_cloud(c, window, cx);
                        if this.cloud.is_some() {
                            this.cloud_shared = Some(new);
                        }
                    }
                    Provider::WebDav | Provider::GitHub => {
                        this.open_shared_place(p, new, window, cx)
                    }
                    Provider::Sftp if new => this.open_shared_form(SharePlace::Sftp, window, cx),
                    Provider::Folder if new => this.pick_shared_folder(window, cx),
                    Provider::Folder => {
                        this.new_shared_sync(false, cx);
                        this.pick_join_folder(cx);
                    }
                    _ => this.new_shared_sync(false, cx),
                }
                cx.notify();
            }))
            .test_support()
    };
    let pre = if new { "shared-new" } else { "shared-join" };
    let id = |n: &str| format!("{pre}-{n}");
    menu_box(t)
        .top(px(32.))
        .right_0()
        .w(px(240.))
        .child(item(
            id("gdrive"),
            "cloud",
            "Google Drive",
            "A Google account everybody signs in to; Cleis sees only its own files",
            Provider::GoogleDrive,
            cx,
        ))
        .child(item(
            id("onedrive"),
            "cloud",
            "OneDrive",
            "A Microsoft account everybody signs in to; Cleis sees only its own folder",
            Provider::OneDrive,
            cx,
        ))
        .child(item(
            id("nas"),
            "server",
            "NAS",
            "Synology, QNAP, Nextcloud over WebDAV: the NAS keeps the files",
            Provider::WebDav,
            cx,
        ))
        .child(item(
            id("sftp"),
            "window",
            "SFTP",
            "Any server or NAS you reach over SSH",
            Provider::Sftp,
            cx,
        ))
        // Audit of 09/12 (point 22): the order of Add a place (GitHub, then Folder).
        .child(item(
            id("github"),
            "repo",
            "GitHub",
            "A private repository everybody's token reaches",
            Provider::GitHub,
            cx,
        ))
        .child(item(
            id("folder"),
            "folder",
            "Folder",
            "A folder on this computer, a network share, or one kept in step by a drive's app",
            Provider::Folder,
            cx,
        ))
}

/// Join, several shared syncs at the place: which one.
pub fn choose_dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let (_, _, list) = s.shared.choose.as_ref()?;
    let mut body = dialog_box(t).id("shared-choose").child(
        div()
            .text_size(TEXT_LG)
            .line_height(px(20.))
            .font_weight(W_MEDIUM)
            .child(tr("Which shared sync?")),
    );
    let mut rows = div()
        .flex()
        .flex_col()
        .px(px(8.))
        .py(px(4.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD);
    for (i, name) in list.iter().enumerate() {
        rows = rows.child(
            div()
                .id(SharedString::from(format!("shared-choose-{i}")))
                .h(px(32.))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(icon("folder", 14., t.text_muted))
                .child(div().flex_1().truncate().child(name.replace('_', " ")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let Some((base, secret, list)) =
                        this.session().and_then(|s| s.shared.choose.take())
                    else {
                        return;
                    };
                    this.shared_join_at(base, secret, &list[i], cx);
                }))
                .test_support(),
        );
    }
    body = body.child(rows).child(
        div().pt(px(8.)).flex().justify_end().child(
            button("shared-choose-cancel", t, BtnKind::Default, false)
                .child(tr("Cancel"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.shared.choose = None;
                    }
                    cx.notify();
                }))
                .test_support(),
        ),
    );
    Some(scrim(t).child(body.test_support()))
}
