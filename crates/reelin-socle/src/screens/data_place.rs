//! Where a server's data goes on the machine it is installed on (mockups 61a, 61b, 61c): the
//! "Data folder" row of Create an organization and of Move…, and the dialog that lists the
//! machine's disks and folders, makes, renames and removes the empty folders made there.
//! Folders only: the machine's files are never shown nor changed.

use crate::app::CleisApp;
use crate::i18n::tr;
use crate::nas::{Disk, FolderChange, Found, Nas, System};
use crate::screens::org::{JoinForm, NasForm};
use crate::theme::*;
use crate::ui::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Entity, SharedString, TestSupportExt, Window, div, px};
use std::collections::{BTreeMap, BTreeSet};

/// The dialog's state (mockup 61b).
pub struct Browse {
    /// Closed, it keeps the folders made in it (they can still be renamed or removed).
    pub shown: bool,
    /// Keys (Escape) come to the dialog, outside the main view.
    pub focus: gpui_kit::FocusHandle,
    pub disk: usize,
    /// The folder open (on the machine).
    pub path: String,
    /// Its folders (name, empty); `None` while they are read.
    pub folders: Option<Vec<(String, bool)>>,
    /// The folder picked in it.
    pub picked: Option<String>,
    /// Folders made in this dialog (full paths): only those are renamed or removed here.
    pub made: BTreeSet<String>,
    /// A name being typed: a new folder (`None`) or a new name for one made here.
    pub naming: Option<(Option<String>, Entity<InputState>)>,
    pub menu: Option<String>,
    pub error: Option<String>,
    /// Answers kept only for the latest question.
    pub asked: u64,
    /// Demo and tests: a machine without the network (folder → its folders).
    pub fake: Option<BTreeMap<String, Vec<(String, bool)>>>,
}

/// `name` in `dir`, written the machine's way.
pub fn join(dir: &str, name: &str, windows: bool) -> String {
    let sep = if windows { '\\' } else { '/' };
    if dir.ends_with(sep) {
        format!("{dir}{name}")
    } else {
        format!("{dir}{sep}{name}")
    }
}

/// The folder above `path` (`None` at a disk's top).
fn parent(path: &str, windows: bool) -> Option<(String, String)> {
    let sep = if windows { '\\' } else { '/' };
    let trimmed = path.trim_end_matches(sep);
    let (dir, name) = trimmed.rsplit_once(sep)?;
    if name.is_empty() {
        return None;
    }
    let dir = if dir.is_empty() || (windows && dir.ends_with(':')) {
        format!("{dir}{sep}")
    } else {
        dir.to_owned()
    };
    Some((dir, name.to_owned()))
}

/// The disk holding `path`: the one with the longest mount point before it.
pub fn disk_of(disks: &[Disk], path: &str) -> Option<usize> {
    let lower = path.to_lowercase();
    disks
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            let m = d.mount.to_lowercase();
            lower == m
                || lower.starts_with(&m)
                    && (m.ends_with('/') || m.ends_with('\\') || {
                        let rest = &lower[m.len()..];
                        rest.starts_with('/') || rest.starts_with('\\')
                    })
        })
        .max_by_key(|(_, d)| d.mount.len())
        .map(|(i, _)| i)
}

/// The machine shown in the demo and the tests (mockup 61b's QNAP).
pub fn fake_disks() -> Vec<Disk> {
    const T: u64 = 1 << 40;
    vec![
        Disk {
            name: "DataVol1".into(),
            mount: "/share/CACHEDEV1_DATA".into(),
            free: T * 12 / 10,
            total: T * 36 / 10,
        },
        Disk {
            name: "Backups".into(),
            mount: "/share/CACHEDEV2_DATA".into(),
            free: T * 28 / 10,
            total: T * 4,
        },
        Disk {
            name: "USB disk".into(),
            mount: "/share/external/DEV3301_1".into(),
            free: T * 4 / 10,
            total: T,
        },
    ]
}

