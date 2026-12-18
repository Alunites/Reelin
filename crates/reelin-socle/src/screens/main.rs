//! Main window: top bar with centred tabs (charter §5) and the active tab's page.

use super::unlock::logo;
use crate::app::{CleisApp, Filter, Phase, Session, Tab};
use crate::format::{money, subscription_chip};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::column::{ColumnDef, ColumnKind};
use cleis_core::totp::Totp;
use cleis_core::{Entry, EntryId};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, Window, div, px, uniform_list};

pub fn render(
    app: &mut CleisApp,
    window: &mut Window,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let t = app.tokens(cx).clone();
    app.refresh_language(window, cx);
    app.watch_toast(cx);
    app.ensure_mail_check(cx);
    app.ensure_editor(window, cx);
    app.ensure_contact_editor(window, cx);
    app.ensure_org_inputs(window, cx);
    app.ensure_sending(window, cx);
    app.ensure_billing(window, cx);
    app.ensure_addresses(cx);
    // A fill's small window draws the card (68b): its boxes are made there.
    if app.fill_popup.is_none() {
        app.ensure_part_unlock(window, cx);
    }
    app.ensure_viewer_code(window, cx);
    app.ensure_viewer_web(window, cx);
    app.ensure_inline_web(window, cx);
    app.ensure_deck(window, cx);
    app.ensure_media(window, cx);
    app.ensure_strip(window);
    app.ensure_pdf_find(window, cx);
    app.ensure_wheel_input(window, cx);
    app.ensure_health_find(window, cx);
    // Mockup 77c: Health shown, the items not asked about leaks yet are asked.
    if matches!(&app.phase, crate::app::Phase::Main(s) if s.tab == crate::app::Tab::Health) {
        app.follow_leaks(cx);
    }
    app.ensure_library(window, cx);
    app.ensure_cal_search(window, cx);
    app.ensure_detail_boxes(window, cx);
    app.ensure_other_vault(window, cx);
    let other_vault = super::other_vault::dialog(app, &t, cx);
    // Updates (D-74), read before the session is borrowed.
    let update_button = super::update::top_button(app, &t, cx);
    let update_dialog = super::update::dialog(app, &t, cx);
    // Settings: the sub-sections are gathered from here (the Updates card is one).
    if let Phase::Main(s) = &app.phase
        && s.tab == Tab::Settings
    {
        crate::ui::subs::begin(&super::settings::page_key(s));
    }
    let update_section = matches!(&app.phase, Phase::Main(s) if s.tab == Tab::Settings && super::settings::on_page(s, "Preferences"))
        .then(|| super::update::section_of(app, &t, cx));
    crate::ui::subs::pause();
    // Settings › Autofill on a Mac: whether Accessibility works (asked only there).
    let on_autofill = matches!(&app.phase, Phase::Main(s) if s.tab == Tab::Settings && s.settings_page == "Autofill");
    let ax = (
        app.ax_needed,
        on_autofill && app.ax_needed && (app.ax_allowed)(),
    );
    let dragging = cx.has_active_drag();
    // An image's edge let go anywhere: its width kept (D-158).
    if !dragging
        && matches!(&app.phase, Phase::Main(s) if s.library.files.resizing.is_some()
            || s.library.files.resizing_h.is_some())
    {
        app.end_img_resize(cx);
    }
    // A picture dragged sideways let go: its place kept (mockup 59l).
    if !dragging && matches!(&app.phase, Phase::Main(s) if s.library.files.placing.is_some()) {
        app.end_img_place(cx);
    }
    // A shape of a slide let go: its place kept (mockup 64h).
    if !dragging
        && matches!(&app.phase, Phase::Main(s)
            if s.library.files.viewer.as_ref().is_some_and(|v| v.deck.moving.is_some()))
    {
        app.end_deck_move(cx);
    }
    // The viewer's edge let go, over the window or anywhere else (07/12/2026).
    if !dragging
        && matches!(&app.phase, Phase::Main(s)
            if s.library.files.sizing.is_some() && s.library.files.sizing_moved)
    {
        app.end_viewer_resize(cx);
    }
    // A side panel's edge let go: its width kept (30/11/2026).
    if !dragging && matches!(&app.phase, Phase::Main(s) if s.panel_drag.is_some()) {
        app.end_panel_resize(cx);
    }
    if let Phase::Main(s) = &mut app.phase {
        crate::nav::track(s);
        // A card's drag ended away from any day: its preview goes.
        if !dragging {
            s.library.drop_on = None;
            s.library.block_drop = None;
            s.library.table.view_drop = None;
            s.library.files.drop_at = None;
        }
        if !dragging && s.agenda.preview_at.is_some() {
            s.agenda.preview_at = None;
            s.agenda.preview_event = None;
            s.agenda.preview_task = None;
        }
        s.ax_state = ax;
        s.win_w = f32::from(window.viewport_size().width);
        s.win_h = f32::from(window.viewport_size().height);
        crate::ui::WINDOW.with(|c| c.set((s.win_w, s.win_h)));
        // Mockup 73b: the picture under the window, read again when another was chosen.
        match s.prefs.background_image {
            Some(at) if s.background.as_ref().is_none_or(|(a, _)| *a != at) => {
                let img = s
                    .vault
                    .org_setting::<Vec<u8>>(crate::screens::settings::BACKGROUND_IMAGE)
                    .ok()
                    .flatten()
                    .map(|b| {
                        std::sync::Arc::new(gpui_kit::Image::from_bytes(
                            gpui_kit::ImageFormat::Jpeg,
                            b,
                        ))
                    });
                s.background = Some((at, img));
            }
            None => s.background = None,
            _ => {}
        }
    }
    let Phase::Main(s) = &app.phase else {
        unreachable!()
    };
    // A question takes the keyboard: Enter and Escape cancel it (mockup 34).
    if s.confirm.is_some() && !s.main_focus.is_focused(window) {
        window.focus(&s.main_focus.clone(), cx);
    }
    let tab = s.tab;
    let page: AnyElement = match tab {
        Tab::Vault => vault_page(s, &t, window, cx).into_any_element(),
        Tab::Calendar => super::agenda::page(s, &t, window, cx).into_any_element(),
        Tab::Library => super::library::page(s, &t, window, cx).into_any_element(),
        Tab::Contacts => super::contacts::page(s, &t, window, cx).into_any_element(),
        Tab::Health => super::health::page(s, &t, cx).into_any_element(),
        Tab::Billing => super::billing::page(s, &t, window, cx).into_any_element(),
        Tab::Activity => super::org::activity(s, &t, cx).into_any_element(),
        Tab::Settings => super::settings::page(
            s,
            window,
            &app.autofill,
            &app.path,
            &app.cloud_hosts,
            update_section,
            &t,
            cx,
        )
        .into_any_element(),
    };
    // Lot 70: boxes asked for by this render are made at the next one.
    if !s.billing.ui.boxes.want.borrow().is_empty() {
        cx.notify();
    }
    let toast = s.toast.clone();
    let toast_life = app.toast_life;
    div()
        .size_full()
        .flex()
        .flex_col_reverse()
        .bg(t.chrome)
        .font_family(FONT)
        // Whole-pixel line boxes (26/11/2026): a label is exactly centred in its control at any
        // scale (GPUI's default, 1.618 × 13 px, left half pixels to round).
        .line_height(px(18.))
        .text_size(TEXT_MD)
        .text_color(t.text)
        .track_focus(&s.main_focus)
        // Mockups 73b, 73g: the picture under the frame (title bar, tabs, edges), under the
        // frame's own colour at the backing's opacity.
        .children(crate::ui::backdrop("root", s, &t, t.chrome))
        .child(nav_buttons(cx))
        .on_key_down(
            cx.listener(|this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                let k = &ev.keystroke;
                // Audit U-2: Escape closes the topmost menu or dialog.
                if k.key == "escape" {
                    if this.close_top(cx) {
                        cx.stop_propagation();
                    }
                    return;
                }
                if k.key == "enter" && this.session().is_some_and(|s| s.confirm.is_some()) {
                    cx.stop_propagation();
                    this.cancel_confirm(cx);
                    return;
                }
                // Mockup 64f: Ctrl+C copies the PDF text selected, Ctrl+A selects the page.
                {
                    let m = &k.modifiers;
                    let cmd = if cfg!(target_os = "macos") {
                        m.platform
                    } else {
                        m.control
                    };
                    let in_pdf = this.session().is_some_and(|s| {
                        s.library.files.viewer.as_ref().is_some_and(|v| {
                            matches!(v.content, crate::screens::lib_files::Content::Pdf(..))
                        })
                    });
                    if in_pdf && cmd && !m.shift && !m.alt {
                        if k.key == "c" && this.pdf_copy(cx) {
                            cx.stop_propagation();
                            return;
                        }
                        if k.key == "a" {
                            cx.stop_propagation();
                            this.pdf_select_all(cx);
                            return;
                        }
                    }
                }
                // Ctrl+Z (⌘Z) on the Calendar: the last change undone (29/11/2026).
                {
                    let m = &k.modifiers;
                    let cmd = if cfg!(target_os = "macos") {
                        m.platform
                    } else {
                        m.control
                    };
                    let redo_y =
                        k.key == "y" && cmd && !m.shift && !m.alt && !cfg!(target_os = "macos");
                    if (k.key == "z" && cmd && !m.alt || redo_y)
                        && this.session().is_some_and(|s| {
                            s.tab == crate::app::Tab::Calendar
                                && s.agenda.form.is_none()
                                && s.main_focus.is_focused(window)
                        })
                        && this.agenda_undo(m.shift || redo_y, cx)
                    {
                        cx.stop_propagation();
                        return;
                    }
                    // Ctrl+Z / Ctrl+Shift+Z (Ctrl+Y) in the Vault and the Contacts (D-161),
                    // while no box has the keyboard (a box undoes its own typing).
                    if (k.key == "z" && cmd && !m.alt || redo_y)
                        && this.session().is_some_and(|s| {
                            matches!(s.tab, crate::app::Tab::Vault | crate::app::Tab::Contacts)
                                && s.main_focus.is_focused(window)
                                && s.confirm.is_none()
                        })
                        && this.records_undo(m.shift || redo_y, cx)
                    {
                        cx.stop_propagation();
                        return;
                    }
                    // Lot 70 (D-245): Ctrl+Z in the Billing tab, while no box has the keyboard.
                    if (k.key == "z" && cmd && !m.alt || redo_y)
                        && this.session().is_some_and(|s| {
                            s.tab == crate::app::Tab::Billing
                                && s.main_focus.is_focused(window)
                                && s.billing.ui.dialog.is_none()
                        })
                        && this.billing_undo(m.shift || redo_y, cx)
                    {
                        cx.stop_propagation();
                        return;
                    }
                    // Ctrl+Z / Ctrl+Shift+Z on a Library page (a block being typed in handles
                    // its own).
                    if (k.key == "z" && cmd && !m.alt || redo_y)
                        && this
                            .session()
                            .is_some_and(|s| s.tab == crate::app::Tab::Library)
                        && this.lib_undo(m.shift || redo_y, cx)
                    {
                        cx.stop_propagation();
                        return;
                    }
                }
                // "+ New ▾" open: E for an event, T for a task.
                if this
                    .session()
                    .is_some_and(|s| s.main_focus.is_focused(window))
                    && k.modifiers.number_of_modifiers() == 0
                    && this.agenda_key(k.key.as_str(), window, cx)
                {
                    cx.stop_propagation();
                    return;
                }
                // Ctrl+\ (⌘\): the tab's sidebar shown or hidden, in every tab (D-161).
                {
                    let m = &k.modifiers;
                    let cmd = if cfg!(target_os = "macos") {
                        m.platform
                    } else {
                        m.control
                    };
                    if k.key == "\\" && cmd && !m.alt && !m.shift {
                        match this.session().map(|s| s.tab) {
                            Some(crate::app::Tab::Vault) => this.toggle_sidebar("vault", cx),
                            Some(crate::app::Tab::Contacts) => this.toggle_sidebar("contacts", cx),
                            Some(crate::app::Tab::Library) => this.toggle_lib_sidebar(cx),
                            Some(crate::app::Tab::Calendar) => {
                                if this.session().is_some_and(|s| s.prefs.calendar.sidebar) {
                                    this.mark_leaving("calendar", cx);
                                }
                                this.calendar_prefs(|p| p.sidebar = !p.sidebar, cx)
                            }
                            _ => return,
                        }
                        cx.stop_propagation();
                        return;
                    }
                }
                if this
                    .session()
                    .is_some_and(|s| s.main_focus.is_focused(window))
                    && this.library_key(k, window, cx)
                {
                    cx.stop_propagation();
                    return;
                }
                // Item shortcuts (mockup 33) while no box has the keyboard.
                if this
                    .session()
                    .is_some_and(|s| s.main_focus.is_focused(window) && s.confirm.is_none())
                    && this.item_key(k, window, cx)
                {
                    cx.stop_propagation();
                    return;
                }
                // Back and forward, as in a browser: Alt+← / Alt+→, ⌘[ / ⌘] on macOS.
                let m = &k.modifiers;
                let nav = if cfg!(target_os = "macos") {
                    match (
                        m.platform && !m.alt && !m.shift && !m.control,
                        k.key.as_str(),
                    ) {
                        (true, "[") => Some(gpui_kit::NavigationDirection::Back),
                        (true, "]") => Some(gpui_kit::NavigationDirection::Forward),
                        _ => None,
                    }
                } else {
                    match (
                        m.alt && !m.control && !m.shift && !m.platform,
                        k.key.as_str(),
                    ) {
                        (true, "left") => Some(gpui_kit::NavigationDirection::Back),
                        (true, "right") => Some(gpui_kit::NavigationDirection::Forward),
                        _ => None,
                    }
                };
                if let Some(dir) = nav
                    && this.navigate(dir, cx)
                {
                    cx.stop_propagation();
                    return;
                }
                // Mockup 38: the keys chosen in Settings › Shortcuts.
                let Some(p) = this.session().map(|s| s.prefs.clone()) else {
                    return;
                };
                use super::keys::pressed;
                if pressed(k, &p.app_key("lock")) {
                    cx.stop_propagation();
                    this.lock_by(true, window, cx);
                } else if pressed(k, &p.app_key("new")) {
                    // Audit U-3: a new item or contact (as the top bar's button).
                    cx.stop_propagation();
                    match this.session().map(|s| s.tab) {
                        Some(crate::app::Tab::Vault) => this.new_entry(window, cx),
                        Some(crate::app::Tab::Contacts) => this.new_contact(window, cx),
                        // The calendar's "New" is an event (its menu offers the task).
                        Some(crate::app::Tab::Calendar) => {
                            this.open_new_on(super::agenda::FormKind::Event, None, window, cx)
                        }
                        Some(crate::app::Tab::Library) => this.library_new(window, cx),
                        _ => {}
                    }
                } else if p.search_all && pressed(k, &p.app_key("everywhere")) {
                    // Mockup 71f: one search over every tab.
                    cx.stop_propagation();
                    this.toggle_search_all(window, cx);
                } else if pressed(k, &p.app_key("search")) {
                    cx.stop_propagation();
                    // The search of the tab shown (D-161): the Contacts' and the Library's
                    // their own; elsewhere the Vault's, as before.
                    if let Some(s) = this.session() {
                        let own = match s.tab {
                            crate::app::Tab::Contacts => s.contacts_ui.search.clone(),
                            crate::app::Tab::Calendar => {
                                s.agenda.search.as_ref().map(|(st, _)| st.clone())
                            }
                            crate::app::Tab::Library => {
                                s.library.search.as_ref().map(|(st, _)| st.clone())
                            }
                            // Audit of 09/12 (bug 7): Health's box (find by password) and
                            // Activity's search, never the Vault's from there.
                            crate::app::Tab::Health => {
                                s.health.find.as_ref().map(|(st, _)| st.clone())
                            }
                            crate::app::Tab::Activity => {
                                s.org.as_ref().and_then(|o| o.ui.log_search.clone())
                            }
                            crate::app::Tab::Vault => Some(s.search.clone()),
                            _ => None,
                        };
                        let Some(search) = own else {
                            return;
                        };
                        search.update(cx, |st, cx| {
                            st.focus(window, cx);
                            st.select_all(window, cx);
                        });
                    }
                    cx.notify();
                }
            }),
        )
        // Stage first, top bar last, laid out in reverse: the top bar paints after the stage, so
        // the active tab covers the stage outline and joins it (charter §5).
        .child(
            div()
                .flex_1()
                .min_h_0()
                .mx(px(6.))
                .mb(px(6.))
                .border_1()
                .border_color(t.stage_line)
                .rounded(px(10.))
                .overflow_hidden()
                .relative()
                .flex()
                .flex_col()
                // Mockup 73g: the center over the picture when it shows there.
                .map(|d| match crate::ui::backdrop("stage", s, &t, t.bg) {
                    Some(b) => d.child(b),
                    None => d.bg(t.bg),
                })
                .child(crate::ui::tab_in(
                    format!("page-{tab:?}-{:?}", s.scope),
                    s.tab_dir,
                    div().flex_1().min_h_0().flex().flex_col().child(page),
                ))
                // Mockup 67b: the server's update, its log at the bottom.
                .children(super::sending::update_panel(s, &t, cx))
                // The stage's corners over what reaches them (08/12/2026: square corners showed
                // past the rounded frame).
                .child(crate::ui::corner_caps(10., t.chrome, t.stage_line))
                .when_some(toast, |d, msg| {
                    // Mockup 59j: in the middle of the bottom bar, gone after 4 s (it rises in
                    // and fades out, D-161); "· Ctrl+Z to undo" becomes a clickable Undo.
                    let life = toast_life;
                    let (text, undo) = match msg.rsplit_once(" · ") {
                        Some((head, tail)) if tail.contains("Ctrl+Z") => (head.to_owned(), true),
                        _ => (msg.to_string(), false),
                    };
                    d.child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(STATUSBAR_H)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(crate::ui::toast_in(
                                &msg,
                                life,
                                div().child(
                                    div()
                                        .id("toast")
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .h(px(22.))
                                        .px(px(10.))
                                        .rounded(RADIUS_SM)
                                        .bg(t.surface_raised)
                                        .border_1()
                                        .border_color(t.line_strong)
                                        .text_color(t.text)
                                        .text_size(TEXT_SM)
                                        .font_weight(W_MEDIUM)
                                        .occlude()
                                        .child(text)
                                        .when(undo, |d| {
                                            d.child(
                                                div()
                                                    .id("toast-undo")
                                                    .cursor_pointer()
                                                    .text_color(t.accent_text)
                                                    .hover(|d| d.underline())
                                                    .child(tr("Undo"))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.undo_here(cx)
                                                    }))
                                                    .test_support(),
                                            )
                                        })
                                        .test_support(),
                                ),
                            )),
                    )
                }),
        )
        .child(topbar(s, update_button, &t, window, cx))
        .when_some(s.confirm.as_ref(), |d, c| {
            d.child(crate::ui::dialog_in(
                "dlg-confirm",
                super::trash::dialog(c, &t, cx),
            ))
        })
        .when_some(s.security.dialog.as_ref(), |d, dlg| {
            d.child(crate::ui::dialog_in(
                "dlg-security",
                super::security::dialog(s, dlg, &t, cx),
            ))
        })
        .when_some(super::org::dialog(s, &t, cx), |d, dlg| {
            d.child(crate::ui::dialog_in("dlg-org", dlg))
        })
        .when_some(super::folders::dialog(s, &t, cx), |d, dlg| {
            d.child(crate::ui::dialog_in("dlg-folder", dlg))
        })
        .when_some(super::erase::dialog(s, &t, cx), |d, dlg| {
            d.child(crate::ui::dialog_in("dlg-erase", dlg))
        })
        .when_some(super::pin::setup_dialog(s, &t, window, cx), |d, dlg| {
            d.child(dlg)
        })
        .when_some(super::places::dialog(s, &t, cx), |d, dlg| {
            d.child(crate::ui::dialog_in("dlg-places", dlg))
        })
        .when_some(super::shared_sync::dialog(s, &t, cx), |d, dlg| {
            d.child(crate::ui::dialog_in("dlg-shared", dlg))
        })
        .when_some(super::shared_sync::choose_dialog(s, &t, cx), |d, dlg| {
            d.child(crate::ui::dialog_in("dlg-shared-choose", dlg))
        })
        .when_some(update_dialog, |d, dlg| d.child(dlg))
        .when_some(other_vault, |d, dlg| {
            d.child(crate::ui::dialog_in("dlg-other-vault", dlg))
        })
        .when_some(
            super::agenda::form_dialog(s, &t, window, false, cx),
            |d, dlg| d.child(dlg),
        )
        .when_some(super::outside::subscribe_dialog(s, &t, cx), |d, dlg| {
            d.child(dlg)
        })
        .when_some(super::accounts::use_for_dialog(s, &t, cx), |d, dlg| {
            d.child(crate::ui::dialog_in("dlg-use-for", dlg))
        })
        .when_some(super::search_all::dialog(s, &t, cx), |d, dlg| d.child(dlg))
        .when_some(super::ics_import::dialog(s, &t, cx), |d, dlg| {
            d.child(crate::ui::dialog_in("dlg-ics", dlg))
        })
        // Lot 70: Billing's dialogs (payment, sending, bank details…), from any tab.
        .when_some(super::billing::dialog(s, &t, cx), |d, dlg| d.child(dlg))
        .when_some(super::ctx::outside(s, cx), |d, m| d.child(m))
        .when_some(super::ctx::render(s, &t, window, cx), |d, m| d.child(m))
        // A column's edge let go anywhere (vault, contacts): its width is kept.
        .on_drop(cx.listener(|this, _: &super::dnd::ColResize, _, cx| this.end_resize(cx)))
        // Any input counts as activity (Security › Locking).
        .on_mouse_move(cx.listener(|this, _, _, _| this.touch_activity()))
        .capture_key_down(cx.listener(|this, _, _, _| this.touch_activity()))
}

