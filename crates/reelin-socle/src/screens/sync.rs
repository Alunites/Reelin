//! Settings › Sync & backups (screen 23, with the backups list of screen 13).

use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::sync::{Provider, backups};
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, deferred, div, px};

const KEEP: [u32; 3] = [10, 30, 100];

fn tip(
    text: &'static str,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(text)).build(window, cx)
    }
}

pub(crate) fn ago(ts: i64) -> String {
    let d = cleis_core::now() - ts;
    match d {
        ..=59 => tr("just now").into(),
        60..=3599 => crate::trf!("{} min ago", d / 60),
        3600..=86_399 => crate::trf!("{} h ago", d / 3600),
        _ => crate::format::date(ts),
    }
}

fn place_row(
    id: impl Into<SharedString>,
    t: &Tokens,
    ico: &str,
    name: &str,
    sub: &str,
    action: impl IntoElement,
    first: bool,
) -> Div {
    // What the place is goes in a tooltip: no sentence under the name (27/11/2026, charter §1.5).
    row(t, first)
        .child(
            div()
                .size(px(28.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(RADIUS_MD)
                .bg(t.surface_active)
                .child(icon(ico, 16., t.text)),
        )
        .child(
            div()
                .id(id.into())
                .flex_1()
                .min_w_0()
                .child(crate::i18n::tr_owned(name))
                .tooltip(crate::ui::tip(crate::i18n::tr_owned(sub)))
                .test_support(),
        )
        .child(action)
}

/// One of a place's five "Keeps" icons (mockup 74k), dimmed when left out.
fn keep_icon(t: &Tokens, name: &str, on: bool) -> Div {
    div()
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(RADIUS_SM)
        .when(on, |d| d.bg(t.surface_active))
        .when(!on, |d| d.opacity(0.35))
        .child(icon(name, 12., if on { t.text } else { t.text_muted }))
}

/// Settings › My account › Sync & backups; each organization has its own page (D-115).
pub fn page(s: &Session, t: &Tokens, keep_open: bool, cx: &mut Context<CleisApp>) -> Div {
    let c = &s.sync;
    let head = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(32.))
        .child(crate::ui::page_heading(tr("Sync & backups")).flex_1())
        .when(c.place.is_some(), |d| {
            d.child(
                button("sync-now", t, BtnKind::Primary, false)
                    .child(icon("sync", 16., t.primary_ink))
                    .child(tr("Sync now"))
                    .on_click(cx.listener(|this, _, _, cx| this.sync_now(cx)))
                    .test_support(),
            )
        });
    let mut sync = section(t).child(
        div()
            .id("sync-title")
            .child(section_title(t, tr("Sync")))
            .tooltip(tip(
                "Your encrypted vault, kept the same on every device using these places. Your password stays on your devices.",
            )),
    );
    let ico = |p: Provider| match p {
        Provider::GitHub => "repo",
        Provider::Sftp | Provider::WebDav => "server",
        Provider::Folder => "folder",
        _ => "cloud",
    };
    let status = |busy: bool, err: &Option<String>, last: Option<i64>| match (err, last) {
        _ if busy => chip(t, Tone::Neutral, tr("Syncing…"), false),
        (Some(_), _) => chip(t, Tone::Danger, tr("Not synced"), true),
        (None, Some(ts)) => chip(t, Tone::Ok, crate::trf!("Synced {}", ago(ts)), true),
        (None, None) => chip(t, Tone::Neutral, tr("Never synced"), false),
    };
    let open = s.place_menu.clone();
    // A place that leaves something out says so (its tooltip names what).
    // Mockup 74k: what a place keeps, five icons (the vault's items always); a click opens the
    // place's menu, its ticks first.
    let partial = |key: &str, kept: &crate::sync::Kept, cx: &mut Context<CleisApp>| {
        let k = key.to_owned();
        let mut icons = div()
            .id(SharedString::from(format!("place-partial-{key}")))
            .flex()
            .items_center()
            .gap(px(3.))
            .cursor_pointer()
            .child(keep_icon(t, "lock", true))
            .tooltip(crate::ui::tip({
                let left = kept.left_names();
                if left.is_empty() {
                    tr("Keeps everything").to_owned()
                } else {
                    crate::trf!(
                        "Leaves out: {}",
                        left.iter().map(|l| tr(l)).collect::<Vec<_>>().join(", ")
                    )
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Some(s) = this.session() {
                    s.place_menu = if s.place_menu.as_deref() == Some(k.as_str()) {
                        None
                    } else {
                        Some(k.clone())
                    };
                }
                cx.notify();
            }));
        for (group, _, _) in crate::sync::KEPT_GROUPS {
            let ico = match *group {
                "contacts" => "users",
                "calendar" => "calendar",
                "pages" => "file",
                _ => "image",
            };
            icons = icons.child(keep_icon(t, ico, kept.keeps(group)));
        }
        icons.test_support()
    };
    // A place's "…" and its menu (Make main for a copy, Disconnect).
    let more = |key: String, copy: bool, cx: &mut Context<CleisApp>| {
        let shown = open.as_deref() == Some(key.as_str());
        let k = key.clone();
        let kept = if copy {
            c.copies
                .iter()
                .find(|p| p.id == key)
                .map(|p| p.kept.clone())
                .unwrap_or_default()
        } else {
            c.kept.clone()
        };
        // 01/12/2026: what the place keeps; ticked = kept. The vault's items always go.
        let mut menu = menu_box(t)
            .top(px(28.))
            .right_0()
            .w(px(220.))
            .child(
                div()
                    .px(px(8.))
                    .pt(px(4.))
                    .pb(px(2.))
                    .text_size(TEXT_XS)
                    .font_weight(W_MEDIUM)
                    .text_color(t.text_muted)
                    .child(tr("Kept here")),
            )
            .child(
                div()
                    .id(SharedString::from(format!("kept-vault-{key}")))
                    .h(px(28.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(t.text_muted)
                    // On or off: a box on the left, as every menu (D-180, D-183).
                    .child(div().opacity(0.5).child(crate::ui::tick_box(t, true)))
                    .child(icon("lock", 14., t.text_muted))
                    .child(tr("Vault items"))
                    .tooltip(tip("Always kept: items, folders and settings"))
                    .test_support(),
            );
        for (group, label, _) in crate::sync::KEPT_GROUPS {
            let on = kept.keeps(group);
            let (id, g) = (key.clone(), *group);
            menu = menu.child(
                div()
                    .id(SharedString::from(format!("kept-{group}-{key}")))
                    .h(px(28.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(RADIUS_SM)
                    .cursor_pointer()
                    .text_color(t.text)
                    .hover(|d| d.bg(t.surface_hover))
                    .child(crate::ui::tick_box(t, on))
                    .child(icon(
                        match *group {
                            "contacts" => "users",
                            "calendar" => "calendar",
                            "pages" => "file",
                            _ => "image",
                        },
                        14.,
                        t.text_muted,
                    ))
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_kept(&id, g, !on, cx)))
                    .test_support(),
            );
        }
        menu = menu.child(div().my(px(4.)).h(px(1.)).bg(t.line));
        if copy {
            let id = key.clone();
            menu = menu.child(
                menu_item(
                    SharedString::from(format!("place-main-{key}")),
                    t,
                    Some("star"),
                    tr("Make main").to_owned(),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.place_menu = None;
                    }
                    this.make_main(&id, cx)
                }))
                .test_support(),
            );
        }
        // D-208: what Cleis keeps there erased, after a question.
        let id = key.clone();
        menu = menu.child(
            menu_item(
                SharedString::from(format!("place-erase-{key}")),
                t,
                Some("trash"),
                tr("Erase Cleis data there").to_owned(),
                true,
            )
            .tooltip(tip(tr(
                "The vault's copy, its files and the key kept there; this computer's vault stays",
            )))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.place_menu = None;
                    s.place_to_erase = Some(id.clone());
                }
                this.ask_action(crate::app::ConfirmAction::ErasePlace, cx)
            }))
            .test_support(),
        );
        let id = key.clone();
        menu = menu.child(
            menu_item(
                SharedString::from(format!("place-off-{key}")),
                t,
                Some("x"),
                tr("Disconnect").to_owned(),
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.place_menu = None;
                }
                if copy {
                    this.disconnect_copy(&id, cx)
                } else {
                    this.ask_action(crate::app::ConfirmAction::DisconnectPlace, cx)
                }
            }))
            .test_support(),
        );
        div()
            .relative()
            .child(
                icon_button(
                    SharedString::from(format!("place-more-{key}")),
                    t,
                    "more",
                    true,
                )
                .tooltip(tip(if copy {
                    "What it keeps, make main, erase, disconnect"
                } else {
                    "What it keeps, erase, disconnect"
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.place_menu = if s.place_menu.as_deref() == Some(k.as_str()) {
                            None
                        } else {
                            Some(k.clone())
                        };
                    }
                    cx.notify();
                }))
                .test_support(),
            )
            .when(shown, |d| d.child(deferred(crate::ui::drop_in(menu))))
    };
    // "Add a place" and its menu (mockup 49g).
    let add = |first: bool, cx: &mut Context<CleisApp>| {
        let shown = open.as_deref() == Some("add");
        // 01/12/2026: each place says what it is; what it needs is in its tooltip.
        let item = |id: &'static str,
                    icon_name: &'static str,
                    label: &'static str,
                    tip_text: &'static str,
                    p: Provider| {
            menu_item(id, t, Some(icon_name), tr(label).to_owned(), false)
                .tooltip(tip(tip_text))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(s) = this.session() {
                        s.place_menu = None;
                    }
                    match p {
                        Provider::GoogleDrive => {
                            this.start_cloud(crate::cloud::Cloud::Google, window, cx)
                        }
                        Provider::OneDrive => {
                            this.start_cloud(crate::cloud::Cloud::Microsoft, window, cx)
                        }
                        Provider::Folder => this.choose_sync_folder(Provider::Folder, cx),
                        Provider::GitHub | Provider::Sftp | Provider::WebDav => {
                            this.open_place(p, window, cx)
                        }
                    }
                }))
                .test_support()
        };
        // Mockup 74l: the accounts already connected that can hold the vault, first.
        let mut from_accounts = vec![];
        for (n, c) in super::accounts::cards(s).into_iter().enumerate() {
            let p = match c.kind {
                super::accounts::Kind::Microsoft => cleis_core::outside::Provider::Microsoft,
                super::accounts::Kind::Google => cleis_core::outside::Provider::Google,
                _ => continue,
            };
            if !c.calendar || !c.stored.is_empty() {
                continue;
            }
            let store = if p == cleis_core::outside::Provider::Microsoft {
                "OneDrive"
            } else {
                "Google Drive"
            };
            let a = c.address.clone();
            from_accounts.push(
                menu_item(
                    SharedString::from(format!("add-acc-{n}")),
                    t,
                    Some("cloud"),
                    format!("{} · {store}", c.address),
                    false,
                )
                .tooltip(tip(tr("From your Accounts: no new sign-in")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.place_menu = None;
                    }
                    this.vault_to_account(p, &a, cx)
                }))
                .test_support(),
            );
        }
        let has_accounts = !from_accounts.is_empty();
        let menu = menu_box(t)
            .top(px(32.))
            .right_0()
            .w(px(360.))
            .children(from_accounts)
            .when(has_accounts, |d| d.child(div().h(px(1.)).my(px(4.)).bg(t.line)))
            .child(item(
                "add-gdrive",
                "cloud",
                "Google Drive",
                "Your Google account; Cleis sees only its own files",
                Provider::GoogleDrive,
            ))
            .child(item(
                "add-onedrive",
                "cloud",
                "OneDrive",
                "Your Microsoft account; Cleis sees only its own folder",
                Provider::OneDrive,
            ))
            .child(item(
                "add-webdav",
                "server",
                "NAS",
                "Synology, QNAP, Nextcloud over WebDAV: the NAS keeps the file, no Cleis server to install",
                Provider::WebDav,
            ))
            .child(item(
                "add-sftp",
                "window",
                "SFTP",
                "Any server or NAS you reach over SSH",
                Provider::Sftp,
            ))
            .child(item(
                "add-github",
                "repo",
                "GitHub",
                "A private repository of your GitHub account",
                Provider::GitHub,
            ))
            .child(item(
                "add-folder",
                "folder",
                "Folder",
                "A folder on this computer, a network share, or one kept in step by Dropbox or iCloud",
                Provider::Folder,
            ));
        div()
            .relative()
            .child(
                button("place-add", t, BtnKind::Default, true)
                    .child(icon("plus", 14., t.text))
                    .child(tr("Add a place"))
                    .tooltip(tip(if first {
                        "Where your vault is kept in step"
                    } else {
                        "Gets a copy of the main place at each sync"
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.place_menu = if s.place_menu.as_deref() == Some("add") {
                                None
                            } else {
                                Some("add".into())
                            };
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
            .when(shown, |d| d.child(deferred(crate::ui::drop_in(menu))))
    };
    match &c.place {
        Some(p) => {
            let err = c.last_error.clone().map(|e| crate::i18n::tr_dynamic(&e));
            sync = sync
                .child(place_row(
                    "sync-place",
                    t,
                    ico(c.provider),
                    c.provider.name(),
                    &c.remote
                        .as_ref()
                        .map_or_else(|| p.display().to_string(), |r| r.label()),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .id("place-main-chip")
                                .child(chip(t, Tone::Set, tr("Main"), false))
                                .tooltip(tip(
                                    "Merged with this computer at each sync; the other places hold a copy of it",
                                ))
                                .test_support(),
                        )
                        .child(partial("main", &c.kept, cx))
                        .child(status(c.busy, &c.last_error, c.last_sync))
                        .child(more("main".into(), false, cx)),
                    true,
                ))
                .when_some(err, |d, e| {
                    d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
                });
            let main_name = c.provider.name();
            for (n, cp) in c.copies.iter().enumerate() {
                let err = cp.last_error.clone().map(|e| crate::i18n::tr_dynamic(&e));
                sync = sync
                    .child(place_row(
                        format!("sync-copy-{n}"),
                        t,
                        ico(cp.provider),
                        cp.provider.name(),
                        &cp.label(),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id(SharedString::from(format!("copy-chip-{n}")))
                                    .child(chip(t, Tone::Neutral, tr("Copy@@place"), false))
                                    .tooltip(crate::ui::tip(crate::trf!(
                                        "Gets a copy of {} at each sync",
                                        main_name
                                    )))
                                    .test_support(),
                            )
                            .child(partial(&cp.id, &cp.kept, cx))
                            .child(status(cp.busy, &cp.last_error, cp.last_sync))
                            .child(more(cp.id.clone(), true, cx)),
                        false,
                    ))
                    .when_some(err, |d, e| {
                        d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
                    });
            }
            sync = sync
                .child(
                    row(t, false)
                        .child(div().flex_1().min_w_0().child(tr("Sync automatically")))
                        .child(
                            switch("sync-auto", t, c.auto)
                                .tooltip(tip(tr(
                                    "When Cleis opens, every 5 minutes and when it locks",
                                )))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(s) = this.session() {
                                        s.sync.auto = !s.sync.auto;
                                    }
                                    let p = this.path.clone();
                                    if let Some(s) = this.session() {
                                        crate::sync::save_config(&p, &s.sync);
                                    }
                                    cx.notify();
                                }))
                                .test_support(),
                        ),
                )
                .child(row(t, false).child(div().flex_1()).child(add(false, cx)));
        }
        None => {
            sync = sync.child(
                row(t, true)
                    .child(
                        div()
                            .size(px(28.))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .rounded(RADIUS_MD)
                            .bg(t.surface_active)
                            .child(icon("laptop", 16., t.text)),
                    )
                    .child(
                        div()
                            .id("sync-local")
                            .flex_1()
                            .child(tr("Local"))
                            .tooltip(tip(tr("This vault stays on this computer")))
                            .test_support(),
                    )
                    .child(add(true, cx)),
            );
        }
    }
    let device = section(t)
        .child(
            div()
                .id("device-title")
                .child(section_title(t, tr("New device")))
                .tooltip(tip(tr("What a new computer needs besides your password."))),
        )
        .child(
            row(t, true)
                .child(
                    div()
                        .id("kit-label")
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(icon("file", 16., t.text))
                        .child(tr("Emergency kit"))
                        .tooltip(tip(
                            "PDF with where your vault is and a space to write your password. Print it and keep it safe.",
                        )),
                )
                .child(
                    button("kit", t, BtnKind::Default, true)
                        .child(icon("download", 14., t.text))
                        .child(tr("Download"))
                        .on_click(cx.listener(|this, _, _, cx| this.save_emergency_kit(None, cx)))
                        .test_support(),
                ),
        );
    let mut keep_menu = menu_box(t).top(px(32.)).right_0().w(px(220.));
    for k in KEEP {
        keep_menu = keep_menu.child(
            menu_item(
                format!("keep-{k}"),
                t,
                None,
                crate::trf!("{} versions", k),
                false,
            )
            .when(c.keep == k, |d| d.text_color(t.accent_text))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.sync.keep = k;
                    s.sync_menu = false;
                }
                let p = this.path.clone();
                if let Some(s) = this.session() {
                    crate::sync::save_config(&p, &s.sync);
                }
                cx.notify();
            }))
            .test_support(),
        );
    }
    let list = backups(&s.vault.path().unwrap_or_default());
    // Mockup 49i: the 5 latest, the others under "Show N more"; each one can be deleted.
    const SHOWN: usize = 5;
    let more = list.len().saturating_sub(SHOWN);
    let mut history = div().flex().flex_col();
    // Two backups of the same minute: their seconds tell them apart (D-183).
    let stem = |f: &std::path::Path| {
        f.file_stem()
            .map(|n| n.to_string_lossy().trim_start_matches("vault-").to_owned())
            .unwrap_or_default()
    };
    let minutes: Vec<String> = list
        .iter()
        .map(|(f, _, _)| crate::format::backup_name(&stem(f)))
        .collect();
    for (i, (file, size, _)) in list
        .iter()
        .take(if s.backups_all { usize::MAX } else { SHOWN })
        .enumerate()
    {
        let f = file.clone();
        let gone = file.clone();
        let name = file
            .file_stem()
            .map(|n| n.to_string_lossy().trim_start_matches("vault-").to_owned())
            .unwrap_or_default();
        let group = SharedString::from(format!("backup-row-{i}"));
        history = history.child(
            row(t, i == 0)
                .id(group.clone())
                .group(group.clone())
                .child(div().flex_1().child({
                    let label = crate::format::backup_name(&name);
                    if minutes.iter().filter(|m| **m == label).count() > 1 {
                        crate::format::backup_name_seconds(&name)
                    } else {
                        label
                    }
                }))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(crate::format::size(*size)),
                )
                .child(
                    button(
                        SharedString::from(format!("restore-{i}")),
                        t,
                        BtnKind::Default,
                        true,
                    )
                    .child(tr("Restore"))
                    .tooltip(tip(
                        "Brings back what this backup holds; nothing newer is lost",
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| this.restore_backup(f.clone(), cx)))
                    .test_support(),
                )
                // Shown on the row's hover (mockups 49i, 50f).
                .child(
                    div()
                        .invisible()
                        .group_hover(group.clone(), |d| d.visible())
                        .child(
                            icon_button(
                                SharedString::from(format!("del-backup-{i}")),
                                t,
                                "trash",
                                true,
                            )
                            .tooltip(tip("Delete this backup"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.ask_delete_backup(gone.clone(), false, cx)
                            }))
                            .test_support(),
                        ),
                )
                .test_support(),
        );
    }
    if more > 0 {
        history = history.child(more_row(
            "backups-more",
            more,
            s.backups_all,
            t,
            cx.listener(|this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.backups_all = !s.backups_all;
                }
                cx.notify();
            }),
        ));
    }
    let backups_sec = section(t)
        .child(
            div()
                .id("backups-title")
                .child(section_title(t, tr("Backups")))
                .tooltip(tip(tr("Dated copies on this computer you can go back to."))),
        )
        .child(
            row(t, true)
                .child(div().flex_1().min_w_0().child(tr("Keep")))
                .child(
                    div()
                        .relative()
                        .child(
                            div()
                                .id("keep")
                                .child(
                                    value_box(t)
                                        .w(px(160.))
                                        .cursor_pointer()
                                        .child(
                                            div()
                                                .flex_1()
                                                .child(crate::trf!("{} versions", c.keep)),
                                        )
                                        .child(icon("chevron", 14., t.text_muted)),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(s) = this.session() {
                                        s.sync_menu = !s.sync_menu;
                                    }
                                    cx.notify();
                                }))
                                .test_support(),
                        )
                        .when(keep_open, |d| {
                            d.child(deferred(crate::ui::drop_in(keep_menu)))
                        }),
                )
                .child(
                    button("backup-now", t, BtnKind::Default, true)
                        .child(icon("upload", 14., t.text))
                        .child(tr("Back up now"))
                        .on_click(cx.listener(|this, _, _, cx| this.backup_now(cx)))
                        .test_support(),
                ),
        )
        .when(!list.is_empty(), |d| d.child(history))
        .child(super::erase::backups_row(s, t, cx));
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head)
        // Mockup 69c: Shared sync under Sync.
        .child(sync)
        .child(shared_card(s, t, cx))
        // Backups (its list of dated copies) is much taller than New device: one under the other
        // (two cards side by side keep the same height, 11/12 16:54).
        .child(device)
        .child(backups_sec)
        .child(vault_place(s, t, cx))
}