fn fake_tree() -> BTreeMap<String, Vec<(String, bool)>> {
    let v = |l: &[(&str, bool)]| l.iter().map(|(n, e)| ((*n).to_owned(), *e)).collect();
    BTreeMap::from([
        (
            "/share/CACHEDEV1_DATA".into(),
            v(&[("Cleis", false), ("Multimedia", false), ("Public", false)]),
        ),
        (
            "/share/CACHEDEV1_DATA/Cleis".into(),
            v(&[("Organizations", false), ("Studio", true)]),
        ),
        (
            "/share/CACHEDEV1_DATA/Cleis/Organizations".into(),
            v(&[("Old", true)]),
        ),
        ("/share/CACHEDEV2_DATA".into(), v(&[("Archives", false)])),
        ("/share/external/DEV3301_1".into(), vec![]),
    ])
}

impl CleisApp {
    pub(crate) fn join_form_ref(&self) -> Option<&JoinForm> {
        match &self.phase {
            crate::app::Phase::Welcome(w) => Some(&w.join),
            crate::app::Phase::Main(s) => Some(&s.join),
            _ => None,
        }
    }

    fn nas_form(&mut self) -> Option<&mut NasForm> {
        self.join_form_mut().and_then(|j| j.nas.as_mut())
    }

    pub(crate) fn browse(&mut self) -> Option<&mut Browse> {
        self.nas_form().and_then(|n| n.browse.as_mut())
    }

    /// The machine as typed, and what it runs.
    fn machine(&self, cx: &Context<Self>) -> Option<(Nas, Found)> {
        let n = self.join_form_ref()?.nas.as_ref()?;
        let v = |e: &Entity<InputState>| e.read(cx).value().trim().to_owned();
        Some((
            Nas {
                host: v(&n.address),
                port: v(&n.port).parse().unwrap_or(22),
                user: v(&n.user),
                secret: crate::remote::Secret {
                    token: n.password.read(cx).value().to_string(),
                    ..Default::default()
                },
            },
            n.found.clone()?,
        ))
    }