fn topbar(
    s: &Session,
    update: Option<AnyElement>,
    t: &Tokens,
    window: &Window,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    use crate::app::Scope;
    // D-69: with Preferences › Vaults › "Personal vault in its own tab", the personal vault comes
    // first, then one tab per organization; otherwise a single Vault tab shows them all.
    let mut tabs: Vec<(Tab, Option<Scope>, String, String)> = vec![];
    if s.vault_tabs() {
        tabs.push((
            Tab::Vault,
            Some(Scope::Personal),
            "tab-vault-personal".into(),
            s.personal_name(),
        ));
        for (key, name) in s.org_tabs() {
            tabs.push((
                Tab::Vault,
                Some(Scope::Org(key.clone())),
                format!("tab-vault-{key}"),
                name,
            ));
        }
    } else {
        tabs.push((Tab::Vault, None, "tab-Vault".into(), tr("Vault").into()));
    }
    // 04/12/2026 (user's request): Library, then Calendar, after the vaults.
    if s.prefs.tabs.library {
        tabs.push((
            Tab::Library,
            None,
            "tab-Library".into(),
            tr("Library").into(),
        ));
    }
    if s.prefs.tabs.calendar {
        tabs.push((
            Tab::Calendar,
            None,
            "tab-Calendar".into(),
            tr("Calendar").into(),
        ));
    }
    if s.prefs.tabs.contacts {
        tabs.push((
            Tab::Contacts,
            None,
            "tab-Contacts".into(),
            tr("Contacts").into(),
        ));
    }
    // Lot 70 (D-245): between Contacts and Health, for the Billing space's members.
    if s.prefs.tabs.billing && crate::billing::space(s).is_some() {
        tabs.push((
            Tab::Billing,
            None,
            "tab-Billing".into(),
            tr("Billing").into(),
        ));
    }
    if s.prefs.tabs.health {
        tabs.push((Tab::Health, None, "tab-Health".into(), tr("Health").into()));
    }
    // Activity exists only for an organisation (D-38): a personal vault has no log.
    if s.prefs.tabs.activity && s.all_orgs().any(|o| o.can(cleis_core::org::Perm::Audit)) {
        tabs.push((
            Tab::Activity,
            None,
            "tab-Activity".into(),
            tr("Activity").into(),
        ));
    }
    // The order dragged (D-161); Settings stays last.
    if !s.prefs.tab_order.is_empty() {
        let rank = |id: &str| {
            s.prefs
                .tab_order
                .iter()
                .position(|x| x == id)
                .unwrap_or(usize::MAX)
        };
        tabs.sort_by_key(|(_, _, id, _)| rank(id));
    }
    tabs.push((
        Tab::Settings,
        None,
        "tab-Settings".into(),
        tr("Settings").into(),
    ));
    let order: Vec<String> = tabs.iter().map(|(_, _, id, _)| id.clone()).collect();
    let mut nav = div().relative().flex().items_end().h(TOPBAR_H);
    // The active tab is drawn again in a layer above the others (27/11/2026): its outline curves
    // 8 px into its neighbours, and a neighbour's hover light (its whole clickable area) passes
    // under that curve, never over it. Same boxes in both layers, so they line up exactly.
    let mut top = div()
        .absolute()
        .top_0()
        .left_0()
        .bottom_0()
        .flex()
        .items_end();
    let is_active = |tab: Tab, scope: &Option<crate::app::Scope>| {
        s.tab == tab && scope.as_ref().is_none_or(|sc| *sc == s.scope)
    };
    let active_ix = tabs
        .iter()
        .position(|(tab, scope, _, _)| is_active(*tab, scope));
    let shown_ix = active_ix.unwrap_or(0);
    let outline_at = active_ix.and_then(|i| {
        crate::ui::row_places("topbar-tabs")
            .filter(|v| v.len() == tabs.len())
            .and_then(|v| v.get(i).copied())
    });
    let clear = gpui_kit::transparent_black();
    for (ix, (tab, scope, id, label)) in tabs.into_iter().enumerate() {
        let active = is_active(tab, &scope);
        let label = crate::i18n::tr_owned(&label);
        // The page comes from the side of the tab clicked (26/11/2026).
        let dir = (ix as f32 - shown_ix as f32).signum();
        let shape = || {
            div()
                .h(px(32.))
                .px(px(16.))
                .flex()
                .items_center()
                .font_weight(W_MEDIUM)
        };
        let movable = tab != Tab::Settings;
        let tid: SharedString = id.clone().into();
        let mut el = shape()
            .id(SharedString::from(id))
            .cursor_pointer()
            // The top bar moves the window except over a control (ui::title_bar).
            .no_drag()
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.tab_dir = dir;
                }
                this.open_tab(tab, scope.clone(), cx);
            }))
            // Dragged sideways, the tabs change order (D-161); let go over a tab, it goes to
            // the side of its middle where the pointer is (01/12/2026).
            .when(movable, |d| {
                let order2 = order.clone();
                let d = d.on_drop(cx.listener(
                    move |this, dt: &super::dnd::DraggedTab, window, cx| {
                        cx.stop_propagation();
                        this.drop_tab(&order2, &dt.id, f32::from(window.mouse_position().x), cx)
                    },
                ));
                let ghost_t = t.clone();
                d.on_drag(
                    super::dnd::DraggedTab {
                        id: tid.clone(),
                        label: label.clone().into(),
                    },
                    move |d, _, _, cx| {
                        let (l, tt) = (d.label.clone(), ghost_t.clone());
                        cx.new(|_| super::dnd::TabGhost(l, tt))
                    },
                )
            });
        el = if active {
            // Drawn in the layer above; here only its room and its click.
            el.h(px(33.)).mb(px(-1.)).text_color(clear)
        } else {
            // Hover (26/11/2026): the whole tab lights up under the pointer.
            let group = SharedString::from(format!("tabhover-{ix}"));
            el.relative()
                .group(group.clone())
                .text_color(t.text_muted)
                .hover(|d| d.text_color(t.text))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_t(px(8.))
                        .group_hover(group, |d| d.bg(t.surface_hover)),
                )
        };
        top = top.child(if active {
            // Its outline slides from the tab left (D-161): drawn once, under the labels.
            shape()
                .h(px(33.))
                .mb(px(-1.))
                .relative()
                .text_color(t.accent_text)
                .when(outline_at.is_none(), |d| {
                    d.children(tab_under(s, t)).child(tab_shape(t))
                })
                .child(label.clone())
        } else {
            shape().text_color(clear).child(label.clone())
        });
        nav = nav.child(el.child(label).test_support());
    }
    // The active tab's outline, from the tab left to the one shown (D-161). The tab and its
    // outline are one drawn shape (26/11/2026): no seam at 125 or 150 % scale.
    let top = match outline_at {
        Some((x, w)) => {
            let way = crate::ui::slide_track("topbar-tab", [x, w]);
            div()
                .absolute()
                .top_0()
                .left_0()
                .bottom_0()
                .flex()
                .items_end()
                .child(crate::ui::move_to(
                    "topbar-tab",
                    div()
                        .absolute()
                        .bottom(px(-1.))
                        .h(px(33.))
                        .children(tab_under(s, t))
                        .child(tab_shape(t)),
                    way,
                    |d, x, w| d.left(px(x)).w(px(w)),
                ))
                .child(top.on_children_prepainted(crate::ui::measure_row("topbar-tabs", 0)))
        }
        None => top.on_children_prepainted(crate::ui::measure_row("topbar-tabs", 0)),
    };
    // A tab dragged (01/12/2026): it goes between the two tabs around the pointer, wherever on
    // the bar it is let go; a line shows where.
    let n_tabs = order.len();
    let drop_line = s.tab_drag_x.filter(|_| cx.has_active_drag()).and_then(|x| {
        let (nav_x, b) = TAB_PLACES.with(|p| p.borrow().clone());
        let slot = tab_slot(x, &b);
        let edge = match b.get(slot) {
            Some((x0, _)) => *x0,
            None => b.last().map(|(x0, w)| x0 + w)?,
        };
        Some(edge - nav_x)
    });
    let order3 = order.clone();
    let nav = nav
        .child(top)
        .on_children_prepainted(move |bounds, _, _| {
            let nav_x = bounds.first().map_or(0., |b| f32::from(b.origin.x));
            // The movable tabs (Settings, last, stays).
            let v: Vec<(f32, f32)> = bounds
                .iter()
                .take(n_tabs.saturating_sub(1))
                .map(|b| (f32::from(b.origin.x), f32::from(b.size.width)))
                .collect();
            TAB_PLACES.with(|p| *p.borrow_mut() = (nav_x, v));
        })
        .on_drag_move::<super::dnd::DraggedTab>(cx.listener(
            |this, e: &gpui_kit::DragMoveEvent<super::dnd::DraggedTab>, _, cx| {
                let x = f32::from(e.event.position.x);
                if let Some(s) = this.session()
                    && s.tab_drag_x != Some(x)
                {
                    s.tab_drag_x = Some(x);
                    cx.notify();
                }
            },
        ))
        .on_drop(
            cx.listener(move |this, d: &super::dnd::DraggedTab, window, cx| {
                this.drop_tab(&order3, &d.id, f32::from(window.mouse_position().x), cx)
            }),
        )
        .when_some(drop_line, |d, x| {
            d.child(
                div()
                    .absolute()
                    .top(px(8.))
                    .bottom(px(4.))
                    .left(px(x - 1.))
                    .w(px(2.))
                    .rounded_full()
                    .bg(t.accent_text),
            )
        });
    let primary = match s.tab {
        Tab::Vault => Some(("new-item", "New password")),
        Tab::Contacts => Some(("new-contact", "New contact")),
        Tab::Library => Some(("lib-new", "New page")),
        Tab::Billing if crate::billing::space(s).is_some() => match s.billing.ui.view {
            super::billing::View::Quotes | super::billing::View::Quote(_) => {
                Some(("bill-new-quote", "New quote"))
            }
            super::billing::View::Invoices => Some(("bill-new-invoice-top", "New invoice")),
            super::billing::View::Purchases => Some(("bill-new-purchase", "New purchase")),
            super::billing::View::Rates => None,
            _ => Some(("bill-new-project", "New project")),
        },
        _ => None,
    };
    // The padlock beside the app's icon, at the left (30/11/2026). Opening with nothing (D-76):
    // drawn open (27/11/2026).
    let lock_button = icon_button(
        "lock",
        t,
        if s.opening == crate::opening::Mode::Nothing {
            "unlock"
        } else {
            "lock"
        },
        false,
    )
    .no_drag()
    .tooltip({
        let k = super::ctx::keys(&s.prefs.app_key("lock"));
        let text: SharedString = crate::trf!("Lock ({})", k).into();
        move |window, cx| gpui_kit::component::tooltip::Tooltip::new(text.clone()).build(window, cx)
    })
    .on_click(cx.listener(|this, _, window, cx| this.lock_by(true, window, cx)))
    .test_support();
    // The top bar is the window's title bar (charter §5: the frame is the top bar): it moves the
    // window and carries the system's window buttons (Windows, Linux) or leaves room for the
    // traffic lights (macOS).
    let bar = div()
        .flex_1()
        .h_full()
        .flex()
        .items_end()
        // Small screens (30/11/2026): the name gives way first (cut), never the window's buttons.
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .h(TOPBAR_H)
                .flex()
                .items_center()
                .gap(px(8.))
                .child(logo(t, 22.))
                .child(lock_button)
                .child(
                    div()
                        .min_w_0()
                        .h(CONTROL_MD)
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .font_weight(W_MEDIUM)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        // 04/12/2026: as the picture at the top right: the organization shown
                        // (its vault, Library or contacts), else you.
                        .child(div().id("top-name").child(top_name(s)).test_support()),
                ),
        )
        .child(nav)
        .child(
            div()
                .flex_1()
                .h(TOPBAR_H)
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.))
                // Mac: no window buttons on this side (they are at the left), so the last button
                // keeps a margin from the window's edge (28/11/2026).
                .when(cfg!(target_os = "macos"), |d| d.pr(px(12.)))
                .children(update)
                .child(sync_status(s, t, cx))
                // The calendar's notifications (D-137): in Cleis only.
                // D-179: also for a yearly renewal coming, with the Calendar tab hidden.
                .children(super::search_all::icon_in_bar(s, t, cx))
                .when(
                    s.prefs.tabs.calendar || super::agenda_org::renewal_due(s),
                    |d| d.child(super::agenda_org::bell(s, t, cx)),
                )
                .child(super::profile::top_right(s, t, cx))
                .when(s.tab == Tab::Calendar, |d| {
                    d.child(super::agenda::new_button(s, t, cx))
                })
                .when_some(primary, |d, (id, label)| {
                    // A small window: "+" alone, its name in a tooltip.
                    let short = s.win_w < 1280.;
                    let name = crate::i18n::tr_owned(label);
                    d.child(
                        button(id, t, BtnKind::Primary, false)
                            .no_drag()
                            .child(icon("plus", 16., t.primary_ink))
                            .when(!short, |b| b.child(name.clone()))
                            .when(short, |b| b.tooltip(tip(name.clone())))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if id == "new-item" {
                                    this.new_entry(window, cx);
                                } else if id == "lib-new" {
                                    this.library_new(window, cx);
                                } else if id.starts_with("bill-") {
                                    this.bill_primary(id, window, cx);
                                } else {
                                    this.new_contact(window, cx);
                                }
                            }))
                            .test_support(),
                    )
                }),
        );
    title_bar(t, window, bar)
}