/// D-211: where the vault is on this computer; Move… takes it, its files and backups to another
/// folder at the next start (checked as D-209), then Cleis starts again.
fn vault_place(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let path = s.vault.path().unwrap_or_default();
    let shown = path.display().to_string();
    section(t)
        .child(section_title(t, tr("This computer")))
        .child(
            row(t, false)
                .child(
                    div()
                        .id("vault-path")
                        .flex_1()
                        .min_w_0()
                        .text_size(TEXT_SM)
                        .font_family(crate::theme::FONT_MONO)
                        .text_color(t.text_muted)
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(shown.clone())
                        .tooltip(crate::ui::tip(shown))
                        .test_support(),
                )
                .child(
                    button("vault-move", t, BtnKind::Default, true)
                        .child(icon("folder", 14., t.text))
                        .child(tr("Move…"))
                        .tooltip(tip(tr(
                            "The vault, its files and backups to another folder",
                        )))
                        .on_click(cx.listener(|this, _, _, cx| this.choose_vault_move(cx)))
                        .test_support(),
                ),
        )
}

impl CleisApp {
    /// D-211: the folder to move the vault to, then the question.
    pub fn choose_vault_move(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Move the vault").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.ask_vault_move(dir, cx))
                    .ok();
            }
        })
        .detach();
    }

    pub fn ask_vault_move(&mut self, dir: std::path::PathBuf, cx: &mut Context<Self>) {
        let name = self
            .path
            .file_name()
            .map(|n| n.to_owned())
            .unwrap_or_default();
        if self.path.parent() == Some(dir.as_path()) {
            self.toast(tr("The vault is already there"), cx);
            return;
        }
        if dir.join(&name).exists() {
            self.toast(
                crate::trf!("A vault is already there: {}", dir.join(&name).display()),
                cx,
            );
            return;
        }
        if let Some(s) = self.session() {
            s.vault_move_to = Some(dir.clone());
        }
        self.ask(
            crate::app::Confirm {
                title: crate::trf!("Move the vault to {}?", dir.display()).into(),
                body: tr("Cleis starts again and moves the vault, its files and backups there, checked before and after. Your sync places do not change.").into(),
                button: tr("Move and restart").into(),
                action: crate::app::ConfirmAction::MoveVault,
                alt: None,
            },
            cx,
        );
    }

    /// The move asked for the next start, then Cleis starts again (D-211).
    pub fn move_vault_and_restart(&mut self, cx: &mut Context<Self>) {
        let Some(to) = self.session().and_then(|s| s.vault_move_to.take()) else {
            return;
        };
        let mut loc = crate::folders::location();
        loc.move_to = Some(to);
        if loc.vault.is_none() && self.path != crate::folders::default_vault() {
            loc.vault = Some(self.path.clone());
        }
        if let Err(e) = crate::folders::save_location(&loc) {
            self.toast(crate::trf!("Not moved: {}", e), cx);
            return;
        }
        if self.no_shortcuts {
            // Tests and the demo: nothing starts again.
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--restarted").spawn();
        }
        cx.quit();
    }
}