    /// Change… (mockup 61a): opens on the folder above the data folder.
    pub fn open_data_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        let fake = self.demo || self.no_shortcuts;
        let Some(n) = self.nas_form() else { return };
        let Some(f) = n.found.as_ref() else { return };
        let win = f.system == System::Windows;
        let data = n.data.clone().unwrap_or_else(|| f.data.clone());
        if fake && n.disks.is_empty() {
            n.disks = fake_disks();
        }
        let disk = disk_of(&n.disks, &data).unwrap_or(0);
        let (path, picked) = match (parent(&data, win), n.disks.get(disk)) {
            (Some((dir, name)), Some(d))
                if disk_of(&n.disks, &dir) == Some(disk) || dir == d.mount =>
            {
                (dir, Some(name))
            }
            (_, Some(d)) => (d.mount.clone(), None),
            (Some((dir, name)), None) => (dir, Some(name)),
            (None, None) => (data.clone(), None),
        };
        let kept = n.browse.take().map(|b| (b.made, b.fake));
        let (made, kept_fake) = kept.unwrap_or_default();
        n.browse = Some(Browse {
            shown: true,
            focus: focus.clone(),
            disk,
            path: path.clone(),
            folders: None,
            picked,
            made,
            naming: None,
            menu: None,
            error: None,
            asked: 0,
            fake: kept_fake.or_else(|| fake.then(fake_tree)),
        });
        if !fake && self.nas_form().is_some_and(|n| n.disks.is_empty()) {
            self.load_disks(cx);
        }
        self.browse_to(path, cx);
        window.focus(&focus, cx);
    }

    fn load_disks(&mut self, cx: &mut Context<Self>) {
        let Some((nas, found)) = self.machine(cx) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_spawn(async move { crate::nas::disks(&nas, &found) })
                .await;
            this.update(cx, |app, cx| {
                if let Some(n) = app.nas_form() {
                    match r {
                        Ok(d) => {
                            if let Some(b) = n.browse.as_mut() {
                                b.disk = disk_of(&d, &b.path).unwrap_or(0);
                            }
                            n.disks = d;
                        }
                        Err(e) => {
                            if let Some(b) = n.browse.as_mut() {
                                b.error = Some(e);
                            }
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Opens `path` in the dialog (its folders read from the machine).
    pub fn browse_to(&mut self, path: String, cx: &mut Context<Self>) {
        let machine = self.machine(cx);
        let Some(b) = self.browse() else { return };
        if b.path != path {
            b.picked = None;
        }
        b.path = path.clone();
        b.menu = None;
        b.naming = None;
        b.error = None;
        b.asked += 1;
        let asked = b.asked;
        if let Some(tree) = &b.fake {
            b.folders = Some(tree.get(&path).cloned().unwrap_or_default());
            cx.notify();
            return;
        }
        b.folders = None;
        cx.notify();
        let Some((nas, found)) = machine else { return };
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_spawn(async move { crate::nas::folders(&nas, &found, &path) })
                .await;
            this.update(cx, |app, cx| {
                if let Some(b) = app.browse()
                    && b.asked == asked
                {
                    match r {
                        Ok(f) => b.folders = Some(f),
                        Err(e) => {
                            b.folders = Some(vec![]);
                            b.error = Some(e);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn browse_disk(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(n) = self.nas_form() else { return };
        let Some(mount) = n.disks.get(i).map(|d| d.mount.clone()) else {
            return;
        };
        if let Some(b) = n.browse.as_mut() {
            b.disk = i;
        }
        self.browse_to(mount, cx);
    }

    fn windows(&mut self) -> bool {
        self.nas_form()
            .and_then(|n| n.found.as_ref())
            .is_some_and(|f| f.system == System::Windows)
    }

    /// The folder "Use this folder" would take.
    fn browse_chosen(&mut self) -> Option<String> {
        let win = self.windows();
        let b = self.browse()?;
        Some(match &b.picked {
            Some(p) => join(&b.path, p, win),
            None => b.path.clone(),
        })
    }

    /// New folder (mockup 61b): a name typed at the end of the list, Enter makes it.
    pub fn browse_name(
        &mut self,
        rename: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx));
        let start = rename.clone().unwrap_or_default();
        input.update(cx, |i, cx| {
            i.set_value(start, window, cx);
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        let sub = cx.subscribe_in(&input, window, |this: &mut CleisApp, _, ev, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.browse_name_done(true, cx);
                if let Some(f) = this.browse().map(|b| b.focus.clone()) {
                    window.focus(&f, cx);
                }
            }
        });
        self._subs.push(sub);
        if let Some(b) = self.browse() {
            b.menu = None;
            b.naming = Some((rename, input));
        }
        cx.notify();
    }

    pub fn browse_name_done(&mut self, keep: bool, cx: &mut Context<Self>) {
        let win = self.windows();
        let Some(b) = self.browse() else { return };
        let Some((old, input)) = b.naming.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_owned();
        let bad = name.is_empty()
            || name.starts_with('.')
            || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']);
        if !keep || bad || old.as_deref() == Some(name.as_str()) {
            if keep && bad && !name.is_empty() {
                b.error = Some(tr("This name cannot be a folder's").to_owned());
            }
            cx.notify();
            return;
        }
        if b.folders
            .iter()
            .flatten()
            .any(|(n, _)| n.eq_ignore_ascii_case(&name))
        {
            b.error = Some(tr("A folder of this name is already there").to_owned());
            cx.notify();
            return;
        }
        let path = b.path.clone();
        let to = join(&path, &name, win);
        let (target, change) = match &old {
            None => (to.clone(), FolderChange::Make),
            Some(o) => (join(&path, o, win), FolderChange::RenameTo(to.clone())),
        };
        self.browse_change(target, change, Some(name), cx);
    }

    /// Delete (an empty folder made here).
    pub fn browse_remove(&mut self, name: String, cx: &mut Context<Self>) {
        let win = self.windows();
        let Some(b) = self.browse() else { return };
        let target = join(&b.path, &name, win);
        self.browse_change(target, FolderChange::Remove, None, cx);
    }

    /// The data folder follows a folder renamed or removed here.
    fn data_follows(&mut self, target: &str, change: &FolderChange) {
        let Some(n) = self.nas_form() else { return };
        if n.data.as_deref() != Some(target) {
            return;
        }
        n.data = match change {
            FolderChange::RenameTo(to) => Some(to.clone()),
            _ => None,
        };
    }

    /// Applies `change` to `target` on the machine, then shows the folder again with `pick`
    /// picked.
    fn browse_change(
        &mut self,
        target: String,
        change: FolderChange,
        pick: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let win = self.windows();
        let machine = self.machine(cx);
        let Some(b) = self.browse() else { return };
        b.menu = None;
        b.error = None;
        let noted = target.clone();
        let note = move |b: &mut Browse, change: &FolderChange| {
            let target = &noted;
            match change {
                FolderChange::Make => {
                    b.made.insert(target.clone());
                }
                FolderChange::Remove => {
                    b.made.remove(target);
                }
                FolderChange::RenameTo(to) => {
                    b.made.remove(target);
                    b.made.insert(to.clone());
                }
            }
            b.picked = pick.clone();
        };
        if let Some(tree) = b.fake.as_mut() {
            let list = tree.entry(b.path.clone()).or_default();
            let name_of = |p: &str| parent(p, win).map(|(_, n)| n).unwrap_or_default();
            match &change {
                FolderChange::Make => list.push((name_of(&target), true)),
                FolderChange::Remove => list.retain(|(n, _)| *n != name_of(&target)),
                FolderChange::RenameTo(to) => {
                    for (n, _) in list.iter_mut() {
                        if *n == name_of(&target) {
                            *n = name_of(to);
                        }
                    }
                }
            }
            list.sort_by_key(|(n, _)| n.to_lowercase());
            note(b, &change);
            let path = b.path.clone();
            self.data_follows(&target, &change);
            self.browse_to(path, cx);
            if let Some(b) = self.browse() {
                b.picked = pick_after(&change, &target, win);
            }
            return;
        }
        let Some((nas, found)) = machine else { return };
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_spawn({
                    let target = target.clone();
                    async move {
                        crate::nas::change_folder(&nas, &found, &target, &change).map(|_| change)
                    }
                })
                .await;
            this.update(cx, |app, cx| {
                let Some(b) = app.browse() else { return };
                match r {
                    Ok(change) => {
                        let picked = pick_after(&change, &target, win);
                        note(b, &change);
                        let path = b.path.clone();
                        app.data_follows(&target, &change);
                        app.browse_to(path, cx);
                        if let Some(b) = app.browse() {
                            b.picked = picked;
                        }
                    }
                    Err(e) => b.error = Some(e),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn browse_use(&mut self, cx: &mut Context<Self>) {
        let Some(chosen) = self.browse_chosen() else {
            return;
        };
        let Some(n) = self.nas_form() else { return };
        let usual = n.found.as_ref().map(|f| f.data.clone()).unwrap_or_default();
        n.data = (chosen != usual).then_some(chosen);
        if let Some(b) = n.browse.as_mut() {
            b.shown = false;
        }
        cx.notify();
    }

    /// Cancel, Escape: the dialog closes, the data folder stays.
    pub fn browse_close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(b) = self.browse() else { return false };
        if b.naming.take().is_some() || b.menu.take().is_some() {
            cx.notify();
            return true;
        }
        b.shown = false;
        cx.notify();
        true
    }
}

/// The folder picked once `change` is done.
fn pick_after(change: &FolderChange, target: &str, win: bool) -> Option<String> {
    let name = |p: &str| parent(p, win).map(|(_, n)| n);
    match change {
        FolderChange::Make => name(target),
        FolderChange::Remove => None,
        FolderChange::RenameTo(to) => name(to),
    }
}

/// The "Data folder" row (mockup 61a), once the machine is known.
pub fn data_row(n: &NasForm, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let f = n.found.as_ref()?;
    let data = n.data.clone().unwrap_or_else(|| f.data.clone());
    let disk = disk_of(&n.disks, &data).and_then(|i| n.disks.get(i));
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .w(px(120.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(tr("Data folder"))
                    .child(hint(
                        "data-folder-hint",
                        t,
                        "Where the organization's data lives on the machine. Change… to choose another disk or folder.",
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon("database", 14., t.text_muted))
                    .child(
                        div()
                            .id("data-folder")
                            .min_w_0()
                            .truncate()
                            .font_family(FONT_MONO)
                            .child(data)
                            .test_support(),
                    ),
            )
            .children(disk.map(|d| {
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(crate::trf!("{} · {} free", d.name, crate::format::size(d.free)))
            }))
            .child(
                button("data-change", t, BtnKind::Default, false)
                    .child(icon("folder", 14., t.text))
                    .child(tr("Change…"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_data_place(window, cx)))
                    .test_support(),
            ),
    )
}

/// The dialog (mockup 61b), drawn over the window.
pub fn dialog(app: &CleisApp, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    let n = app.join_form_ref()?.nas.as_ref()?;
    let b = n.browse.as_ref().filter(|b| b.shown)?;
    let f = n.found.as_ref()?;
    let win = f.system == System::Windows;
    let what = match f.system {
        System::Qnap => "QNAP",
        System::Systemd | System::Plain => "Linux",
        System::Mac => "macOS",
        System::Windows => "Windows",
    };
    let who = format!(
        "{}@{} · {what}",
        n.user.read(cx).value().trim(),
        n.address.read(cx).value().trim()
    );
    // Disks, on the left.
    let mut disks = div()
        .w(px(240.))
        .flex_none()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .border_r_1()
        .border_color(t.line)
        .child(
            div()
                .pb(px(4.))
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(tr("Disks")),
        );
    if n.disks.is_empty() {
        disks = disks.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(tr("Reading the disks…")),
        );
    }
    for (i, d) in n.disks.iter().enumerate() {
        let on = i == b.disk;
        let used = if d.total == 0 {
            0.
        } else {
            1. - d.free as f32 / d.total as f32
        };
        disks = disks.child(
            div()
                .id(SharedString::from(format!("data-disk-{i}")))
                .p(px(8.))
                .rounded(RADIUS_SM)
                .flex()
                .flex_col()
                .gap(px(4.))
                .cursor_pointer()
                .when(on, |d| d.bg(t.accent_soft))
                .when(!on, |d| d.hover(|d| d.bg(t.surface_hover)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon("database", 14., t.text_muted))
                        .child(d.name.clone()),
                )
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .font_family(FONT_MONO)
                        .text_color(t.text_muted)
                        .truncate()
                        .child(d.mount.clone()),
                )
                .child(
                    div()
                        .h(px(3.))
                        .w_full()
                        .rounded(px(2.))
                        .bg(t.line_strong)
                        .child(
                            div()
                                .h_full()
                                .rounded(px(2.))
                                .bg(t.primary)
                                .w(gpui_kit::relative(used.clamp(0.02, 1.))),
                        ),
                )
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_muted)
                        .child(crate::trf!(
                            "{} free of {}",
                            crate::format::size(d.free),
                            crate::format::size(d.total)
                        )),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.browse_disk(i, cx)))
                .test_support(),
        );
    }
    // Breadcrumb: the disk, then each folder under it.
    let disk = n.disks.get(b.disk);
    let mut crumbs = div().flex().items_center().gap(px(4.)).min_w_0().flex_1();
    let mut steps: Vec<(String, String)> = vec![];
    match disk {
        Some(d) if b.path.len() >= d.mount.len() => {
            steps.push((d.name.clone(), d.mount.clone()));
            let mut at = d.mount.clone();
            for part in b.path[d.mount.len()..]
                .split(['/', '\\'])
                .filter(|p| !p.is_empty())
            {
                at = join(&at, part, win);
                steps.push((part.to_owned(), at.clone()));
            }
        }
        _ => steps.push((b.path.clone(), b.path.clone())),
    }
    let last = steps.len() - 1;
    for (i, (label, path)) in steps.into_iter().enumerate() {
        if i > 0 {
            crumbs = crumbs.child(icon("chevronR", 12., t.text_faint));
        }
        let here = i == last;
        crumbs = crumbs.child(
            div()
                .id(SharedString::from(format!("data-crumb-{i}")))
                .flex()
                .items_center()
                .gap(px(6.))
                .when(i == 0, |d| d.child(icon("home", 14., t.text_muted)))
                .when(here, |d| d.font_weight(W_MEDIUM))
                .when(!here, |d| {
                    d.text_color(t.text_muted)
                        .cursor_pointer()
                        .hover(|d| d.text_color(t.text))
                })
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    // The folder itself, nothing picked in it.
                    if let Some(b) = this.browse() {
                        b.picked = None;
                    }
                    this.browse_to(path.clone(), cx)
                }))
                .test_support(),
        );
    }
    let head = div().flex().items_center().gap(px(8.)).child(crumbs).child(
        button("data-new-folder", t, BtnKind::Default, false)
            .child(icon("plus", 14., t.text))
            .child(tr("New folder"))
            .on_click(cx.listener(|this, _, window, cx| this.browse_name(None, window, cx)))
            .test_support(),
    );
    // Folders.
    let mut list = div()
        .id("data-folders")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(4.))
        .flex()
        .flex_col()
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_MD);
    let naming_row = |input: &Entity<InputState>, id: &'static str| {
        div()
            .id(id)
            .h(px(34.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(RADIUS_SM)
            .bg(t.surface_hover)
            .child(icon("folder", 14., t.accent_text))
            .child(div().flex_1().child(Input::new(input).id("data-name")))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(tr("Enter to create")),
            )
            .test_support()
    };
    match &b.folders {
        None => {
            list = list.child(
                div()
                    .p(px(8.))
                    .text_color(t.text_muted)
                    .child(tr("Reading the folders…")),
            )
        }
        Some(items) => {
            if items.is_empty() && b.naming.is_none() {
                list = list.child(
                    div()
                        .p(px(8.))
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(tr("No folder here")),
                );
            }
            for (i, (name, empty)) in items.iter().enumerate() {
                if let Some((Some(old), input)) = &b.naming
                    && old == name
                {
                    list = list.child(naming_row(input, "data-renaming"));
                    continue;
                }
                let full = join(&b.path, name, win);
                let made = *empty && b.made.contains(&full);
                let picked = b.picked.as_deref() == Some(name.as_str());
                let (pick, open, menu_name) = (name.clone(), full.clone(), name.clone());
                let menu = (b.menu.as_deref() == Some(name.as_str())).then(|| {
                    let (rename, remove) = (name.clone(), name.clone());
                    popup_below_left(
                        // Audit of 09/12 (point 26): it drops in as the other menus.
                        crate::ui::drop_in(
                            menu_box(t)
                                .relative()
                                .min_w(px(160.))
                                .child(
                                    menu_item("data-rename", t, Some("pen"), "Rename", false)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.browse_name(Some(rename.clone()), window, cx)
                                        }))
                                        .test_support(),
                                )
                                .child(
                                    menu_item("data-delete", t, Some("trash"), "Delete", true)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.browse_remove(remove.clone(), cx)
                                        }))
                                        .test_support(),
                                ),
                        ),
                        px(34.),
                    )
                });
                list = list.child(
                    div()
                        .id(SharedString::from(format!("data-folder-{i}")))
                        .relative()
                        .h(px(34.))
                        .flex_none()
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .when(picked, |d| d.bg(t.accent_soft))
                        .when(!picked, |d| d.hover(|d| d.bg(t.surface_hover)))
                        .child(icon("folder", 14., t.text_muted))
                        .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                        .when(*empty, |d| {
                            d.child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(t.text_faint)
                                    .child(tr("empty")),
                            )
                        })
                        .when(!*empty, |d| d.child(icon("chevronR", 12., t.text_faint)))
                        .when(made, |d| {
                            d.tooltip(tip(tr("Made here: right-click to rename or delete")))
                                .on_mouse_down(
                                    gpui_kit::MouseButton::Right,
                                    cx.listener(move |this, _, _, cx| {
                                        if let Some(b) = this.browse() {
                                            b.menu = Some(menu_name.clone());
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        })
                        .on_click(cx.listener(move |this, ev: &gpui_kit::ClickEvent, _, cx| {
                            if ev.click_count() >= 2 {
                                this.browse_to(open.clone(), cx);
                            } else if let Some(b) = this.browse() {
                                b.menu = None;
                                b.picked = Some(pick.clone());
                                cx.notify();
                            }
                        }))
                        .children(menu)
                        .test_support(),
                );
            }
        }
    }
    if let Some((None, input)) = &b.naming {
        list = list.child(naming_row(input, "data-naming"));
    }
    let chosen = match &b.picked {
        Some(p) => join(&b.path, p, win),
        None => b.path.clone(),
    };
    // A disk's top is never taken whole: a folder in it is.
    let at_top = b.picked.is_none() && n.disks.iter().any(|d| d.mount == b.path);
    let card = div()
        .w(px(860.))
        .h(px(560.))
        .flex()
        .flex_col()
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_LG)
        .shadow_lg()
        .child(
            div()
                .px(px(20.))
                .py(px(16.))
                .flex()
                .items_center()
                .gap(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(icon("database", 16., t.text))
                .child(
                    div()
                        .text_size(TEXT_LG)
                        .font_weight(W_MEDIUM)
                        .child(tr("Where its data goes")),
                )
                .child(div().text_size(TEXT_SM).text_color(t.text_muted).child(who))
                .child(div().flex_1())
                .child(hint(
                    "data-place-hint",
                    t,
                    "Folders only: the machine's files are never shown or changed. Right-click an empty folder made here: Rename, Delete.",
                )),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(disks)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .p(px(16.))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(head)
                        .child(list)
                        .when_some(b.error.clone(), |d, e| {
                            d.child(
                                div()
                                    .id("data-error")
                                    .text_size(TEXT_SM)
                                    .text_color(t.danger_text)
                                    .child(crate::i18n::tr_dynamic(&e))
                                    .test_support(),
                            )
                        }),
                ),
        )
        .child(
            div()
                .px(px(20.))
                .py(px(14.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_t_1()
                .border_color(t.line)
                .child(
                    div()
                        .id("data-chosen")
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(FONT_MONO)
                        .text_color(t.text_muted)
                        .child(chosen)
                        .test_support(),
                )
                .child(
                    button("data-cancel", t, BtnKind::Default, false)
                        .child(tr("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(b) = this.browse() {
                                b.naming = None;
                                b.menu = None;
                                b.shown = false;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .child(
                    button("data-use", t, BtnKind::Primary, at_top)
                        .child(tr("Use this folder"))
                        .when(at_top, |d| d.tooltip(tip(tr("Choose or make a folder on this disk"))))
                        .when(!at_top, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| this.browse_use(cx)))
                        })
                        .test_support(),
                ),
        );
    Some(
        scrim(t)
            .child(
                div()
                    .id("data-dialog")
                    .occlude()
                    .track_focus(&b.focus)
                    .on_key_down(
                        cx.listener(|this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                            if ev.keystroke.key == "escape" {
                                let naming = this.browse().is_some_and(|b| b.naming.is_some());
                                this.browse_close(cx);
                                if naming && let Some(f) = this.browse().map(|b| b.focus.clone()) {
                                    window.focus(&f, cx);
                                }
                                cx.stop_propagation();
                            }
                        }),
                    )
                    .child(card)
                    .test_support(),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_of_both_kinds() {
        assert_eq!(join("/share/A", "x", false), "/share/A/x");
        assert_eq!(join("/", "x", false), "/x");
        assert_eq!(join(r"D:\", "x", true), r"D:\x");
        assert_eq!(
            parent("/share/A/Cleis", false),
            Some(("/share/A".into(), "Cleis".into()))
        );
        assert_eq!(parent("/x", false), Some(("/".into(), "x".into())));
        assert_eq!(
            parent(r"D:\Cleis", true),
            Some((r"D:\".into(), "Cleis".into()))
        );
        let d = fake_disks();
        assert_eq!(disk_of(&d, "/share/CACHEDEV2_DATA/x"), Some(1));
        assert_eq!(disk_of(&d, "/share/CACHEDEV1_DATAX"), None);
    }
}