/// Top bar: where the vault lives and whether it is in step (mockup: "Synced"). Also drawn by
/// Reelin in its own title bar.
pub fn sync_status(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let (dot, label, tip_text): (gpui_kit::Hsla, String, String) = match &s.org {
        // Mockup 37d: the dot alone; its tooltip names the connection ("Local", not "On this
        // computer"), or the place the personal vault syncs with.
        None => (
            t.success_text,
            String::new(),
            match (&s.sync.place, &s.sync.remote) {
                (Some(_), Some(r)) => format!("{} · {}", s.sync.provider.name(), r.label()),
                (Some(p), None) => format!("{} · {}", s.sync.provider.name(), p.display()),
                _ => tr("Local").into(),
            },
        ),
        Some(o) if o.busy && o.local.last_ok.is_none() => (
            t.text_faint,
            String::new(),
            crate::trf!("Reaching {}", o.m.address),
        ),
        Some(o) if o.error.is_some() || o.offline_locked => (
            t.warning_text,
            String::new(),
            crate::trf!(
                "{} not reached{}",
                o.m.address,
                o.error
                    .as_ref()
                    .map(|e| format!(": {}", crate::i18n::tr_dynamic(e)))
                    .unwrap_or_default()
            ),
        ),
        Some(o) => (
            t.success_text,
            String::new(),
            o.local.last_ok.map_or(String::new(), |ts| {
                crate::trf!(
                    "Synced with {} · {}",
                    o.m.address,
                    crate::format::when(ts, cleis_core::now())
                )
            }),
        ),
    };
    let tip_text: SharedString = tip_text.into();
    div()
        .id("sync-status")
        .no_drag()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .cursor_pointer()
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(tip_text.clone()).build(window, cx)
        })
        // A target large enough to point at, the dot in its middle.
        .child(
            div()
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(px(6.)).rounded_full().bg(dot)),
        )
        .when(!label.is_empty(), |d| d.child(label))
        .when(s.org.is_some(), |d| {
            d.on_click(cx.listener(|this, _, _, cx| this.org_sync(None, cx)))
        })
}

/// A row of a list with folder lines (mockups 48a, 48d): a folder's line, with its item count,
/// or one of its items.
#[derive(Clone)]
pub enum ListRow<T> {
    Folder(cleis_core::SpaceId, usize),
    Entry(T),
    /// D-123 (mockups 53c, 53d): items of the same name in a folder, on one line; its key
    /// (`<space>/<folded name>`), its items, open.
    Group(String, Vec<T>, bool),
    /// An item of an open group, under its line.
    Child(T),
}

/// The vault list's rows: `s.visible`, with a line before each folder when the list shows them
/// (the items are already grouped by `refilter`).
pub fn vault_rows(s: &Session) -> Vec<ListRow<usize>> {
    let rows = grouped_rows(s);
    if !s.folder_lines() {
        return rows;
    }
    let space = |r: &ListRow<usize>| match r {
        ListRow::Entry(ix) | ListRow::Child(ix) => Some(s.entries[s.visible[*ix]].space),
        ListRow::Group(_, m, _) => m.first().map(|ix| s.entries[s.visible[*ix]].space),
        ListRow::Folder(..) => None,
    };
    let mut out = Vec::with_capacity(rows.len() + 8);
    let mut current = None;
    let mut folded = false;
    for (k, r) in rows.iter().enumerate() {
        let sp = space(r);
        if let Some(f) = sp.filter(|_| !matches!(r, ListRow::Child(_)) && current != sp) {
            // The count: the folder's lines, a group counting once.
            let n = rows[k..]
                .iter()
                .filter(|r| !matches!(r, ListRow::Child(_)))
                .take_while(|r| space(r) == sp)
                .count();
            out.push(ListRow::Folder(f, n));
            current = sp;
            // A folder's line folds its items under it (D-161).
            folded = s.prefs.folded_sections.contains(&line_key(f));
        }
        if !folded {
            out.push(r.clone());
        }
    }
    out
}

/// The group key of an item: its space and its name, case and accents aside (D-123).
pub fn group_key(e: &Entry) -> String {
    format!("{}/{}", e.space, cleis_core::text::fold(e.name.trim()))
}

/// `s.visible` as list lines, items of the same name in a folder grouped (D-123) unless
/// Preferences › Appearance says otherwise, in cards or in "My order". A group is open when
/// left open, while searching, or when one of its items is selected.
fn grouped_rows(s: &Session) -> Vec<ListRow<usize>> {
    let on = s.prefs.group_names
        && !s.vault_cards
        && !s.customize
        && s.prefs.sort_by != cleis_core::settings::SortBy::Manual;
    if !on {
        return (0..s.visible.len()).map(ListRow::Entry).collect();
    }
    let keys: Vec<String> = s
        .visible
        .iter()
        .map(|i| group_key(&s.entries[*i]))
        .collect();
    let mut members: std::collections::HashMap<&str, Vec<usize>> = Default::default();
    for (ix, k) in keys.iter().enumerate() {
        members.entry(k.as_str()).or_default().push(ix);
    }
    let searching = !s.query.trim().is_empty();
    let mut out = Vec::with_capacity(s.visible.len());
    for (ix, k) in keys.iter().enumerate() {
        let m = &members[k.as_str()];
        if m.len() < 2 {
            out.push(ListRow::Entry(ix));
            continue;
        }
        if m[0] != ix {
            continue;
        }
        let open = s.prefs.open_groups.contains(k)
            || searching
            || m.iter()
                .any(|j| s.selected == Some(s.entries[s.visible[*j]].id));
        out.push(ListRow::Group(k.clone(), m.clone(), open));
        if open {
            out.extend(m.iter().map(|j| ListRow::Child(*j)));
        }
    }
    out
}

/// A folder's line (mockups 48a, 49b): the folder's name, then at the right the vault's name
/// when the list holds several vaults and the count, on a lighter background than the items.
/// Right-click: the folder's menu.
/// The key of a list's folder line in `Preferences::folded_sections` (D-161).
pub fn line_key(space: cleis_core::SpaceId) -> String {
    format!("fl-{space}")
}

#[allow(clippy::too_many_arguments)]
pub fn folder_line(
    space: cleis_core::SpaceId,
    vault: &str,
    name: &str,
    n: usize,
    menu: bool,
    folded: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::AnyElement {
    let g: SharedString = format!("fline-g-{space}").into();
    div()
        .id(SharedString::from(format!("fline-{space}")))
        .group(g.clone())
        .w_full()
        .h(ROW_H)
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(12.))
        .bg(t.surface_raised)
        .border_b_1()
        .border_color(t.line)
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .cursor_pointer()
        // A click folds or unfolds the folder's items (D-161); the arrow shows on hover.
        .child(
            div()
                .flex_none()
                .ml(px(-6.))
                .when(!folded, |d| {
                    d.invisible().group_hover(g.clone(), |d| d.visible())
                })
                .child(icon(
                    if folded { "chevronR" } else { "chevron" },
                    12.,
                    t.text_muted,
                )),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            let k = line_key(space);
            let k2 = k.clone();
            this.update_prefs(
                |p| {
                    if !p.folded_sections.remove(&k2) {
                        p.folded_sections.insert(k2);
                    }
                },
                cx,
            );
            let mut close = (false, false);
            if let Some(s) = this.session() {
                s.refilter();
                // 13/12/2026 (user's request): the folder folded takes away the item or the
                // contact open from it, its panel closed.
                if s.prefs.folded_sections.contains(&k) {
                    close.0 = s
                        .selected
                        .and_then(|id| s.entries.iter().find(|e| e.id == id))
                        .is_some_and(|e| e.space == space);
                    close.1 = s
                        .selected_contact
                        .and_then(|id| s.contacts.iter().find(|c| c.id == id))
                        .is_some_and(|c| c.space == space);
                }
            }
            if close.0 {
                this.deselect(cx);
            }
            if close.1 {
                this.deselect_contact(cx);
            }
        }))
        .child(div().text_color(t.text).child(name.to_owned()))
        .child(div().flex_1())
        // Mockup 49b: the vault at the right, next to the count, when the list mixes vaults.
        .when(!vault.is_empty(), |d| {
            d.child(
                div()
                    .mr(px(8.))
                    .text_color(t.text_muted)
                    .child(vault.to_owned()),
            )
        })
        .child(div().text_color(t.text_faint).child(n.to_string()))
        .when(menu, |d| {
            d.on_mouse_down(
                gpui_kit::MouseButton::Right,
                super::ctx::on_right(super::ctx::CtxTarget::Space(space), cx),
            )
        })
        .test_support()
        .into_any_element()
}

/// Width of each built-in column, as in mockup 01.
fn col_width(c: &ColumnDef) -> Option<f32> {
    match c.id.0.as_str() {
        "name" => Some(190.),
        "username" | "notes" => None,
        "password" => Some(116.),
        "totp" => Some(100.),
        "subscription" => Some(120.),
        "price" => Some(128.),
        "licenses" => Some(72.),
        "yearly_cost" => Some(100.),
        "website" => Some(160.),
        "renewal" => Some(110.),
        "recovery" => Some(120.),
        _ => Some(140.),
    }
}

fn is_num(c: &ColumnDef) -> bool {
    matches!(
        c.kind,
        ColumnKind::Price { .. } | ColumnKind::Number { .. } | ColumnKind::Formula { .. }
    )
}

/// Width of a vault column: dragged, kept, or as in mockup 01; in customize mode the name also
/// holds the handle and the cross.
fn vault_width(s: &Session, c: &ColumnDef) -> Option<f32> {
    // D-183: wide enough for its heading in the language shown (« Renouvellement »).
    let w = super::dnd::width(
        s,
        c,
        col_width(c).map(|w| w.max(crate::ui::heading_fit(&c.name))),
    );
    if s.customize && c.id.0 == "name" {
        w.map(|w| w + 48.)
    } else {
        w
    }
}

/// A cell of column `c`, `w` wide (or sharing the rest of the row when `None`).
fn cell_box(c: &ColumnDef, w: Option<f32>) -> Div {
    let d = div()
        .h_full()
        .px(px(12.))
        .flex()
        .items_center()
        .overflow_hidden()
        .whitespace_nowrap();
    let d = col_sized(d, w);
    // An amount is never cut (D-183: « 2,50 € » for 12,50 €): its column keeps its width.
    if is_num(c) {
        d.justify_end().min_w(px(num_min(w)))
    } else if keeps_width(c) {
        d.min_w(px(num_min(w)))
    } else {
        d
    }
}

/// Columns never narrowed (D-183): amounts and the 2FA code, unreadable when cut; dates too
/// (audit of 09/12, point 13: « Jan 23, 2… » with the inspector open).
fn keeps_width(c: &ColumnDef) -> bool {
    is_num(c) || c.id.0 == "totp" || matches!(c.kind, cleis_core::column::ColumnKind::Date)
}

/// The narrowest an amount's column gets: its whole width.
fn num_min(w: Option<f32>) -> f32 {
    w.unwrap_or(crate::ui::COL_FLEX_BASIS)
}