/// Mockup 59g: the vaults shared with others through a place they all reach, without a server
/// (an organization in a shared folder, D-78): each with its place, its people and its state.
fn shared_card(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let shared: Vec<&crate::org::OrgSession> = s.all_orgs().filter(|o| o.m.in_folder()).collect();
    let open = s.place_menu.clone();
    let mut card = section(t).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(section_title(t, tr("Shared sync")))
            .child(hint(
                "shared-sync-info",
                t,
                "A vault shared with others through a place you all reach (a folder kept by OneDrive, Google Drive or a NAS, an SFTP server): no server. It shows in the side panels like an organization.",
            ))
            .child(div().flex_1())
            .child(
                div()
                    .relative()
                    .child(
                        button("shared-sync-join", t, BtnKind::Ghost, true)
                            .child(tr("Join"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_place_menu("shared-join", cx)
                            }))
                            .test_support(),
                    )
                    .when(open.as_deref() == Some("shared-join"), |d| {
                        d.child(deferred(crate::ui::drop_in(
                            super::shared_sync::place_menu(false, t, cx),
                        )))
                    }),
            )
            .child(
                div()
                    .relative()
                    .child(
                        button("shared-sync-new", t, BtnKind::Default, true)
                            .child(icon("plus", 13., t.text_muted))
                            .child(tr("New shared sync"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_place_menu("shared-new", cx)
                            }))
                            .test_support(),
                    )
                    .when(open.as_deref() == Some("shared-new"), |d| {
                        d.child(deferred(crate::ui::drop_in(
                            super::shared_sync::place_menu(true, t, cx),
                        )))
                    }),
            ),
    );
    if shared.is_empty() {
        card = card.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(tr("None yet")),
        );
    }
    for (i, o) in shared.iter().enumerate() {
        let place = o
            .local
            .folder
            .as_ref()
            .map(|f| f.display().to_string())
            .unwrap_or_default();
        let icon_name = if place.starts_with("sftp://") {
            "server"
        } else if super::shared_sync::at_a_place(&place) {
            "cloud"
        } else {
            "folder"
        };
        // Mockup 69c: its place, then what it shares.
        let what = super::shared_sync::summary(s, &o.m.key());
        let line = if what.is_empty() {
            place
        } else {
            format!("{place} · {what}")
        };
        let people: Vec<String> = o
            .state
            .as_ref()
            .map(|st| st.members.iter().take(5).map(|m| m.name.clone()).collect())
            .unwrap_or_default();
        let state = match (&o.error, o.local.last_ok) {
            (Some(_), _) => chip(t, Tone::Warn, tr("Not reached"), false),
            (None, Some(ts)) => chip(
                t,
                Tone::Ok,
                crate::trf!("Synced {}", crate::format::when(ts, cleis_core::now())),
                false,
            ),
            (None, None) => chip(t, Tone::Neutral, tr("Not synced yet"), false),
        };
        let key = o.m.key();
        let mut faces = div().flex().gap(px(4.)).flex_none();
        for p in &people {
            faces = faces.child(avatar(t, &crate::org::initials(p), 22.));
        }
        let menu_key = format!("shared-more-{i}");
        let shown = open.as_deref() == Some(menu_key.as_str());
        let (k1, k2) = (key.clone(), key.clone());
        let menu = menu_box(t)
            .top(px(30.))
            .right_0()
            .w(px(200.))
            .child(
                menu_item(
                    SharedString::from(format!("shared-what-{i}")),
                    t,
                    Some("folder"),
                    tr("What is shared").to_owned(),
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_shared_edit(k1.clone(), window, cx)
                }))
                .test_support(),
            )
            .child(
                menu_item(
                    SharedString::from(format!("shared-settings-{i}")),
                    t,
                    Some("settings"),
                    tr("Its settings").to_owned(),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.place_menu = None;
                    }
                    this.activate_org(&k2);
                    this.go_to_page("Server", cx);
                }))
                .test_support(),
            );
        card = card.child(
            row(t, false)
                .id(SharedString::from(format!("shared-sync-{i}")))
                .h(px(52.))
                .child(icon(icon_name, 16., t.text_muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .font_weight(W_MEDIUM)
                                .child(o.m.name.clone()),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("shared-line-{i}")))
                                .truncate()
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .child(line.clone())
                                .tooltip(crate::ui::tip(line)),
                        ),
                )
                .child(faces)
                .child(state)
                .child(
                    div()
                        .relative()
                        .child(
                            icon_button(
                                SharedString::from(format!("shared-sync-open-{i}")),
                                t,
                                "more",
                                true,
                            )
                            .tooltip(tip(tr("More")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_place_menu(&menu_key, cx)
                            }))
                            .test_support(),
                        )
                        .when(shown, |d| d.child(deferred(crate::ui::drop_in(menu)))),
                )
                .test_support(),
        );
    }
    card
}