fn totp_view(t: &Tokens, totp: &Totp, now: i64, big: bool) -> Div {
    let code = Totp::display(&totp.code_at(now));
    let frac = totp.remaining(now) as f32 / totp.period as f32;
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .font_family(FONT_MONO)
        .when(big, |d| d.text_size(TEXT_LG).line_height(px(20.)))
        .child(totp_ring(t, frac))
        .child(code)
}

fn faint_dash(t: &Tokens) -> Div {
    div().text_color(t.text_faint).child("—")
}

/// D-123 (mockups 53c, 53d): the line of items with the same name. Its icon turns into the
/// arrow on hover and stays the down arrow while open; the count in Username; the site when
/// they share it; the state that needs attention most, the prices added up, the next renewal.
/// A click folds or unfolds it, remembered.
#[allow(clippy::too_many_arguments)]
fn group_line(
    key: &str,
    members: &[(usize, EntryId, Entry)],
    open: bool,
    cols: &[ColumnDef],
    all_cols: &[ColumnDef],
    widths: &[Option<f32>],
    t: &Tokens,
    now: i64,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let Some((_, _, first)) = members.first() else {
        return div().into_any_element();
    };
    let today = cleis_core::entry::today_days();
    // One item standing for the group, for the columns it shares.
    let mut g = first.clone();
    let site = first.urls.first().cloned();
    g.urls = if members
        .iter()
        .all(|(_, _, e)| e.urls.first() == site.as_ref())
    {
        site.into_iter().collect()
    } else {
        vec![]
    };
    g.subscription = members
        .iter()
        .map(|(_, _, e)| e.status_on(today))
        .max_by_key(|s| s.urgency())
        .unwrap_or_default();
    g.renewal = {
        let mut d: Vec<String> = members
            .iter()
            .filter_map(|(_, _, e)| e.next_renewal_on(today))
            .collect();
        d.sort_by_key(|r| cleis_core::entry::iso_days(r));
        d.iter()
            .find(|r| cleis_core::entry::iso_days(r).is_some_and(|x| x >= today))
            .or(d.last())
            .cloned()
    };
    // The prices as their lines show them, added up in one period.
    let price_col = all_cols.iter().find(|c| c.id.0 == "price");
    // 01/12/2026: Off and Pending subscriptions are not added up.
    let shown: Vec<cleis_core::money::Money> = members
        .iter()
        .filter(|(_, _, e)| e.running_yearly_cents().is_some())
        .filter_map(|(_, _, e)| match price_col.and_then(|c| e.cell(c)) {
            Some(cleis_core::column::Value::Money(m)) => Some(m),
            _ => None,
        })
        .collect();
    let cur = shown.first().map(|m| m.currency.clone());
    g.price = cur.map(|cur| {
        let sum: i64 = shown
            .iter()
            .filter(|m| m.currency == cur)
            .map(|m| m.yearly_cents())
            .sum();
        let period = members
            .iter()
            .find_map(|(_, _, e)| e.price.as_ref().and_then(|p| p.period))
            .filter(|p| *p != cleis_core::money::Period::OneTime)
            .unwrap_or(cleis_core::money::Period::Year);
        cleis_core::money::Money::new(
            (sum as f64 / period.per_year() as f64).round() as i64,
            &cur,
            Some(period),
        )
    });
    g.licenses = None;
    g.more_plans.clear();
    let n = members.len();
    let k = key.to_owned();
    let gid = SharedString::from(format!("grp-{key}"));
    let hover_name = SharedString::from(format!("grp-h-{key}"));
    let mut row = div()
        .id(gid)
        .group(hover_name.clone())
        .w_full()
        .h(ROW_H)
        .flex()
        .border_b_1()
        .border_color(t.line)
        .cursor_pointer()
        .hover(|s| s.bg(t.surface_hover))
        .tooltip(tip(if open {
            tr("Click to fold")
        } else {
            tr("Click to unfold")
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            let k = k.clone();
            this.update_prefs(
                |p| {
                    if !p.open_groups.remove(&k) {
                        p.open_groups.insert(k);
                    }
                },
                cx,
            );
        }));
    for (c, w) in cols.iter().zip(widths) {
        let base = cell_box(c, *w);
        let cell = match c.id.0.as_str() {
            "name" => {
                let letter = first.name.chars().next().unwrap_or('?');
                let arrow = |name: &str| {
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(20.))
                        .rounded(px(5.))
                        .bg(t.surface_active)
                        .child(icon(name, 14., t.text))
                };
                let ico = if open {
                    arrow("chevron").into_any_element()
                } else {
                    div()
                        .relative()
                        .size(px(20.))
                        .flex_none()
                        .child(
                            site_icon(t, letter, 20.)
                                .group_hover(hover_name.clone(), |s| s.invisible()),
                        )
                        .child(
                            arrow("chevronR")
                                .absolute()
                                .top_0()
                                .left_0()
                                .invisible()
                                .group_hover(hover_name.clone(), |s| s.visible()),
                        )
                        .into_any_element()
                };
                base.gap(px(8.))
                    .child(ico)
                    .child(
                        div()
                            .min_w_0()
                            .font_weight(W_MEDIUM)
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(first.name.clone()),
                    )
                    .into_any_element()
            }
            "username" => base
                .child(
                    div()
                        .id(SharedString::from(format!("grp-n-{key}")))
                        .child(chip(t, Tone::Neutral, n.to_string(), false))
                        .tooltip(tip(crate::trf!("{} accounts", n)))
                        .test_support(),
                )
                .into_any_element(),
            // Every account's yearly cost, licenses and subscriptions counted.
            "yearly_cost" => {
                let mut cur = None;
                let sum: i64 = members
                    .iter()
                    // D-184: what is paid for now (not None, Off, Pending).
                    .filter_map(|(_, _, e)| e.running_yearly_cents())
                    .filter(|(_, c)| cur.get_or_insert_with(|| c.clone()) == c)
                    .map(|(v, _)| v)
                    .sum();
                match cur {
                    Some(c) => base
                        .child(crate::format::money_cents(sum, &c))
                        .into_any_element(),
                    None => base.child(faint_dash(t)).into_any_element(),
                }
            }
            "website" | "subscription" | "price" | "renewal" => {
                row_cell(&g, c, all_cols, t, now, false, *w, false, false, cx)
            }
            _ => base.into_any_element(),
        };
        row = row.child(cell);
    }
    row.test_support().into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn row_cell(
    e: &Entry,
    c: &ColumnDef,
    cols: &[ColumnDef],
    t: &Tokens,
    now: i64,
    selected: bool,
    w: Option<f32>,
    editing: bool,
    child: bool,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let id = e.id;
    let base = cell_box(c, w);
    match c.id.0.as_str() {
        // D-123 (mockup 53d): an item of an open group, under its line: a guide, then the
        // account it signs in with.
        "name" if child => {
            let label = match e.username.split_once('@') {
                Some((local, _)) if !local.is_empty() => local.to_owned(),
                _ if !e.username.is_empty() => e.username.clone(),
                _ => e.name.clone(),
            };
            base.gap(px(8.))
                .child(
                    div()
                        .flex_none()
                        .w(px(1.))
                        .h(ROW_H)
                        .ml(px(9.))
                        .mr(px(2.))
                        .bg(t.line_strong),
                )
                .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 20.))
                .child(
                    div()
                        .min_w_0()
                        .text_color(t.text_muted)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(label),
                )
                .when(e.favorite, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .child(icon("starFill", 12., t.warning_text)),
                    )
                })
                .into_any_element()
        }
        // Customize (mockup 35f): a handle, then the cross that moves the item to the trash;
        // the column grows by their width so that the name keeps its room.
        "name" => base
            .gap(px(8.))
            .when(editing, |d| {
                d.child(crate::ui::grip_pulse(format!("grip-{id}"), t, 14.))
                    .child(super::sidebar::remove_badge(
                        &format!("rm-item-{id}"),
                        t,
                        tr("Move to trash"),
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.trash_entry(id, cx);
                        }),
                    ))
            })
            .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 20.))
            .child(
                div()
                    .id(SharedString::from(format!("rname-{id}")))
                    .min_w_0()
                    .font_weight(W_MEDIUM)
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(e.name.clone())
                    // A name cut short shows whole on hover.
                    .when(e.name.chars().count() > 18, |d| {
                        d.tooltip(tip(e.name.clone()))
                    }),
            )
            // Favorites: a full star after the name, as in Contacts (0.2.4).
            .when(e.favorite, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("rfav-{id}")))
                        .flex_none()
                        .child(icon("starFill", 12., t.warning_text))
                        .tooltip(tip(tr("Favorite")))
                        .test_support(),
                )
            })
            .into_any_element(),
        "username" => {
            let u = e.username.clone();
            base.text_color(t.text_muted)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(e.username.clone()),
                )
                .child(
                    cell_button(format!("cu-{id}"), t, "copy")
                        .tooltip(|window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tr("Copy username"))
                                .build(window, cx)
                        })
                        .when(!selected, |d| {
                            d.invisible().group_hover("row", |s| s.visible())
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.copy_of(id, u.clone(), "Username", cx);
                        }))
                        .test_support(),
                )
                .into_any_element()
        }
        // D-113 (mockup 50b): signed in with another account, its label in the password's place.
        "password" if e.sign_in.is_some() => {
            let l = e
                .sign_in
                .clone()
                .unwrap_or_else(|| cleis_core::SignIn::new("", ""));
            let tip_text: SharedString =
                crate::trf!("No password: signed in with {}", l.label).into();
            base.child(
                div()
                    .id(SharedString::from(format!("sign-{id}")))
                    .child(sign_in_chip(t, &l))
                    .tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tip_text.clone())
                            .build(window, cx)
                    })
                    .test_support(),
            )
            .into_any_element()
        }
        "password" => {
            let p = e.password.clone();
            base.child(
                div()
                    .flex_1()
                    .text_color(t.text_muted)
                    .child(if e.password.is_empty() {
                        ""
                    } else {
                        "••••••"
                    }),
            )
            .child(
                cell_button(format!("cp-{id}"), t, "copy")
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tr("Copy password"))
                            .build(window, cx)
                    })
                    .when(!selected, |d| {
                        d.invisible().group_hover("row", |s| s.visible())
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.copy_of(id, p.clone(), "Password", cx);
                    })),
            )
            .into_any_element()
        }
        // D-102 (mockup 47f): unused recovery keys / all, orange at 2 or fewer.
        "recovery" => {
            let (left, all) = e.recovery_left();
            if all == 0 {
                return base.child(faint_dash(t)).into_any_element();
            }
            let text = format!("{left} / {all}");
            if left <= 2 {
                base.child(chip(t, Tone::Warn, text, false))
                    .into_any_element()
            } else {
                base.text_color(t.text_muted).child(text).into_any_element()
            }
        }
        // Mockup 46d: the site's address, and the button opening it.
        "website" => match e.urls.first() {
            Some(u) => {
                let url = u.clone();
                let shown = u
                    .split_once("://")
                    .map_or(u.as_str(), |(_, rest)| rest)
                    .trim_end_matches('/')
                    .to_owned();
                let tip_text: SharedString = crate::trf!("Open {}", shown).into();
                base.text_color(t.text_muted)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(shown),
                    )
                    .child(
                        cell_button(format!("ow-{id}"), t, "external")
                            .tooltip(move |window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(tip_text.clone())
                                    .build(window, cx)
                            })
                            .when(!selected, |d| {
                                d.invisible().group_hover("row", |s| s.visible())
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.open_site(&url, cx);
                            }))
                            .test_support(),
                    )
                    .into_any_element()
            }
            None => base.child(faint_dash(t)).into_any_element(),
        },
        "totp" => match &e.totp {
            Some(totp) => base
                .child(totp_view(t, totp, now, false))
                .into_any_element(),
            None => base.child(faint_dash(t)).into_any_element(),
        },
        "subscription" => base
            .when_some(subscription_chip(t, e.status()), |d, c| d.child(c))
            .into_any_element(),
        // D-121: several subscriptions: their total in the first one's period.
        "price" => match e.cell(c).and_then(|v| match v {
            cleis_core::column::Value::Money(m) => Some(m),
            _ => None,
        }) {
            Some(m) => base
                .child(money(&m, true))
                .when_some(m.period.filter(|_| true), |d, p| {
                    d.child(
                        div()
                            .text_color(t.text_faint)
                            .child(crate::format::period_suffix(p)),
                    )
                })
                .into_any_element(),
            None => base.child(faint_dash(t)).into_any_element(),
        },
        "licenses" => base
            .child(
                e.cell(c)
                    .and_then(|v| match v {
                        cleis_core::column::Value::Number(n) => Some((n as u32).to_string()),
                        _ => None,
                    })
                    .unwrap_or_else(|| "—".into()),
            )
            .into_any_element(),
        _ => {
            if let ColumnKind::Formula { expr } = &c.kind {
                let v = e.compute(expr, cols).ok().flatten();
                return base
                    .child(
                        v.map(|n| crate::format::num(&n))
                            .unwrap_or_else(|| "—".into()),
                    )
                    .into_any_element();
            }
            let Some(v) = e.cell(c) else {
                return base.into_any_element();
            };
            if matches!(c.kind, ColumnKind::Secret) {
                return base
                    .text_color(t.text_muted)
                    .child("••••••")
                    .into_any_element();
            }
            if let (cleis_core::column::Value::Choice(id), ColumnKind::Choice { options }) =
                (&v, &c.kind)
            {
                let o = options.iter().find(|o| &o.id == id);
                let tone = match o.and_then(|o| o.tone.as_deref()) {
                    Some("ok") => Tone::Ok,
                    Some("warn") => Tone::Warn,
                    Some("danger") => Tone::Danger,
                    Some("set") => Tone::Set,
                    Some("auto") => Tone::Auto,
                    _ => Tone::Neutral,
                };
                return base
                    .child(chip(t, tone, v.display(&c.kind), false))
                    .into_any_element();
            }
            let text = match &v {
                cleis_core::column::Value::Date(d) => crate::format::iso_date(d),
                _ => v.display(&c.kind),
            };
            base.text_color(t.text_muted)
                .child(div().overflow_hidden().text_ellipsis().child(text))
                .into_any_element()
        }
    }
}

/// Table / Cards switch of the vault toolbar (mockup 01).
fn view_toggle(cards: bool, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    // The highlight slides between Table and Cards (D-161).
    crate::ui::slide_seg(
        "vault-view",
        t,
        usize::from(cards),
        [(false, "list", "Table"), (true, "columns", "Cards")]
            .map(|(c, ico, name)| {
                let on = cards == c;
                crate::ui::seg_option(SharedString::from(format!("vview-{name}")), t, on)
                    .px(px(8.))
                    .child(icon(
                        ico,
                        14.,
                        if on { t.accent_text } else { t.text_muted },
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.vault_cards = c;
                            s.refilter();
                        }
                        cx.notify();
                    }))
                    .test_support()
                    .into_any_element()
            })
            .into(),
    )
}