impl CleisApp {
    /// Opens the menu `key` of Sync & backups, or closes it when it is the one open.
    pub fn toggle_place_menu(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.place_menu = if s.place_menu.as_deref() == Some(key) {
                None
            } else {
                Some(key.to_owned())
            };
        }
        cx.notify();
    }

    /// New shared sync (or Join): the organization page with a shared folder chosen.
    pub fn new_shared_sync(&mut self, create: bool, cx: &mut Context<Self>) {
        let page = if self.session().is_some_and(|s| s.org.is_some()) {
            "Add an organization"
        } else {
            "Organization"
        };
        if create && let Some(j) = self.join_form_mut() {
            j.place = super::org::OrgPlace::Folder;
            j.elsewhere = false;
        }
        self.go_to_page(page, cx);
    }
}

/// "Show N more" / "Show fewer" under a list of backups (mockups 49i, 50f).
pub fn more_row(
    id: &'static str,
    more: usize,
    all: bool,
    t: &Tokens,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    row(t, false).child(div().flex_1()).child(
        button(id, t, BtnKind::Ghost, true)
            .child(
                gpui_kit::svg()
                    .path("icons/chevron.svg")
                    .size(px(14.))
                    .flex_none()
                    .text_color(t.text_muted)
                    .when(all, |d| {
                        d.with_transformation(gpui_kit::Transformation::rotate(gpui_kit::radians(
                            std::f32::consts::PI,
                        )))
                    }),
            )
            .child(if all {
                tr("Show fewer").to_owned()
            } else {
                crate::trf!("Show {} more", more)
            })
            .on_click(on_click)
            .test_support(),
    )
}