/// The mouse's side buttons go to the view before or after (27/11/2026), wherever the pointer
/// is: listened to for the whole window, not through an element's hitbox (the top bar and the
/// menus occlude what is under them).
fn nav_buttons(cx: &mut Context<CleisApp>) -> impl IntoElement {
    let app = cx.entity().downgrade();
    gpui_kit::canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            window.on_mouse_event(move |ev: &gpui_kit::MouseDownEvent, phase, _, cx| {
                if phase != gpui_kit::DispatchPhase::Bubble {
                    return;
                }
                if let gpui_kit::MouseButton::Navigate(dir) = ev.button {
                    let _ = app.update(cx, |this, cx| this.navigate(dir, cx));
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Cards view of the vault: one card per listed item.
fn vault_cards(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let mut grid = div().flex().flex_wrap().gap(px(12.)).p(px(12.));
    for i in &s.visible {
        let e = &s.entries[*i];
        let id = e.id;
        let selected = s.selected == Some(id) || s.picked.contains(&id);
        let aimed = s.aimed(super::ctx::CtxTarget::Entry(id));
        grid = grid.child(
            div()
                .id(SharedString::from(format!("vcard-{id}")))
                .relative()
                .when(aimed, |d| d.child(super::ctx::aim_ring(t, RADIUS_LG)))
                .w(px(240.))
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .bg(t.surface_raised)
                .border_1()
                .border_color(if selected { t.primary } else { t.line })
                .rounded(RADIUS_LG)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    super::ctx::on_right(super::ctx::CtxTarget::Entry(id), cx),
                )
                .on_click(
                    cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                        cx.stop_propagation();
                        // Ctrl+click, Shift+click: several picked (D-161).
                        let m = ev.modifiers();
                        let cmd = if cfg!(target_os = "macos") {
                            m.platform
                        } else {
                            m.control
                        };
                        if cmd || m.shift {
                            this.pick_entry(id, m.shift, cx);
                            return;
                        }
                        if let Some(s) = this.session() {
                            s.picked.clear();
                        }
                        // 28/11/2026: a click on the item already open closes it.
                        if ev.click_count() == 1
                            && this.session().is_some_and(|s| s.selected == Some(id))
                        {
                            this.deselect(cx);
                            return;
                        }
                        if let Some(s) = this.session() {
                            s.selected = Some(id);
                            s.reveal = false;
                            let f = s.main_focus.clone();
                            window.focus(&f, cx);
                        }
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 24.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_weight(W_MEDIUM)
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(e.name.clone()),
                        )
                        .when(e.favorite, |d| {
                            d.child(icon("starFill", 12., t.warning_text))
                        }),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(e.username.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .when_some(subscription_chip(t, e.status()), |d, c| d.child(c))
                        .child(div().flex_1())
                        .when_some(e.price.as_ref(), |d, m| d.child(money(m, true))),
                )
                .test_support(),
        );
    }
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(crate::scroll::area(
            "vault-cards",
            &s.scrolls,
            div()
                .id("vault-cards")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .on_click(cx.listener(|this, _, _, cx| this.deselect(cx)))
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    super::ctx::on_right(super::ctx::CtxTarget::ListVoid, cx),
                )
                .child(grid),
            t,
            cx,
        ))
}

/// Filter menu of the vault toolbar (screen 01b): subscription states and 2FA, with counts.
fn filter_menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    use cleis_core::Subscription as Sub;
    let f = &s.vault_filter;
    let check = |on: bool| {
        div()
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(RADIUS_SM)
            .border_1()
            .border_color(if on { t.primary } else { t.line_strong })
            .when(on, |d| {
                d.bg(t.primary).child(icon("check", 12., t.primary_ink))
            })
    };
    let count = |pred: &dyn Fn(&Entry) -> bool| s.entries.iter().filter(|e| pred(e)).count();
    let head = |label: &str| {
        div()
            .px(px(8.))
            .pt(px(6.))
            .pb(px(2.))
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(crate::i18n::tr_owned(label))
    };
    let opt = |id: String, label: &str, on: bool, n: usize| {
        menu_item(id, t, None, label.to_owned(), false)
            .child(div().flex_1())
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_faint)
                    .child(n.to_string()),
            )
            .child(div().absolute().left(px(8.)).child(check(on)))
            .pl(px(32.))
            .relative()
    };
    let mut m = menu_box(t)
        .top(px(36.))
        .left_0()
        .w(px(240.))
        .child(head("Show"));
    // Mockup 49a: favorites and items with recovery keys, first.
    for (key, label, on, n) in [
        ("fav", "Favorites", f.favorites, count(&|e| e.favorite)),
        (
            "recovery",
            "With recovery keys",
            f.recovery,
            count(&|e| !e.recovery.is_empty()),
        ),
    ] {
        m = m.child(
            opt(format!("vf-{key}"), label, on, n)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        let f = &mut s.vault_filter;
                        if key == "fav" {
                            f.favorites = !f.favorites;
                        } else {
                            f.recovery = !f.recovery;
                        }
                        s.refilter();
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    m = m
        .child(div().h(px(1.)).my(px(4.)).bg(t.line))
        .child(head("Subscription"));
    for (sub, label) in [
        (Sub::Active, "Active"),
        (Sub::RenewSoon, "Renew soon"),
        (Sub::Pending, "Pending"),
        (Sub::Free, "Free"),
        (Sub::Off, "Off"),
    ] {
        let on = f.subs.contains(&sub);
        m = m.child(
            opt(
                format!("vf-{}", sub.id()),
                label,
                on,
                count(&|e| e.status() == sub),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    if !s.vault_filter.subs.remove(&sub) {
                        s.vault_filter.subs.insert(sub);
                    }
                    s.refilter();
                }
                cx.notify();
            }))
            .test_support(),
        );
    }
    m = m
        .child(div().h(px(1.)).my(px(4.)).bg(t.line))
        .child(head("2FA"));
    for (want, label) in [(true, "With a 2FA code"), (false, "Without")] {
        let on = f.two_fa == Some(want);
        m = m.child(
            opt(
                format!("vf-2fa-{want}"),
                label,
                on,
                count(&|e| e.totp.is_some() == want),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.vault_filter.two_fa = if on { None } else { Some(want) };
                    s.refilter();
                }
                cx.notify();
            }))
            .test_support(),
        );
    }
    m.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
        menu_item("vf-clear", t, Some("x"), tr("Clear filters"), false)
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.vault_filter = Default::default();
                    s.filter_menu = false;
                    s.refilter();
                }
                cx.notify();
            }))
            .test_support(),
    )
}

/// Customize mode (mockup 35f): in place of the toolbar, a low banner and Done.
fn edit_bar(t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    div()
        .h(px(36.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .bg(t.accent_soft)
        .border_t_1()
        .border_color(t.line)
        .child(
            div()
                .id("edit-bar-info")
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .child(icon("grip", 16., t.accent_text))
                .tooltip(tip(tr(
                    "Drag the handles to reorder; the cross moves to the trash",
                ))),
        )
        .child(div().flex_1())
        .child(
            button("customize-done", t, BtnKind::Primary, true)
                .child(tr("Done"))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_customize(cx)))
                .test_support(),
        )
}

fn vault_page(s: &Session, t: &Tokens, window: &mut Window, cx: &mut Context<CleisApp>) -> Div {
    let cols: Vec<ColumnDef> =
        cleis_core::column::visible_columns(&s.columns, cleis_core::column::Table::Vault, None)
            .into_iter()
            .cloned()
            .collect();
    let mut head = div()
        .w_full()
        .h(px(30.))
        .flex_none()
        .flex()
        .border_b_1()
        .border_color(t.line)
        .bg(t.bg)
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_muted);
    // The column the list is sorted by carries the arrow; a click on a heading sorts by it, a
    // second one reverses (03/12/2026).
    let sorted = super::ctx::sorted_vault(&s.prefs);
    let ncols = cols.len();
    for (ci, c) in cols.iter().enumerate() {
        let arrow = sorted
            .as_ref()
            .filter(|x| x.column == c.id.0)
            .map(|x| if x.desc { "↓" } else { "↑" });
        let col_id = c.id.0.clone();
        head = head.child(
            cell_box(c, vault_width(s, c))
                .id(SharedString::from(format!("head-{}", c.id.0)))
                .relative()
                .cursor_pointer()
                .hover(|d| d.text_color(t.text))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sort_by_column(cleis_core::column::Table::Vault, &col_id, cx)
                }))
                .on_drag_move(super::dnd::on_resize_move(c.table, &c.id, cx))
                .when_some(arrow, |d, a| {
                    d.text_color(t.text)
                        .child(format!("{} {a}", crate::i18n::tr_owned(&c.name)))
                })
                .when(arrow.is_none(), |d| d.child(crate::i18n::tr_owned(&c.name)))
                .child(super::dnd::col_grip(c.table, &c.id, ci + 1 < ncols, t, cx))
                .test_support(),
        );
    }
    // D-183: past the columns' minimums, the table scrolls sideways.
    let min_w = crate::ui::table_min(
        cols.iter()
            .filter(|c| !keeps_width(c))
            .map(|c| vault_width(s, c)),
        12. + cols
            .iter()
            .filter(|c| keeps_width(c))
            .map(|c| num_min(vault_width(s, c)))
            .sum::<f32>(),
    );
    let count = s.visible.len();
    let lines = vault_rows(s);
    let nrows = lines.len();
    let total: i64 = s
        .visible
        .iter()
        .filter_map(|i| {
            s.entries[*i]
                .running_yearly_cents()
                // Yearly total in the currency of the preferences (others are not converted);
                // every subscription of an item (D-121).
                .filter(|(_, cur)| *cur == s.prefs.currency)
                .map(|(c, _)| c)
        })
        .sum();
    let list = uniform_list(
        "entries",
        nrows,
        cx.processor(
            move |this: &mut CleisApp, range: std::ops::Range<usize>, _window, cx| {
                let t = this.tokens(cx).clone();
                let now = cleis_core::now();
                let Phase::Main(s) = &this.phase else {
                    return vec![];
                };
                let cols: Vec<ColumnDef> = cleis_core::column::visible_columns(
                    &s.columns,
                    cleis_core::column::Table::Vault,
                    None,
                )
                .into_iter()
                .cloned()
                .collect();
                let all_cols = s.columns.clone();
                let lines = vault_rows(s);
                // Mockup 49c: the vault's name only when the list holds more than one vault.
                let with_vault = s.mixes_vaults(s.visible.iter().map(|i| s.entries[*i].space));
                let item = |ix: &usize| {
                    s.visible
                        .get(*ix)
                        .map(|i| (*ix, s.entries[*i].id, s.entries[*i].clone()))
                };
                let rows: Vec<ListRow<(usize, EntryId, Entry)>> = range
                    .filter_map(|r| match lines.get(r)? {
                        ListRow::Folder(sp, n) => Some(ListRow::Folder(*sp, *n)),
                        ListRow::Entry(ix) => item(ix).map(ListRow::Entry),
                        ListRow::Child(ix) => item(ix).map(ListRow::Child),
                        ListRow::Group(k, m, open) => Some(ListRow::Group(
                            k.clone(),
                            m.iter().filter_map(item).collect(),
                            *open,
                        )),
                    })
                    .collect();
                let sel = s.selected;
                let aimed_at = s.ctx.as_ref().and_then(|m| match m.target {
                    super::ctx::CtxTarget::Entry(id) => Some(id),
                    _ => None,
                });
                let widths: Vec<Option<f32>> = cols.iter().map(|c| vault_width(s, c)).collect();
                let editing = s.customize;
                // Items take each other's place in "My order", or while customizing.
                let reorder = editing || s.prefs.sort_by == cleis_core::settings::SortBy::Manual;
                rows.into_iter()
                    .map(|row| {
                        let (child, (ix, id, e)) = match row {
                            ListRow::Folder(sp, n) => {
                                let (vault, name) = s.folder_label(sp, with_vault);
                                let folded = s.prefs.folded_sections.contains(&line_key(sp));
                                return folder_line(sp, &vault, &name, n, true, folded, &t, cx);
                            }
                            ListRow::Group(k, m, open) => {
                                return group_line(
                                    &k, &m, open, &cols, &all_cols, &widths, &t, now, cx,
                                );
                            }
                            ListRow::Entry(x) => (false, x),
                            ListRow::Child(x) => (true, x),
                        };
                        let selected = sel == Some(id) || s.picked.contains(&id);
                        let dragged = super::dnd::DraggedEntry {
                            id,
                            name: e.name.clone().into(),
                            ix,
                            more: if s.picked.contains(&id) {
                                s.picked.iter().copied().collect()
                            } else {
                                vec![]
                            },
                        };
                        let line = t.primary;
                        let mut row = div()
                            .id(SharedString::from(format!("row-{id}")))
                            .on_drag(dragged, super::dnd::entry_ghost)
                            .when(reorder, |d| {
                                d.drag_over::<super::dnd::DraggedEntry>(move |d, from, _, _| {
                                    super::dnd::drop_line(d, from.ix, ix, line)
                                })
                                .on_drop(cx.listener(
                                    move |this, d: &super::dnd::DraggedEntry, _, cx| {
                                        // Several items are moved onto a folder, not reordered.
                                        if d.more.len() <= 1 {
                                            this.reorder_entry(d.id, id, cx)
                                        }
                                    },
                                ))
                            })
                            .group("row")
                            .w_full()
                            .h(ROW_H)
                            .flex()
                            .border_b_1()
                            .border_color(t.line)
                            .cursor_pointer()
                            .when(selected, |d| d.bg(t.selection))
                            .when(!selected, |d| d.hover(|s| s.bg(t.surface_hover)))
                            .on_mouse_down(
                                gpui_kit::MouseButton::Right,
                                super::ctx::on_right(super::ctx::CtxTarget::Entry(id), cx),
                            )
                            .on_click(cx.listener(
                                move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                                    // The list below must not take it as a click in the void.
                                    cx.stop_propagation();
                                    // Ctrl+click, Shift+click: several picked (D-161).
                                    let m = ev.modifiers();
                                    let cmd = if cfg!(target_os = "macos") {
                                        m.platform
                                    } else {
                                        m.control
                                    };
                                    if cmd || m.shift {
                                        this.pick_entry(id, m.shift, cx);
                                        return;
                                    }
                                    if let Some(s) = this.session() {
                                        s.picked.clear();
                                    }
                                    // 28/11/2026: a click on the item already open closes it.
                                    if ev.click_count() == 1
                                        && this.session().is_some_and(|s| s.selected == Some(id))
                                    {
                                        this.deselect(cx);
                                        return;
                                    }
                                    if let Some(s) = this.session() {
                                        s.selected = Some(id);
                                        s.reveal = false;
                                        let f = s.main_focus.clone();
                                        window.focus(&f, cx);
                                    }
                                    cx.notify();
                                },
                            ));
                        for (c, w) in cols.iter().zip(&widths) {
                            row = row.child(row_cell(
                                &e, c, &all_cols, &t, now, selected, *w, editing, child, cx,
                            ));
                        }
                        if aimed_at == Some(id) {
                            row = row.relative().child(super::ctx::aim_ring(&t, RADIUS_SM));
                        }
                        row.test_support().into_any_element()
                    })
                    .collect()
            },
        ),
    )
    .track_scroll(&s.scrolls.list)
    .flex_1();
    let center = div()
        .flex_1()
        .min_w_0()
        .relative()
        .flex()
        .flex_col()
        .map(|d| {
            d.child(
                div()
                    .h(px(44.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .border_b_1()
                    .border_color(t.line)
                    .child(sidebar_toggle("vault-sidebar", "vault", t, cx))
                    .child(
                        div()
                            .w(px(280.))
                            .child(search_box(&s.search, "search", t, cx)),
                    )
                    .child(
                        div()
                            .relative()
                            .child(
                                button("filter", t, BtnKind::Ghost, false)
                                    .when(s.filter_menu || s.vault_filter.count() > 0, |d| {
                                        d.bg(t.surface_active)
                                    })
                                    .child(icon("filter", 16., t.text_muted))
                                    .child(match s.vault_filter.count() {
                                        0 => tr("Filter").to_owned(),
                                        n => crate::trf!("Filter · {}", n),
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(s) = this.session() {
                                            s.filter_menu = !s.filter_menu;
                                            s.columns_menu = None;
                                        }
                                        cx.notify();
                                    }))
                                    .test_support(),
                            )
                            .when(s.filter_menu, |d| {
                                d.child(gpui_kit::deferred(crate::ui::drop_in(filter_menu(
                                    s, t, cx,
                                ))))
                            }),
                    )
                    .child(
                        div()
                            .relative()
                            .child(
                                button("columns", t, BtnKind::Ghost, false)
                                    .when(s.columns_menu.is_some(), |d| d.bg(t.surface_hover))
                                    .child(icon("columns", 16., t.text_muted))
                                    .child(tr("Columns"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_columns_menu(
                                            cleis_core::column::Table::Vault,
                                            cx,
                                        )
                                    }))
                                    .test_support(),
                            )
                            .when_some(
                                s.columns_menu
                                    .as_ref()
                                    .filter(|m| m.table == cleis_core::column::Table::Vault),
                                |d, m| {
                                    d.child(gpui_kit::deferred(crate::ui::drop_in(
                                        super::columns::menu(s, m, t, cx),
                                    )))
                                },
                            ),
                    )
                    .child(div().flex_1())
                    .child(view_toggle(s.vault_cards, t, cx)),
            )
        })
        .when(!s.vault_cards, |d| {
            let table = div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(head)
                .child(
                    // A click below the rows lets go of the item and closes the panel on the right.
                    div()
                        .id("entries-void")
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .on_click(cx.listener(|this, _, _, cx| this.deselect(cx)))
                        .on_mouse_down(
                            gpui_kit::MouseButton::Right,
                            super::ctx::on_right(super::ctx::CtxTarget::ListVoid, cx),
                        )
                        // Another folder or section: its items come in (26/11/2026).
                        .child(crate::ui::page_in(
                            format!("rows-{:?}-{:?}", s.filter, s.scope),
                            crate::scroll::list_area(&s.scrolls, list, t, cx),
                        ))
                        .test_support(),
                );
            d.child(crate::ui::table_x(
                "vault-x",
                s.scrolls.handle("vault-x"),
                min_w,
                t,
                table,
            ))
        })
        .when(s.vault_cards, |d| {
            d.child(crate::ui::page_in(
                format!("cards-{:?}-{:?}", s.filter, s.scope),
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(vault_cards(s, t, cx)),
            ))
        })
        .child(
            div()
                .h(ROW_H)
                .flex_none()
                .flex()
                .items_center()
                .px(px(12.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(div().flex_1().min_w_0().child(crate::trf!(
                    "{} item{}",
                    count,
                    if count == 1 { "" } else { "s" }
                )))
                .child({
                    // 28/11/2026: a click shows the total per month, another per year.
                    let monthly = s.prefs.total_monthly;
                    let shown = if monthly {
                        (total as f64 / 12.).round() as i64
                    } else {
                        total
                    };
                    div()
                        .id("total-cost")
                        .flex()
                        .items_baseline()
                        .gap(px(3.))
                        .cursor_pointer()
                        .tooltip(tip(if monthly {
                            "Total per month · click for the year"
                        } else {
                            "Total per year · click for the month"
                        }))
                        .child(
                            div()
                                .font_weight(W_MEDIUM)
                                .text_color(t.text)
                                .child(crate::format::money_cents(shown, &s.prefs.currency)),
                        )
                        .child(div().text_color(t.text_faint).child(if monthly {
                            tr(" /mo")
                        } else {
                            tr(" /yr")
                        }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_prefs(|p| p.total_monthly = !p.total_monthly, cx)
                        }))
                        .test_support()
                }),
        )
        // D-184: Customize's bar at the bottom, as the Library's bar of rows picked.
        .when(s.customize, |d| {
            d.child(crate::ui::unfold(
                "customize-bar",
                div().child(edit_bar(t, cx)),
            ))
        })
        // Several items picked: what can be done to all of them (D-161), in the pill of every
        // tab, over the list (mockup 71b).
        .when(!s.customize && s.picked.len() > 1, |d| {
            d.child(picked_bar(
                s,
                "vpick",
                s.picked.len(),
                s.picked
                    .iter()
                    .all(|id| s.entries.iter().any(|e| e.id == *id && e.favorite)),
                false,
                t,
                cx,
            ))
        });
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                // Both side windows follow their inner edge, as in the other tabs (D-161).
                .when(!s.prefs.hidden_sidebars.contains("vault"), |d| {
                    d.child(crate::ui::side_in(
                        "vault-side-in",
                        false,
                        crate::ui::resizable(
                            div()
                                .id("vault-side-wrap")
                                .flex_none()
                                .h_full()
                                .child(super::sidebar::render(s, t, cx)),
                            crate::ui::PanelDrag {
                                key: "vault-side",
                                right: false,
                                min: 180.,
                                max: 400.,
                            },
                            t,
                            cx,
                        ),
                    ))
                })
                // Hidden: it slides out first (01/12/2026).
                .when_some(
                    crate::ui::leaving(s, "vault")
                        .filter(|_| s.prefs.hidden_sidebars.contains("vault")),
                    |d, since| {
                        let w = f32::from(crate::ui::panel_width(s, "vault-side", SIDEBAR_W));
                        d.child(crate::ui::side_out(
                            "vault-side",
                            since,
                            false,
                            w,
                            super::sidebar::render(s, t, cx),
                        ))
                    },
                )
                .when(s.filter == Filter::Trash, |d| {
                    d.child(super::trash::page(s, t, cx))
                })
                .when(s.filter != Filter::Trash, |d| {
                    // D-79: an organization whose PIN is asked shows the PIN, not its items.
                    // Mockup 63b: My vault locked shows its card the same way.
                    if s.vault_card_shown() {
                        return d.child(super::parts::card(s, "My vault", t, window, cx));
                    }
                    match super::org::pin_shown(s) {
                        Some(o) => d.child(super::org::pin_card(o, t, window, cx)),
                        None => d
                            .child(center)
                            .when_some(s.selected_entry().cloned(), |d, e| {
                                d.child(crate::ui::resizable(
                                    div().id("vault-inspector").flex_none().h_full().child(
                                        crate::ui::panel_in(
                                            format!("insp-{}", e.id),
                                            super::inspector::render(s, &e, t, cx),
                                        ),
                                    ),
                                    crate::ui::PanelDrag {
                                        key: "vault-inspector",
                                        right: true,
                                        min: 260.,
                                        max: 560.,
                                    },
                                    t,
                                    cx,
                                ))
                            })
                            // Closed: it slides out first (01/12/2026).
                            .when_some(
                                crate::ui::leaving(s, "vault-inspector")
                                    .filter(|_| s.selected.is_none())
                                    .and_then(|since| {
                                        let id = s.leaving_entry?;
                                        Some((
                                            since,
                                            s.entries.iter().find(|e| e.id == id)?.clone(),
                                        ))
                                    }),
                                |d, (since, e)| {
                                    let w = f32::from(crate::ui::panel_width(
                                        s,
                                        "vault-inspector",
                                        INSPECTOR_W,
                                    ));
                                    d.child(crate::ui::side_out(
                                        "vault-inspector",
                                        since,
                                        true,
                                        w,
                                        super::inspector::render(s, &e, t, cx),
                                    ))
                                },
                            ),
                    }
                }),
        )
        .child(statusbar(s, t))
}

thread_local! {
    /// The top bar's left edge and its movable tabs (left edge, width), in the window, at the
    /// last frame: where a dragged tab goes.
    static TAB_PLACES: std::cell::RefCell<(f32, Vec<(f32, f32)>)> = Default::default();
}

/// Where a tab let go at `x` goes: before the first tab whose middle is right of it.
fn tab_slot(x: f32, tabs: &[(f32, f32)]) -> usize {
    tabs.iter()
        .position(|(x0, w)| x <= x0 + w / 2.)
        .unwrap_or(tabs.len())
}

/// Mockup 73g: the picture under the active tab when it shows in the center, so the tab and
/// the page it opens look the same (its rounded top left out: GPUI clips in rectangles).
fn tab_under(s: &Session, t: &Tokens) -> Vec<Div> {
    let clear = gpui_kit::transparent_black();
    if t.bg.a >= 1. {
        return vec![];
    }
    let mut out = vec![];
    if let Some(b) = crate::ui::backdrop("tab-body", s, t, clear) {
        out.push(
            div()
                .absolute()
                .top(px(8.))
                .bottom_0()
                .left_0()
                .right_0()
                .child(b),
        );
    }
    if let Some(b) = crate::ui::backdrop("tab-top", s, t, clear) {
        out.push(
            div()
                .absolute()
                .top_0()
                .h(px(8.))
                .left(px(8.))
                .right(px(8.))
                .child(b),
        );
    }
    out
}

/// The active tab (charter §5, like an index divider): its fill flares into the stage with two
/// concave 8 px corners, and one outline runs from the stage's top line, up the tab, over its
/// rounded top and back down. Drawn as two paths over the tab's box widened by 8 px each side.
fn tab_shape(t: &Tokens) -> impl IntoElement {
    let (fill, line) = (t.bg, t.stage_line);
    gpui_kit::canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            use gpui_kit::{PathBuilder, point};
            let r = 8.;
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            // The stage's top line is the box's last pixel row: the outline meets it there.
            let base = y0 + h - 0.5;
            let (l, rt) = (x0 + r + 0.5, x0 + w - r - 0.5);
            let top = y0 + 0.5;
            let p = |x: f32, y: f32| point(px(x), px(y));
            let outline = |mut pb: PathBuilder| {
                pb.move_to(p(x0, base));
                pb.curve_to(p(l, base - r), p(l, base));
                pb.line_to(p(l, top + r));
                pb.curve_to(p(l + r, top), p(l, top));
                pb.line_to(p(rt - r, top));
                pb.curve_to(p(rt, top + r), p(rt, top));
                pb.line_to(p(rt, base - r));
                pb.curve_to(p(x0 + w, base), p(rt, base));
                pb
            };
            // 10/12/2026: the fill runs 2 px past the stage's top line, so no row of it shows
            // under the tab at 125 or 150 % (the line's pixels round below the box).
            let mut area = outline(PathBuilder::fill());
            area.line_to(p(x0 + w, y0 + h + 2.));
            area.line_to(p(x0, y0 + h + 2.));
            area.close();
            if let Ok(path) = area.build() {
                window.paint_path(path, fill);
            }
            if let Ok(path) = outline(PathBuilder::stroke(px(1.))).build() {
                window.paint_path(path, line);
            }
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .left(px(-8.))
    .right(px(-8.))
}

fn statusbar(s: &Session, t: &Tokens) -> Div {
    let crumb = s
        .selected_entry()
        .map(|e| {
            let sp = s
                .spaces
                .iter()
                .find(|sp| sp.id == e.space)
                .map(|sp| crate::i18n::space(&sp.name))
                .unwrap_or_default();
            format!("{sp} › {}", e.name)
        })
        .unwrap_or_default();
    // Standard spaces keep a copy of their key for the admins (D-21); everything else is
    // end-to-end.
    // Audit L-14: nothing selected, nothing claimed.
    let mode = s
        .selected_entry()
        .and_then(|e| s.spaces.iter().find(|sp| sp.id == e.space))
        .map(|sp| sp.mode == cleis_store::EncryptionMode::Standard);
    div()
        .h(STATUSBAR_H)
        .flex_none()
        .flex()
        .items_center()
        .gap(px(16.))
        .px(px(12.))
        .border_t_1()
        .border_color(t.line)
        .bg(t.surface)
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .child(div().flex_1().child(crumb))
        .when_some(mode, |d, standard| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(icon("shield", 14., t.text_muted))
                    .child(tr(if standard {
                        "Standard encryption"
                    } else {
                        "End-to-end encryption"
                    })),
            )
        })
        .child(tr("Saved"))
}

impl CleisApp {
    /// The Undo of a message (mockup 59j): Ctrl+Z of the tab shown.
    pub fn undo_here(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.session().map(|s| s.tab) else {
            return;
        };
        match tab {
            Tab::Calendar => {
                self.agenda_undo(false, cx);
            }
            Tab::Vault | Tab::Contacts => {
                self.records_undo(false, cx);
            }
            Tab::Library => {
                self.lib_undo(false, cx);
            }
            _ => {}
        }
        cx.notify();
    }
}

impl CleisApp {
    /// Shows a tab; a vault tab also sets what the vault shows and the organization shown.
    pub fn open_tab(&mut self, tab: Tab, scope: Option<crate::app::Scope>, cx: &mut Context<Self>) {
        use crate::app::Scope;
        self.flush_edits(cx);
        // Passwords shown in Health are masked again once it is left.
        if let Some(s) = self.session()
            && tab != Tab::Health
        {
            s.health.revealed.clear();
            s.health.reveal_all = false;
        }
        if let Some(Scope::Org(k)) = &scope {
            self.activate_org(k);
        }
        if tab == Tab::Activity
            && let Some(s) = self.session()
            && !s
                .org
                .as_ref()
                .is_some_and(|o| o.can(cleis_core::org::Perm::Audit))
            && let Some(k) = s
                .orgs_idle
                .iter()
                .find(|o| o.can(cleis_core::org::Perm::Audit))
                .map(|o| o.m.key())
        {
            self.activate_org(&k);
        }
        if tab == Tab::Calendar {
            // Its layers From Cleis read the Library's tables.
            self.load_library();
            self.agenda_opened(cx);
        }
        if tab == Tab::Library
            || tab == Tab::Settings
            || tab == Tab::Contacts
            || tab == Tab::Billing
        {
            // The Contacts show the pages that name a contact (Linked).
            self.load_library();
        }
        if let Some(s) = self.session() {
            s.tab = tab;
            s.ctx = None;
            if tab == Tab::Vault {
                let next = scope.unwrap_or(if s.vault_tabs() {
                    s.scope.clone()
                } else {
                    Scope::All
                });
                if s.scope != next {
                    s.scope = next;
                    // A folder of another vault is not shown here.
                    if let Filter::Space(sp) = s.filter
                        && !s.in_scope(sp)
                    {
                        s.filter = Filter::All;
                    }
                    s.refilter();
                }
            }
        }
        if tab == Tab::Activity {
            self.org_query_log(cx);
        }
        cx.notify();
    }

    pub fn update_entry(
        &mut self,
        id: EntryId,
        f: impl FnOnce(&mut Entry),
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        if !s.entries.iter().any(|e| e.id == id) {
            return;
        }
        s.remember_entries(&[id]);
        let Some(e) = s.entries.iter_mut().find(|e| e.id == id) else {
            return;
        };
        f(e);
        e.touch(None);
        let result = s.vault.put_entry(e);
        s.toast = Some(match result {
            Ok(()) => tr("Saved").into(),
            Err(err) => crate::trf!("Not saved: {}", err).into(),
        });
        s.refilter();
        cx.notify();
    }

    /// New item, selected, its name box focused and selected so typing replaces it.
    pub fn new_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        // In the organization shown, never the personal vault (27/11/2026).
        let Some(space) = s.target_space() else {
            s.toast = Some(tr("Your role does not allow adding here").into());
            cx.notify();
            return;
        };
        let e = Entry::new(space, "New password");
        s.remember_entries(&[e.id]);
        if s.vault.put_entry(&e).is_err() {
            return;
        }
        s.query.clear();
        s.selected = Some(e.id);
        s.entries.push(e);
        s.history_tab = false;
        s.link_contact_menu = false;
        s.refilter();
        self.ensure_editor(window, cx);
        if let Some(name) = self
            .session()
            .and_then(|s| s.editor.as_ref())
            .and_then(|ed| ed.inputs.get(&cleis_core::edit::Field::Name).cloned())
        {
            name.update(cx, |st, cx| {
                st.focus(window, cx);
                st.select_all(window, cx);
            });
        }
        cx.notify();
    }

    pub fn toggle_menu(&mut self, m: crate::editor::Menu, cx: &mut Context<Self>) {
        if let Some(s) = self.session()
            && let Some(ed) = s.editor.as_mut()
        {
            ed.menu = if ed.menu == Some(m) { None } else { Some(m) };
        }
        cx.notify();
    }

    /// Copy of an item ("Figma copy"), without its password history or links.
    /// Ctrl+Z (`redo`: Ctrl+Shift+Z) in the Vault and the Contacts (D-161): the last change of
    /// items or contacts undone, the records put back as they were. Returns whether one was.
    pub fn records_undo(&mut self, redo: bool, cx: &mut Context<Self>) -> bool {
        use crate::app::{RecordStep, Was};
        let Some(s) = self.session() else {
            return false;
        };
        // Audit of 09/12 (bug 4): the Vault undoes its items' changes, the Contacts their
        // contacts' changes; one stack for both, so a contact made in Contacts is not undone
        // by Ctrl+Z in the Vault.
        let tab = s.tab;
        let mine = move |st: &RecordStep| match (tab, st.tab) {
            (Tab::Vault | Tab::Contacts, Some(t)) => t == tab,
            (Tab::Vault, None) => !st.entries.is_empty(),
            (Tab::Contacts, None) => !st.contacts.is_empty(),
            _ => true,
        };
        let stack = if redo {
            &mut s.redo_records
        } else {
            &mut s.undo_records
        };
        let Some(at) = stack.iter().rposition(mine) else {
            return false;
        };
        let mut step = stack.remove(at);
        // Said in the message: what came back or went (one name, or how many).
        let what = match (step.entries.len(), step.contacts.len()) {
            (1, 0) => {
                let id = step.entries[0].0;
                s.entries
                    .iter()
                    .chain(s.trash.iter())
                    .find(|e| e.id == id)
                    .map(|e| e.name.clone())
                    .or_else(|| match &step.entries[0].1 {
                        Was::Live(e) | Was::Trashed(e) => Some(e.name.clone()),
                        Was::Missing => None,
                    })
            }
            (0, 1) => {
                let id = step.contacts[0].0;
                s.contacts
                    .iter()
                    .chain(s.contact_trash.iter())
                    .find(|c| c.id == id)
                    .map(|c| c.display_name())
                    .or_else(|| match &step.contacts[0].1 {
                        Was::Live(c) | Was::Trashed(c) => Some(c.display_name()),
                        Was::Missing => None,
                    })
            }
            (0, 0) => match &step.folder {
                Some(crate::app::FolderStep::Made(id))
                | Some(crate::app::FolderStep::Renamed(id, _))
                | Some(crate::app::FolderStep::Icon(id, _)) => s
                    .spaces
                    .iter()
                    .find(|x| x.id == *id)
                    .map(|x| x.name.clone()),
                Some(crate::app::FolderStep::Deleted(info, _)) => Some(info.name.clone()),
                None if step.columns.is_some() => Some(tr("columns").to_owned()),
                None => None,
            },
            (n, 0) => match &step.folder {
                Some(crate::app::FolderStep::Deleted(info, _)) => Some(info.name.clone()),
                _ => Some(crate::i18n::plural(n, "{} item", "{} items")),
            },
            (0, n) => match &step.folder {
                Some(crate::app::FolderStep::Deleted(info, _)) => Some(info.name.clone()),
                _ => Some(crate::i18n::plural(n, "{} contact", "{} contacts")),
            },
            _ => None,
        };
        // What is there now, for the other way.
        let mut back = RecordStep {
            entries: step
                .entries
                .iter()
                .map(|(id, _)| (*id, s.was_entry(*id)))
                .collect(),
            contacts: step
                .contacts
                .iter()
                .map(|(id, _)| (*id, s.was_contact(*id)))
                .collect(),
            tab: step.tab,
            ..Default::default()
        };
        s.quiet_steps = true;
        let mut failed = None;
        // Audit of 09/12 (bug 5): columns as they were saved.
        let mut save_cols = false;
        if let Some(cols) = step.columns.take() {
            back.columns = Some(std::mem::replace(&mut s.columns, cols));
            save_cols = true;
        }
        // A folder: made again (its contents back in it), deleted, renamed, its icon.
        let mut after_folder: Option<crate::app::FolderStep> = None;
        let mut reload = false;
        match step.folder.take() {
            Some(crate::app::FolderStep::Made(id)) => {
                if let Some(info) = s.spaces.iter().find(|x| x.id == id).cloned() {
                    let home = super::folders::home_of(s, &info);
                    for e in s.entries.iter().chain(s.trash.iter()) {
                        if e.space == id && !back.entries.iter().any(|(x, _)| *x == e.id) {
                            back.entries.push((e.id, s.was_entry(e.id)));
                        }
                    }
                    for c in s.contacts.iter().chain(s.contact_trash.iter()) {
                        if c.space == id && !back.contacts.iter().any(|(x, _)| *x == c.id) {
                            back.contacts.push((c.id, s.was_contact(c.id)));
                        }
                    }
                    match s.vault.delete_space(id, home) {
                        Ok(_) => {
                            back.folder = Some(crate::app::FolderStep::Deleted(info, home));
                            if s.filter == crate::app::Filter::Space(id) {
                                s.filter = crate::app::Filter::All;
                            }
                            if s.contacts_ui.filter == super::contacts::ContactFilter::Folder(id) {
                                s.contacts_ui.filter = super::contacts::ContactFilter::All;
                            }
                            reload = true;
                        }
                        Err(e) => failed = Some(e.to_string()),
                    }
                }
            }
            Some(crate::app::FolderStep::Deleted(info, _home)) => {
                match s
                    .vault
                    .create_space(&info.name, info.kind, info.mode, info.for_contacts)
                {
                    Ok(new) => {
                        if info.icon.is_some() {
                            let _ = s.vault.set_space_icon(new, info.icon.as_deref());
                        }
                        // Its contents go back in it (the folder has a new id).
                        let to_new = |sp: &mut cleis_core::SpaceId| {
                            if *sp == info.id {
                                *sp = new;
                            }
                        };
                        for (_, w) in step.entries.iter_mut() {
                            if let Was::Live(e) | Was::Trashed(e) = w {
                                to_new(&mut e.space);
                            }
                        }
                        for (_, w) in step.contacts.iter_mut() {
                            if let Was::Live(c) | Was::Trashed(c) = w {
                                to_new(&mut c.space);
                            }
                        }
                        back.folder = Some(crate::app::FolderStep::Made(new));
                        reload = true;
                    }
                    Err(e) => failed = Some(e.to_string()),
                }
            }
            Some(crate::app::FolderStep::Renamed(id, old)) => {
                if let Some(cur) = s.spaces.iter().find(|x| x.id == id).map(|x| x.name.clone()) {
                    back.folder = Some(crate::app::FolderStep::Renamed(id, cur));
                    after_folder = Some(crate::app::FolderStep::Renamed(id, old));
                }
            }
            Some(crate::app::FolderStep::Icon(id, old)) => {
                let cur = s
                    .spaces
                    .iter()
                    .find(|x| x.id == id)
                    .and_then(|x| x.icon.clone());
                back.folder = Some(crate::app::FolderStep::Icon(id, cur));
                after_folder = Some(crate::app::FolderStep::Icon(id, old));
            }
            None => {}
        }
        for (id, was) in step.entries {
            let live = s.entries.iter().position(|e| e.id == id);
            let gone = s.trash.iter().position(|e| e.id == id);
            let r = match was {
                Was::Missing => {
                    s.entries.retain(|e| e.id != id);
                    s.trash.retain(|e| e.id != id);
                    if live.is_some() || gone.is_some() {
                        s.vault.purge_entry(id).map(|_| ())
                    } else {
                        Ok(())
                    }
                }
                Was::Live(e) => {
                    let r = if gone.is_some() {
                        s.vault.restore_entry(id).map(|_| ())
                    } else {
                        Ok(())
                    }
                    .and_then(|()| s.vault.put_entry(&e));
                    s.trash.retain(|x| x.id != id);
                    match live {
                        Some(i) => s.entries[i] = e,
                        None => s.entries.push(e),
                    }
                    r
                }
                Was::Trashed(e) => {
                    let r = s
                        .vault
                        .put_entry(&e)
                        .and_then(|()| s.vault.delete_entry(id).map(|_| ()));
                    s.entries.retain(|x| x.id != id);
                    s.trash.retain(|x| x.id != id);
                    s.trash.push(e);
                    r
                }
            };
            if let Err(e) = r {
                failed = Some(e.to_string());
            }
        }
        for (id, was) in step.contacts {
            let live = s.contacts.iter().position(|c| c.id == id);
            let gone = s.contact_trash.iter().position(|c| c.id == id);
            let r = match was {
                Was::Missing => {
                    s.contacts.retain(|c| c.id != id);
                    s.contact_trash.retain(|c| c.id != id);
                    if live.is_some() || gone.is_some() {
                        s.vault.purge_contact(id).map(|_| ())
                    } else {
                        Ok(())
                    }
                }
                Was::Live(c) => {
                    let r = if gone.is_some() {
                        s.vault.restore_contact(id).map(|_| ())
                    } else {
                        Ok(())
                    }
                    .and_then(|()| s.vault.put_contact(&c));
                    s.contact_trash.retain(|x| x.id != id);
                    match live {
                        Some(i) => s.contacts[i] = c,
                        None => s.contacts.push(c),
                    }
                    r
                }
                Was::Trashed(c) => {
                    let r = s
                        .vault
                        .put_contact(&c)
                        .and_then(|()| s.vault.delete_contact(id).map(|_| ()));
                    s.contacts.retain(|x| x.id != id);
                    s.contact_trash.retain(|x| x.id != id);
                    s.contact_trash.push(c);
                    r
                }
            };
            if let Err(e) = r {
                failed = Some(e.to_string());
            }
        }
        if reload {
            let _ = crate::sync::reload(s);
            s.vault_name = None;
        }
        if redo {
            s.undo_records.push(back);
        } else {
            s.redo_records.push(back);
        }
        // The inspectors' boxes are made again from the records.
        s.editor = None;
        s.contacts_ui.editor = None;
        if s.selected
            .is_some_and(|id| !s.entries.iter().any(|e| e.id == id))
        {
            s.selected = None;
        }
        if s.selected_contact
            .is_some_and(|id| !s.contacts.iter().any(|c| c.id == id))
        {
            s.selected_contact = None;
        }
        s.refilter();
        if save_cols {
            self.save_columns(cx);
        }
        match after_folder {
            Some(crate::app::FolderStep::Renamed(id, name)) => self.rename_folder_to(id, name, cx),
            Some(crate::app::FolderStep::Icon(id, icon)) => {
                self.set_space_icon(id, icon.as_deref(), cx)
            }
            _ => {}
        }
        let Some(s) = self.session() else {
            return true;
        };
        s.quiet_steps = false;
        s.toast = Some(match (failed, what) {
            (Some(e), _) => crate::trf!("Not saved: {}", e).into(),
            (None, Some(w)) if redo => crate::trf!("Redone: {}", w).into(),
            (None, Some(w)) => crate::trf!("Undone: {}", w).into(),
            (None, None) if redo => tr("Redone").into(),
            (None, None) => tr("Undone").into(),
        });
        cx.notify();
        true
    }

    pub fn duplicate_entry(&mut self, id: EntryId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(src) = s.entries.iter().find(|e| e.id == id) else {
            return;
        };
        if !s.may(src.space, cleis_core::org::Perm::Edit) {
            s.toast = Some(tr("Your role does not allow adding here").into());
            cx.notify();
            return;
        }
        let mut e = src.clone();
        e.id = EntryId::new();
        e.name = crate::trf!("{} copy", src.name);
        e.password_history.clear();
        e.linked_apps.clear();
        let t = cleis_core::now();
        e.created = t;
        e.updated = t;
        s.remember_entries(&[e.id]);
        if let Err(err) = s.vault.put_entry(&e) {
            s.toast = Some(crate::trf!("Not saved: {}", err).into());
            return;
        }
        s.selected = Some(e.id);
        s.entries.push(e);
        s.refilter();
        cx.notify();
    }

    /// Moves an item to another space (re-sealed with that space's key by the store).
    pub fn move_entry(&mut self, id: EntryId, to: cleis_core::SpaceId, cx: &mut Context<Self>) {
        self.move_entries(vec![id], to, cx);
    }

    /// Moves items to another space in one Ctrl+Z (D-192: several picked, dragged together).
    pub fn move_entries(
        &mut self,
        ids: Vec<EntryId>,
        to: cleis_core::SpaceId,
        cx: &mut Context<Self>,
    ) {
        use cleis_core::org::Perm;
        let Some(s) = self.session() else { return };
        let org_key = |sp| s.org_of(sp).map(|o| o.m.key());
        // (item, its id there, where it was)
        let mut plan = vec![];
        let mut refusal = None;
        for id in ids {
            let Some(from) = s.entries.iter().find(|e| e.id == id).map(|e| e.space) else {
                continue;
            };
            if from == to {
                continue;
            }
            // Audit L-2: an organization's item stays in the organization; between two of its
            // spaces it is a new item there and an erasure here, so the members of the space
            // left lose it.
            if s.is_org_space(from) && org_key(from) != org_key(to) {
                refusal = Some(tr("An organization's items stay in the organization"));
            } else if !s.may(to, Perm::Edit) || !s.may(from, Perm::Delete) {
                refusal = Some(tr("Your role does not allow moving it"));
            } else {
                let there = if s.is_org_space(from) {
                    EntryId::new()
                } else {
                    id
                };
                plan.push((id, there));
            }
        }
        if plan.is_empty() {
            if let Some(why) = refusal {
                s.toast = Some(why.into());
            }
            cx.notify();
            return;
        }
        let mut touched: Vec<EntryId> = plan.iter().flat_map(|(a, b)| [*a, *b]).collect();
        touched.dedup();
        s.remember_entries(&touched);
        let (mut n, mut failed, mut last) = (0, None, None);
        for (id, there) in plan {
            let Some(i) = s.entries.iter().position(|e| e.id == id) else {
                continue;
            };
            let mut e = s.entries[i].clone();
            e.id = there;
            e.space = to;
            e.touch(None);
            // Same record sealed again with the destination's key, or (organization) a new one.
            let r = s.vault.put_entry(&e).and_then(|()| {
                if there != id {
                    s.vault.purge_entry(id).map(|_| ())
                } else {
                    Ok(())
                }
            });
            match r {
                Ok(()) => {
                    if s.selected == Some(id) {
                        s.selected = Some(there);
                    }
                    if s.picked.remove(&id) {
                        s.picked.insert(there);
                    }
                    s.entries[i] = e;
                    last = Some(there);
                    n += 1;
                }
                Err(err) => failed = Some(err),
            }
        }
        if n == 1
            && let Some(one) = last
            && s.picked.len() <= 1
        {
            s.selected = Some(one);
        }
        if s.editor
            .as_ref()
            .is_some_and(|ed| Some(ed.entry) != s.selected)
        {
            s.editor = None;
        }
        if let Some(ed) = s.editor.as_mut() {
            ed.menu = None;
        }
        s.toast = Some(match (failed, refusal) {
            (Some(err), _) => crate::trf!("Not moved: {}", err).into(),
            (None, Some(why)) if n > 0 => crate::trf!(
                "Moved: {} · {}",
                crate::i18n::plural(n, "{} item", "{} items"),
                why
            )
            .into(),
            _ if n == 1 => tr("Moved").into(),
            _ => crate::trf!("Moved: {}", crate::i18n::plural(n, "{} item", "{} items")).into(),
        });
        s.refilter();
        cx.notify();
    }

    /// Moves an item to the trash (restorable from Trash in the sidebar).
    pub fn trash_entry(&mut self, id: EntryId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.entries
            .iter()
            .find(|e| e.id == id)
            .is_some_and(|e| !s.may(e.space, cleis_core::org::Perm::Delete))
        {
            s.toast = Some(tr("Your role does not allow deleting here").into());
            cx.notify();
            return;
        }
        s.remember_entries(&[id]);
        match s.vault.delete_entry(id) {
            Ok(_) => {
                if let Some(i) = s.entries.iter().position(|e| e.id == id) {
                    let e = s.entries.remove(i);
                    s.trash.push(e);
                }
                s.editor = None;
                s.toast = Some(tr("Moved to trash").into());
            }
            Err(err) => s.toast = Some(crate::trf!("Not deleted: {}", err).into()),
        }
        s.refilter();
        cx.notify();
    }
}

/// The button showing or hiding a tab's sidebar (D-161, as the Library's and the Calendar's).
pub fn sidebar_toggle(
    id: &'static str,
    tab: &'static str,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    icon_button(id, t, "panelLeft", false)
        .tooltip(tip(tr("Show or hide the sidebar")))
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_sidebar(tab, cx)))
        .test_support()
}

impl CleisApp {
    /// A tab let go at `x`: it goes between the tabs around the pointer.
    fn drop_tab(&mut self, order: &[String], id: &str, x: f32, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.tab_drag_x = None;
        }
        let b = TAB_PLACES.with(|p| p.borrow().1.clone());
        let mut o = order.to_vec();
        o.retain(|x| x != "tab-Settings");
        let Some(from) = o.iter().position(|x| x == id) else {
            return;
        };
        let slot = tab_slot(x, &b);
        let moved = o.remove(from);
        // The slot counts the tab dragged: one less once it is taken out before it.
        let to = if slot > from { slot - 1 } else { slot };
        o.insert(to.min(o.len()), moved);
        self.update_prefs(move |p| p.tab_order = o, cx);
    }

    /// A side window starts going: drawn sliding out, then dropped (a frame after its end).
    pub fn mark_leaving(&mut self, key: impl Into<String>, cx: &mut Context<Self>) {
        let key: String = key.into();
        let now = std::time::Instant::now();
        if let Some(s) = self.session() {
            s.leaving.insert(key.clone(), now);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(crate::ui::LEAVE_MS + 80))
                .await;
            this.update(cx, |this, cx| {
                // A later fold of the same key keeps its own mark.
                if let Some(s) = this.session()
                    && s.leaving.get(&key) == Some(&now)
                {
                    s.leaving.remove(&key);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_sidebar(&mut self, tab: &'static str, cx: &mut Context<Self>) {
        if self
            .session()
            .is_some_and(|s| !s.prefs.hidden_sidebars.contains(tab))
        {
            self.mark_leaving(tab, cx);
        }
        self.update_prefs(
            |p| {
                if !p.hidden_sidebars.remove(tab) {
                    p.hidden_sidebars.insert(tab.to_owned());
                }
            },
            cx,
        );
    }
}

/// The bar of several items or contacts picked (D-161; mockup 71b: the pill of every tab, at
/// the bottom of the list): how many, Favorite, Move to (D-192), Duplicate (items), Export
/// (contacts), Move to trash, and the cross that lets them go.
pub fn picked_bar(
    s: &Session,
    id: &'static str,
    n: usize,
    all_fav: bool,
    contacts: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let ids = |x: &str| SharedString::from(format!("{id}-{x}"));
    let mut actions = vec![
        button(ids("fav"), t, BtnKind::Ghost, true)
            .child(icon("star", 13., t.text_muted))
            .child(if all_fav {
                tr("Remove from favorites")
            } else {
                tr("Add to favorites")
            })
            .on_click(
                cx.listener(move |this, _, _, cx| this.picked_favorite(contacts, !all_fav, cx)),
            )
            .test_support()
            .into_any_element(),
        div()
            .relative()
            .child(
                button(ids("move"), t, BtnKind::Ghost, true)
                    .when(s.picked_move, |d| d.bg(t.accent_soft))
                    .child(icon("folder", 13., t.text_muted))
                    .child(tr("Move to"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.picked_move = !s.picked_move;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
            .when(s.picked_move, |d| {
                d.child(gpui_kit::deferred(crate::ui::drop_in(picked_move_menu(
                    s, id, contacts, t, cx,
                ))))
            })
            .into_any_element(),
    ];
    // D-183: several items duplicated at once, as rows and cards are.
    if !contacts {
        actions.push(
            button(ids("dup"), t, BtnKind::Ghost, true)
                .child(icon("copy", 13., t.text_muted))
                .child(tr("Duplicate"))
                .on_click(cx.listener(|this, _, _, cx| {
                    let ids: Vec<EntryId> = this
                        .session()
                        .map(|s| s.picked.iter().copied().collect())
                        .unwrap_or_default();
                    for id in ids {
                        this.duplicate_entry(id, cx);
                    }
                }))
                .test_support()
                .into_any_element(),
        );
    } else {
        actions.push(
            button(ids("vcard"), t, BtnKind::Ghost, true)
                .child(icon("download", 13., t.text_muted))
                .child(tr("Export vCard"))
                .on_click(cx.listener(|this, _, _, cx| {
                    let ids: Vec<_> = this
                        .session()
                        .map(|s| s.picked_contacts.iter().copied().collect())
                        .unwrap_or_default();
                    this.export_vcard(ids, cx)
                }))
                .test_support()
                .into_any_element(),
        );
    }
    actions.push(
        button(ids("trash"), t, BtnKind::Ghost, true)
            .text_color(t.danger_text)
            .child(icon("trash", 13., t.danger_text))
            .child(tr("Move to trash"))
            .on_click(cx.listener(move |this, _, _, cx| this.picked_trash(contacts, cx)))
            .test_support()
            .into_any_element(),
    );
    crate::ui::pick_pill(
        id,
        t,
        n,
        actions,
        icon_button(ids("clear"), t, "x", true)
            .tooltip(tip(tr("Clear the selection")))
            .on_click(cx.listener(|this, _, _, cx| this.unpick(cx)))
            .test_support()
            .into_any_element(),
    )
}

/// The places the items (or contacts) picked can go to (D-192): one that none of them can
/// reach (an organization's stay in it) is greyed.
fn picked_move_menu(
    s: &Session,
    id: &'static str,
    contacts: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let from: Vec<cleis_core::SpaceId> = if contacts {
        s.contacts
            .iter()
            .filter(|c| s.picked_contacts.contains(&c.id))
            .map(|c| c.space)
            .collect()
    } else {
        s.entries
            .iter()
            .filter(|e| s.picked.contains(&e.id))
            .map(|e| e.space)
            .collect()
    };
    let org_key = |sp| s.org_of(sp).map(|o| o.m.key());
    // Above the button: the bar is at the bottom of the list (mockup 71b).
    let mut m = menu_box(t)
        .bottom(px(36.))
        .left_0()
        .w(px(240.))
        .max_h(px(360.));
    for sp in s.spaces.iter().filter(|sp| sp.for_contacts == contacts) {
        let to = sp.id;
        let reachable = from
            .iter()
            .any(|f| *f != to && (!s.is_org_space(*f) || org_key(*f) == org_key(to)));
        let reserved = s.org_of(to).is_some_and(|o| o.is_reserved(to));
        let el = menu_item(
            format!("{id}-move-{to}"),
            t,
            Some(if reserved { "lock" } else { "folder" }),
            crate::i18n::space(&sp.name),
            false,
        );
        m = m.child(if reachable {
            el.on_click(cx.listener(move |this, _, _, cx| {
                let Some(s) = this.session() else { return };
                s.picked_move = false;
                if contacts {
                    let ids = s.picked_contacts.iter().copied().collect();
                    this.move_contacts(ids, to, cx);
                } else {
                    let ids = s.picked.iter().copied().collect();
                    this.move_entries(ids, to, cx);
                }
            }))
            .test_support()
            .into_any_element()
        } else {
            el.opacity(0.45).cursor_default().into_any_element()
        });
    }
    m
}

impl CleisApp {
    /// Ctrl+click adds or takes away an item; Shift+click picks every item from the one open
    /// (or picked last) to it (D-161).
    pub fn pick_entry(&mut self, id: EntryId, range: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let order: Vec<EntryId> = s.visible.iter().map(|i| s.entries[*i].id).collect();
        let anchor = s.selected.or_else(|| s.picked.iter().next().copied());
        if s.picked.is_empty()
            && let Some(a) = s.selected
        {
            s.picked.insert(a);
        }
        match (
            range,
            anchor.and_then(|a| order.iter().position(|x| *x == a)),
        ) {
            (true, Some(a)) => {
                if let Some(b) = order.iter().position(|x| *x == id) {
                    let (lo, hi) = (a.min(b), a.max(b));
                    s.picked.extend(order[lo..=hi].iter().copied());
                }
            }
            _ => {
                if !s.picked.remove(&id) {
                    s.picked.insert(id);
                }
            }
        }
        // The panel on the right shows one item: closed while several are picked.
        if s.picked.len() > 1 {
            s.selected = None;
            s.editor = None;
        }
        cx.notify();
    }

    /// Ctrl+click and Shift+click among the contacts (D-161).
    pub fn pick_contact(&mut self, id: cleis_core::ContactId, range: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let order: Vec<cleis_core::ContactId> =
            super::contacts::listed(s).iter().map(|c| c.id).collect();
        let anchor = s
            .selected_contact
            .or_else(|| s.picked_contacts.iter().next().copied());
        if s.picked_contacts.is_empty()
            && let Some(a) = s.selected_contact
        {
            s.picked_contacts.insert(a);
        }
        match (
            range,
            anchor.and_then(|a| order.iter().position(|x| *x == a)),
        ) {
            (true, Some(a)) => {
                if let Some(b) = order.iter().position(|x| *x == id) {
                    let (lo, hi) = (a.min(b), a.max(b));
                    s.picked_contacts.extend(order[lo..=hi].iter().copied());
                }
            }
            _ => {
                if !s.picked_contacts.remove(&id) {
                    s.picked_contacts.insert(id);
                }
            }
        }
        if s.picked_contacts.len() > 1 {
            s.selected_contact = None;
            s.contacts_ui.editor = None;
        }
        cx.notify();
    }

    pub fn unpick(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.picked.clear();
            s.picked_contacts.clear();
        }
        cx.notify();
    }

    /// The items (or contacts) picked made favorites, or not; one Ctrl+Z.
    pub fn picked_favorite(&mut self, contacts: bool, on: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let mut failed = None;
        if contacts {
            let ids: Vec<_> = s.picked_contacts.iter().copied().collect();
            s.remember_contacts(&ids);
            for c in s.contacts.iter_mut().filter(|c| ids.contains(&c.id)) {
                c.favorite = on;
                c.updated = cleis_core::now();
                if let Err(e) = s.vault.put_contact(c) {
                    failed = Some(e.to_string());
                }
            }
        } else {
            let ids: Vec<_> = s
                .picked
                .iter()
                .copied()
                .filter(|id| {
                    s.entries
                        .iter()
                        .any(|e| e.id == *id && s.may(e.space, cleis_core::org::Perm::Edit))
                })
                .collect();
            s.remember_entries(&ids);
            for e in s.entries.iter_mut().filter(|e| ids.contains(&e.id)) {
                e.favorite = on;
                e.touch(None);
                if let Err(x) = s.vault.put_entry(e) {
                    failed = Some(x.to_string());
                }
            }
            s.refilter();
        }
        s.toast = Some(match failed {
            Some(e) => crate::trf!("Not saved: {}", e).into(),
            None => tr("Saved").into(),
        });
        cx.notify();
    }

    /// The items (or contacts) picked moved to the trash; one Ctrl+Z brings them back.
    pub fn picked_trash(&mut self, contacts: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let mut n = 0;
        if contacts {
            let ids: Vec<_> = s
                .picked_contacts
                .iter()
                .copied()
                .filter(|id| {
                    s.contacts
                        .iter()
                        .any(|c| c.id == *id && s.may(c.space, cleis_core::org::Perm::Delete))
                })
                .collect();
            s.remember_contacts(&ids);
            for id in ids {
                if s.vault.delete_contact(id).is_ok()
                    && let Some(i) = s.contacts.iter().position(|c| c.id == id)
                {
                    let c = s.contacts.remove(i);
                    s.contact_trash.push(c);
                    n += 1;
                }
            }
            s.picked_contacts.clear();
            s.contacts_ui.editor = None;
        } else {
            let ids: Vec<_> = s
                .picked
                .iter()
                .copied()
                .filter(|id| {
                    s.entries
                        .iter()
                        .any(|e| e.id == *id && s.may(e.space, cleis_core::org::Perm::Delete))
                })
                .collect();
            s.remember_entries(&ids);
            for id in ids {
                if s.vault.delete_entry(id).is_ok()
                    && let Some(i) = s.entries.iter().position(|e| e.id == id)
                {
                    let e = s.entries.remove(i);
                    s.trash.push(e);
                    n += 1;
                }
            }
            s.picked.clear();
            s.editor = None;
            s.refilter();
        }
        s.toast = Some(crate::trf!("{} moved to the trash", n).into());
        cx.notify();
    }
}

/// The name at the top left (04/12/2026): the organization whose vault, Library or contacts are
/// shown, else the profile's name (the personal vault's when none is set).
pub fn top_name(s: &Session) -> String {
    match super::org::org_in_view(s) {
        Some(o) => o.m.name.clone(),
        None => {
            let p = super::profile::effective(s);
            if p.name.trim().is_empty() {
                s.personal_name()
            } else {
                p.name
            }
        }
    }
}

/// Reelin (D-55) : les dialogues de la session que la vue principale de Cleis pose au-dessus de
/// tout, pour Reelin qui dessine ses propres écrans : confirmation, sécurité (clé de
/// récupération du coffre créé), organisation (invitations, espaces, accès), dossiers, PIN.
pub fn reelin_dialogs(
    s: &Session,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<CleisApp>,
) -> Vec<gpui_kit::AnyElement> {
    let mut out: Vec<gpui_kit::AnyElement> = vec![];
    if let Some(c) = s.confirm.as_ref() {
        out.push(
            crate::ui::dialog_in("dlg-confirm", super::trash::dialog(c, t, cx)).into_any_element(),
        );
    }
    if let Some(dlg) = s.security.dialog.as_ref() {
        out.push(
            crate::ui::dialog_in("dlg-security", super::security::dialog(s, dlg, t, cx))
                .into_any_element(),
        );
    }
    if let Some(dlg) = super::org::dialog(s, t, cx) {
        out.push(crate::ui::dialog_in("dlg-org", dlg).into_any_element());
    }
    if let Some(dlg) = super::folders::dialog(s, t, cx) {
        out.push(crate::ui::dialog_in("dlg-folder", dlg).into_any_element());
    }
    if let Some(dlg) = super::pin::setup_dialog(s, t, window, cx) {
        out.push(dlg.into_any_element());
    }
    out
}
