//! Settings › Server › Sign-in with a work account (mockup 57, D-187): the identity
//! providers the organization's server accepts for the second sign-in step, set from Cleis by
//! whoever holds the Rules right (a Super Admin). The server writes them in its
//! `seamline-server.toml` and applies them at once; secrets are never read back. E-mail was retired
//! on 03/12/2026 (D-195); SMS has no card since the same day (`[sms]` still works).

use super::org::org_mut;
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::mailbox::MailCal;
use cleis_core::org::*;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Subscription, Window, div, px};

/// The work account signed in through Cleis' own registration (mockup 73d): its address, its
/// organization (tenant id or Google domain), and the grant when it was just given (`None`:
/// the mailbox's sign-in kept from before).
#[derive(Clone)]
pub struct WorkSignIn {
    pub grant: Option<crate::cloud::Grant>,
    pub account: String,
    pub tenant: String,
    pub api: String,
}

pub struct SendingUi {
    /// As the server last said.
    pub view: Option<Sending>,
    /// Read, to put in the boxes at the next drawing (a box needs the window).
    pub fill: Option<Sending>,
    pub error: Option<String>,
    /// A request under way: its section.
    pub busy: Option<&'static str>,
    /// Tests sent, by section, with their time.
    pub tested: Vec<(&'static str, i64)>,
    /// The provider whose fields are shown in the dialog (mockup 59a3).
    pub dialog: Option<&'static str>,
    /// Mockup 60a: the server's version, an update asked (its version, its state, what went
    /// wrong), the confirmation shown.
    pub server_version: Option<String>,
    /// Versions de Seamline demandées à GitHub (pré-versions comprises) : en cours, puis la
    /// réponse (la version plus récente, aucune, ou l'erreur).
    pub server_check: Option<Option<Result<Option<String>, String>>>,
    pub updating: Option<(String, String, Option<String>)>,
    pub confirm_update: bool,
    /// Mockup 67b: the panel of the update open (till Close), what it did, line by line (the
    /// server's own log, then what this app saw), when it began and how it ended.
    pub panel: bool,
    pub log: Vec<String>,
    pub began: Option<std::time::Instant>,
    pub took: Option<u64>,
    pub g_id: Entity<InputState>,
    pub g_secret: Entity<InputState>,
    pub g_domains: Entity<InputState>,
    pub m_tenant: Entity<InputState>,
    pub m_id: Entity<InputState>,
    pub m_domains: Entity<InputState>,
    /// Mockup 73d: the work account, the sign-in under way, Advanced open, the shared mailbox
    /// (its box, the value to put in at the next drawing, its calendars read), and the choices
    /// Calendars → Team Planning and Contacts → Organization contacts (on, Read and write).
    pub work: Option<WorkSignIn>,
    /// Google signed in through Cleis: its client's secret, sent with Save.
    pub dialog_secret: Option<String>,
    pub signing: bool,
    pub advanced: bool,
    pub shared: Entity<InputState>,
    pub shared_fill: Option<String>,
    pub cals: Option<Vec<MailCal>>,
    pub cals_busy: bool,
    pub cal_on: bool,
    pub cal_write: bool,
    pub con_on: bool,
    pub con_write: bool,
    _shared_sub: Subscription,
}

impl SendingUi {
    pub fn new(window: &mut Window, cx: &mut Context<CleisApp>) -> Self {
        let line = |ph: &'static str, window: &mut Window, cx: &mut Context<CleisApp>| {
            let ph = tr(ph).to_owned();
            cx.new(|cx| InputState::new(window, cx).placeholder(ph))
        };
        let secret = |ph: &'static str, window: &mut Window, cx: &mut Context<CleisApp>| {
            let ph = tr(ph).to_owned();
            cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(ph))
        };
        let shared = line("team@example-studio.com", window, cx);
        // The mailbox's calendars read when its address is entered.
        let shared_sub = cx.subscribe_in(&shared, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.work_calendars(cx);
            }
        });
        Self {
            work: None,
            dialog_secret: None,
            signing: false,
            advanced: false,
            shared,
            shared_fill: None,
            cals: None,
            cals_busy: false,
            cal_on: true,
            cal_write: true,
            con_on: true,
            con_write: true,
            _shared_sub: shared_sub,
            view: None,
            fill: None,
            error: None,
            busy: None,
            tested: vec![],
            dialog: None,
            server_version: None,
            server_check: None,
            updating: None,
            confirm_update: false,
            panel: false,
            log: vec![],
            began: None,
            took: None,
            g_id: line("….apps.googleusercontent.com", window, cx),
            g_secret: secret("Client secret", window, cx),
            g_domains: line("example-studio.com", window, cx),
            m_tenant: line("Tenant id, or {tenantid} for any", window, cx),
            m_id: line("Application (client) id", window, cx),
            m_domains: line("example-studio.com", window, cx),
        }
    }

    /// The server's settings put in the boxes (never a secret: those stay empty, "kept").
    fn apply(&mut self, v: &Sending, window: &mut Window, cx: &mut Context<CleisApp>) {
        let set = |e: &Entity<InputState>, s: &str, w: &mut Window, cx: &mut Context<CleisApp>| {
            let s = s.to_owned();
            e.update(cx, |i, cx| i.set_value(s, w, cx));
        };
        for p in &v.oidc {
            let domains = p.domains.join(", ");
            if p.name == "google" {
                set(&self.g_id, &p.client_id, window, cx);
                set(&self.g_domains, &domains, window, cx);
            } else if p.name == "microsoft" {
                let tenant = p
                    .issuer
                    .trim_start_matches("https://login.microsoftonline.com/")
                    .trim_end_matches("/v2.0")
                    .to_owned();
                set(&self.m_tenant, &tenant, window, cx);
                set(&self.m_id, &p.client_id, window, cx);
                set(&self.m_domains, &domains, window, cx);
            }
        }
    }
}

fn text(e: &Entity<InputState>, cx: &Context<CleisApp>) -> String {
    e.read(cx).value().trim().to_owned()
}

fn domains(e: &Entity<InputState>, cx: &Context<CleisApp>) -> Vec<String> {
    text(e, cx)
        .split([',', ' ', ';'])
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether this page shows the sending cards: a server's organization, and the Rules right.
pub fn shown(s: &Session) -> bool {
    s.org
        .as_ref()
        .is_some_and(|o| !o.m.in_folder() && o.can(Perm::Rules))
}

thread_local! {
    /// `--menu signin-dialog` (captures): the dialog shown once the demo settings are read.
    pub static DEMO_DIALOG: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// `--menu signin-work-signed` (captures, mockup 73d): the work account signed in.
    pub static DEMO_WORK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// `--menu server-update` (captures): the confirmation shown.
    pub static DEMO_UPDATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// `--menu update-log|update-done|update-failed` (captures, mockups 67b-67d): the panel.
    pub static DEMO_LOG: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

impl CleisApp {
    /// Made when Settings › Server shows, then read from the server once (called while
    /// drawing, with the window).
    pub fn ensure_sending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.tab != crate::app::Tab::Settings || !super::settings::on_page(s, "Server") || !shown(s)
        {
            return;
        }
        let Some(o) = s.org.as_mut() else { return };
        if o.ui.sending.is_none() {
            o.ui.sending = Some(SendingUi::new(window, cx));
            self.load_sending(cx);
            return;
        }
        if let Some(ui) = o.ui.sending.as_mut()
            && let Some(v) = ui.fill.take()
        {
            ui.apply(&v, window, cx);
        }
        if let Some(ui) = o.ui.sending.as_mut()
            && let Some(v) = ui.shared_fill.take()
        {
            ui.shared.update(cx, |i, cx| i.set_value(v, window, cx));
        }
    }

    /// Set up (mockup 73d): the provider's dialog; Microsoft's shows the mailbox kept before.
    pub fn open_signin(&mut self, which: &'static str, cx: &mut Context<Self>) {
        let mbox = self
            .session()
            .and_then(|s| crate::mailbox::of_shown(s))
            .filter(|m| !m.tenant.is_empty());
        let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut()) else {
            return;
        };
        ui.dialog = Some(which);
        ui.work = None;
        ui.cals = None;
        ui.advanced = false;
        ui.error = None;
        if which == "microsoft"
            && let Some(m) = mbox
        {
            ui.work = Some(WorkSignIn {
                grant: None,
                account: m.account.clone(),
                tenant: m.tenant.clone(),
                api: m.api.clone(),
            });
            ui.shared_fill = Some(m.shared.clone());
            ui.cals = (!m.calendars.is_empty()).then(|| m.calendars.clone());
            ui.cal_on = m.calendars_on || m.calendars.is_empty();
            ui.cal_write = m.calendars_write || m.calendars.is_empty();
            ui.con_on = m.contacts_on;
            ui.con_write = m.write;
        }
        cx.notify();
    }

    /// "Sign in with a work account" (mockup 73d): Cleis' own registration in the browser; the
    /// tenant (or Google's domain) and the address read from the sign-in fill Advanced.
    pub fn work_sign_in(&mut self, which: &'static str, cx: &mut Context<Self>) {
        use crate::cloud::{self, Cloud, Endpoints};
        let c = if which == "google" {
            Cloud::Google
        } else {
            Cloud::Microsoft
        };
        let e = self.cloud_hosts.of(c).clone();
        if !e.usable(c) {
            self.toast(tr("Not available in this build"), cx);
            return;
        }
        // D-250: everything Cleis can use, asked at once (Billing sends from this account,
        // D-245); Google's server sign-in stays an identity only.
        let scopes = if which == "google" {
            "openid email profile".to_owned()
        } else {
            c.all_scopes(false)
        };
        let pending = match cloud::prepare_scoped(c, &e, "", false, &scopes) {
            Ok(p) => p,
            Err(err) => {
                self.toast_for(err, 6, cx);
                return;
            }
        };
        self.outlook_url = Some(pending.url.clone());
        if !cfg!(test) && !self.demo && e.api == Endpoints::official(c).api {
            cx.open_url(&pending.url);
        }
        let Some(key) = self
            .session()
            .and_then(|s| s.org.as_ref())
            .map(|o| o.m.key())
        else {
            return;
        };
        if let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut()) {
            ui.signing = true;
            ui.error = None;
        }
        let api = e.api.clone();
        let client = e.client_id.clone();
        let task = cx.background_spawn(async move {
            let g = cloud::finish(pending)?;
            let account = if c == Cloud::Microsoft {
                let (_, me) = cloud::graph("GET", &format!("{api}/me"), &g.token, None)?;
                me["mail"]
                    .as_str()
                    .or(me["userPrincipalName"].as_str())
                    .map(str::to_owned)
                    .unwrap_or(g.account.clone())
            } else {
                g.account.clone()
            };
            Ok::<_, String>((g, account, api))
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| {
                app.in_org(&key, |app| {
                    let Some(ui) = org_mut(app).and_then(|o| o.ui.sending.as_mut()) else {
                        return;
                    };
                    ui.signing = false;
                    match r {
                        Ok((g, account, api)) => {
                            let domain = account
                                .rsplit_once('@')
                                .map(|(_, d)| d.to_ascii_lowercase())
                                .unwrap_or_default();
                            let tenant = g.tenant.clone();
                            let (issuer, secret) = if which == "google" {
                                ("https://accounts.google.com".to_owned(), None)
                            } else {
                                (
                                    format!(
                                        "https://login.microsoftonline.com/{}/v2.0",
                                        if tenant.is_empty() {
                                            "{tenantid}"
                                        } else {
                                            tenant.as_str()
                                        }
                                    ),
                                    None,
                                )
                            };
                            ui.fill = Some(Sending {
                                sms: None,
                                oidc: vec![OidcSetting {
                                    name: which.into(),
                                    issuer,
                                    client_id: client,
                                    client_secret: secret,
                                    domains: (!domain.is_empty())
                                        .then_some(domain)
                                        .into_iter()
                                        .collect(),
                                }],
                            });
                            ui.work = Some(WorkSignIn {
                                grant: Some(g),
                                account,
                                tenant,
                                api,
                            });
                        }
                        Err(e) => {
                            ui.error = (e != "Cancelled").then_some(e);
                        }
                    }
                    cx.notify();
                });
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The shared mailbox's calendars read (its address entered, mockup 73d).
    pub fn work_calendars(&mut self, cx: &mut Context<Self>) {
        let old = self.session().and_then(|s| crate::mailbox::of_shown(s));
        let e = self.cloud_hosts.of(crate::cloud::Cloud::Microsoft).clone();
        let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut()) else {
            return;
        };
        if ui.dialog != Some("microsoft") || ui.cals_busy {
            return;
        }
        let Some(w) = ui.work.clone() else { return };
        let shared = text(&ui.shared, cx);
        let mut m = cleis_core::mailbox::Mailbox {
            service: cleis_core::mailbox::Service::Outlook,
            api: w.api.clone(),
            tenant: w.tenant.clone(),
            shared,
            calendars: ui.cals.clone().unwrap_or_default(),
            ..Default::default()
        };
        match (&w.grant, &old) {
            (Some(g), _) => {
                m.token = g.token.clone();
                m.refresh = g.refresh.clone();
                m.expires = g.expires;
            }
            (None, Some(o)) => {
                m.token = o.token.clone();
                m.refresh = o.refresh.clone();
                m.expires = o.expires;
            }
            (None, None) => return,
        }
        // The same mailbox as before: its ticks kept.
        if let Some(o) = &old
            && o.shared.trim() == m.shared.trim()
            && m.calendars.is_empty()
        {
            m.calendars = o.calendars.clone();
        }
        ui.cals_busy = true;
        let Some(key) = self
            .session()
            .and_then(|s| s.org.as_ref())
            .map(|o| o.m.key())
        else {
            return;
        };
        let task = cx.background_spawn(async move {
            crate::mailbox::fresh_pub(&mut m, &e)?;
            crate::mailbox::calendars(&m)
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| {
                app.in_org(&key, |app| {
                    if let Some(ui) = org_mut(app).and_then(|o| o.ui.sending.as_mut()) {
                        ui.cals_busy = false;
                        match r {
                            Ok(c) => {
                                ui.cals = Some(c);
                                ui.error = None;
                            }
                            Err(e) => {
                                ui.cals = None;
                                ui.error = Some(e);
                            }
                        }
                    }
                    cx.notify();
                });
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Save (mockup 73d): the provider set on the server; for Microsoft, the mailbox kept in
    /// the admins' space with its choices, then synced.
    pub fn save_signin(&mut self, which: &'static str, cx: &mut Context<Self>) {
        let google_secret = crate::cloud::Endpoints::official(crate::cloud::Cloud::Google).secret;
        let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_ref()) else {
            return;
        };
        let work = ui.work.clone();
        let shared = text(&ui.shared, cx);
        let (cals, cal_on, cal_write, con_on, con_write) = (
            ui.cals.clone(),
            ui.cal_on,
            ui.cal_write,
            ui.con_on,
            ui.con_write,
        );
        // Google signed in through Cleis: its own client's secret goes with it.
        if which == "google"
            && work.is_some()
            && text(&ui.g_secret, cx).is_empty()
            && !google_secret.is_empty()
            && let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut())
        {
            ui.dialog_secret = Some(google_secret);
        }
        self.save_sending(which, false, cx);
        if which != "microsoft" || self.demo {
            return;
        }
        let Some(w) = work else { return };
        let have = self.session().and_then(|s| {
            let o = s.org.as_ref()?;
            o.hidden
                .iter()
                .find(|sp| s.vault.space_key(**sp).is_some())
                .copied()
        });
        let Some(space) = have.or_else(|| self.org_new_admin_space(cx)) else {
            return;
        };
        let Some(s) = self.session() else { return };
        if let Some(o) = s.org.as_mut() {
            o.hidden.insert(space);
        }
        let old = crate::mailbox::of_shown(s);
        let mut m = old.clone().unwrap_or_else(|| cleis_core::mailbox::Mailbox {
            id: cleis_core::mailbox::MAILBOX_ID.into(),
            space,
            ..Default::default()
        });
        // Another mailbox: the old one's contacts links and calendars start again.
        if old
            .as_ref()
            .is_some_and(|o| o.shared.trim() != shared.trim())
        {
            m.folders.iter_mut().for_each(|f| f.links.clear());
            m.calendars.clear();
        }
        m.service = cleis_core::mailbox::Service::Outlook;
        m.account = w.account.clone();
        m.tenant = if w.tenant.is_empty() {
            "common".into()
        } else {
            w.tenant.clone()
        };
        m.api = w.api.clone();
        if let Some(g) = &w.grant {
            m.token = g.token.clone();
            m.refresh = g.refresh.clone();
            m.expires = g.expires;
        }
        m.shared = shared;
        if let Some(c) = cals {
            m.calendars = c;
        }
        m.calendars_on = cal_on;
        m.calendars_write = cal_write;
        m.contacts_on = con_on;
        m.write = con_write;
        m.last_at = 0;
        m.updated = cleis_core::now();
        let _ = s.vault.put_mailbox(&m);
        s.mailbox = Default::default();
        // Contacts → Organization contacts: every folder of the organization linked (each to the
        // mailbox's folder of its name, Uncategorized to its Contacts).
        let unlinked: Vec<_> = if con_on && m.folders.is_empty() {
            crate::mailbox::org_folders(s)
                .iter()
                .map(|f| f.id)
                .collect()
        } else {
            vec![]
        };
        if unlinked.is_empty() {
            self.mailbox_sync(cx);
        } else {
            self.mailbox_link_all(unlinked, cx);
        }
    }

    pub fn load_sending(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            if let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut()) {
                ui.dialog = DEMO_DIALOG.with(|d| d.take());
                if DEMO_WORK.with(|d| d.take()) {
                    ui.work = Some(WorkSignIn {
                        grant: None,
                        account: "lea.martin@example-studio.com".into(),
                        tenant: "00000000-0000-0000-0000-000000000000".into(),
                        api: "https://graph.microsoft.com/v1.0".into(),
                    });
                    ui.shared_fill = Some("team@example-studio.com".into());
                    ui.cals = Some(vec![
                        MailCal {
                            id: "cal".into(),
                            name: "Calendar".into(),
                            colour: "#5b8def".into(),
                            on: true,
                            count: 0,
                        },
                        MailCal {
                            id: "shoots".into(),
                            name: "Shoots".into(),
                            colour: "#a77bf0".into(),
                            on: true,
                            count: 0,
                        },
                        MailCal {
                            id: "holidays".into(),
                            name: "Holidays".into(),
                            colour: "#f3aa55".into(),
                            on: false,
                            count: 0,
                        },
                    ]);
                }
                // Mockup 60a: a server one version behind.
                ui.server_version = Some("0.3.6".into());
                ui.confirm_update = DEMO_UPDATE.with(|d| d.take());
                if let Some(state) = DEMO_LOG.with(|d| d.take()) {
                    demo_log(ui, state);
                }
                let v = demo_sending();
                ui.fill = Some(v.clone());
                ui.view = Some(v);
            }
            return;
        }
        let Some(mut conn) = self.org_conn() else {
            return;
        };
        if let Some(mut c2) = self.org_conn() {
            let hello = cx.background_spawn(async move { c2.get::<Hello>("/v1/hello").ok() });
            cx.spawn(async move |this, cx| {
                let h = hello.await;
                this.update(cx, |app, cx| {
                    let admin =
                        org_mut(app).is_some_and(|o| o.can(Perm::Admins) && !o.m.in_folder());
                    let mut ask = false;
                    if let (Some(h), Some(ui)) =
                        (h, org_mut(app).and_then(|o| o.ui.sending.as_mut()))
                    {
                        ui.server_version = Some(h.version);
                        // Une version plus récente de Seamline cherchée sans clic, à l'ouverture.
                        ask = admin && ui.server_check.is_none();
                    }
                    if ask && !app.no_shortcuts {
                        app.check_server_version(cx);
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        let task = cx.background_spawn(async move {
            conn.get::<Sending>("/v1/sending")
                .map_err(|e| e.to_string())
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| {
                if let Some(ui) = org_mut(app).and_then(|o| o.ui.sending.as_mut()) {
                    match r {
                        Ok(v) => {
                            ui.fill = Some(v.clone());
                            ui.view = Some(v);
                            ui.error = None;
                        }
                        Err(e) => ui.error = Some(e),
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Saves one section (`None` in it turns it off).
    pub fn save_sending(&mut self, section: &'static str, off: bool, cx: &mut Context<Self>) {
        let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_ref()) else {
            return;
        };
        let mut req = SetSending {
            section: section.into(),
            ..Default::default()
        };
        if !off {
            match section {
                "google" => {
                    let typed = text(&ui.g_secret, cx);
                    let secret = if typed.is_empty() {
                        ui.dialog_secret.clone().unwrap_or_default()
                    } else {
                        typed
                    };
                    req.oidc = Some(OidcSetting {
                        name: "google".into(),
                        issuer: "https://accounts.google.com".into(),
                        client_id: text(&ui.g_id, cx),
                        client_secret: (!secret.is_empty()).then_some(secret),
                        domains: domains(&ui.g_domains, cx),
                    });
                }
                _ => {
                    let tenant = text(&ui.m_tenant, cx);
                    let tenant = if tenant.is_empty() {
                        "{tenantid}".to_owned()
                    } else {
                        tenant
                    };
                    req.oidc = Some(OidcSetting {
                        name: "microsoft".into(),
                        issuer: format!("https://login.microsoftonline.com/{tenant}/v2.0"),
                        client_id: text(&ui.m_id, cx),
                        client_secret: None,
                        domains: domains(&ui.m_domains, cx),
                    });
                }
            }
        }
        if self.demo {
            self.toast(tr("Not in the demo"), cx);
            return;
        }
        if let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut()) {
            ui.busy = Some(section);
        }
        self.org_request::<_, Sending>(
            "/v1/sending",
            req,
            move |app, r, cx| {
                if let Some(ui) = org_mut(app).and_then(|o| o.ui.sending.as_mut()) {
                    ui.busy = None;
                    if let Ok(v) = r {
                        ui.fill = Some(v.clone());
                        ui.view = Some(v);
                        ui.tested.retain(|t| t.0 != section);
                        ui.dialog = None;
                        app.toast(tr("Saved on the server"), cx);
                    }
                }
                // The methods members may set up follow.
                app.org_sync(None, cx);
            },
            cx,
        );
    }
}

fn demo_sending() -> Sending {
    Sending {
        sms: None,
        oidc: vec![OidcSetting {
            name: "google".into(),
            issuer: "https://accounts.google.com".into(),
            client_id: "0000-example.apps.googleusercontent.com".into(),
            client_secret: Some(String::new()),
            domains: vec!["example-studio.com".into()],
        }],
    }
}

fn status(t: &Tokens, set: bool, tested: Option<i64>, off_label: &'static str) -> Div {
    match (set, tested) {
        (true, Some(ts)) => chip(
            t,
            Tone::Ok,
            crate::trf!(
                "Working · test sent {}",
                crate::format::when_short(ts, cleis_core::now())
            ),
            true,
        ),
        (true, None) => chip(t, Tone::Ok, tr("Set up"), true),
        (false, _) => chip(t, Tone::Neutral, tr(off_label), false),
    }
}

/// The card: Sign-in methods (mockup 73d): Microsoft and Google, each Set up through a
/// work account, and SMS.
pub fn cards(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Vec<gpui_kit::AnyElement> {
    let Some(o) = s.org.as_ref() else {
        return vec![];
    };
    let Some(ui) = o.ui.sending.as_ref() else {
        return vec![];
    };
    let view = ui.view.clone().unwrap_or_default();
    // E-mail: retired on 03/12/2026 (D-195).
    let mut card = section(t).child(titled(
        t,
        tr("Sign-in methods"),
        Some("How members prove who they are when they join or come back"),
    ));
    for (name, label, ico) in [
        ("microsoft", "Microsoft", "window"),
        ("google", "Google", "globe"),
    ] {
        let p = view.oidc.iter().find(|p| p.name == name);
        let domains = p.map(|p| {
            if p.domains.is_empty() {
                tr("Any address").to_owned()
            } else {
                p.domains.join(", ")
            }
        });
        card = card.child(
            row(t, false)
                .id(SharedString::from(format!("signin-row-{name}")))
                .h(px(44.))
                .child(icon(ico, 16., t.text_muted))
                .child(div().w(px(110.)).font_weight(W_MEDIUM).child(label))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(t.text_muted)
                        .child(domains.clone().unwrap_or_default()),
                )
                .child(if p.is_some() {
                    status(t, true, None, "Not set")
                } else {
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_faint)
                        .child(tr("Not set"))
                })
                .child(
                    button(
                        SharedString::from(format!("signin-add-{name}")),
                        t,
                        BtnKind::Default,
                        true,
                    )
                    .child(if p.is_some() {
                        tr("Edit")
                    } else {
                        tr("Set up")
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.open_signin(name, cx)))
                    .test_support(),
                )
                .test_support(),
        );
    }
    // SMS: the gateway lives in seamline-server.toml; the switch turns it off.
    let sms = view.sms.is_some();
    card = card.child(
        row(t, false)
            .h(px(44.))
            .child(icon("phone", 16., t.text_muted))
            .child(div().flex_1().font_weight(W_MEDIUM).child(tr("SMS")))
            .child(
                switch("signin-sms", t, sms)
                    .tooltip(tip(tr(if sms {
                        "Codes sent by SMS through the gateway of seamline-server.toml"
                    } else {
                        "Set the SMS gateway in seamline-server.toml to turn it on"
                    })))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if sms {
                            this.save_sending("sms", true, cx);
                        } else {
                            this.toast(tr("Set the SMS gateway in seamline-server.toml"), cx);
                        }
                    }))
                    .test_support(),
            ),
    );
    vec![card.into_any_element()]
}

/// The provider's dialog (mockup 73d): a work account's sign-in through Cleis' registration,
/// Advanced (its details), then for Microsoft the shared mailbox — Calendars → Team Planning,
/// Contacts → Organization contacts.
pub fn dialog(o: &crate::org::OrgSession, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let ui = o.ui.sending.as_ref()?;
    let which = ui.dialog?;
    let view = ui.view.clone().unwrap_or_default();
    let set = view.oidc.iter().any(|p| p.name == which);
    let busy = ui.busy == Some(which);
    let google = which == "google";
    let g_kept = view
        .oidc
        .iter()
        .any(|p| p.name == "google" && p.client_secret.is_some());
    let field =
        |label: &'static str, info: &'static str, input: &Entity<InputState>, id: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(tr(label))
                        .child(hint(&format!("snd-{id}-info"), t, info)),
                )
                .child(Input::new(input).id(id))
        };
    let ico = if google { "globe" } else { "window" };
    let mut body = dialog_box(t).w(px(540.)).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(icon(ico, 16., t.text))
            .child(
                div()
                    .text_size(TEXT_LG)
                    .font_weight(W_MEDIUM)
                    .child(if google {
                        tr("Google sign-in")
                    } else {
                        tr("Microsoft sign-in")
                    }),
            ),
    );
    // The sign-in, or the account signed in.
    body = match &ui.work {
        None => body.child(
            button("signin-work", t, BtnKind::Primary, !ui.signing)
                .h(px(36.))
                .w_full()
                .justify_center()
                .child(icon(ico, 15., gpui_kit::white()))
                .child(if ui.signing {
                    tr("Waiting for the browser…")
                } else {
                    tr("Sign in with a work account")
                })
                .when(!ui.signing, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| this.work_sign_in(which, cx)))
                })
                .test_support(),
        ),
        Some(w) => {
            let domain = w.account.rsplit_once('@').map(|x| x.1).unwrap_or_default();
            body.child(
                div()
                    .id("signin-account")
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(10.))
                    .py(px(8.))
                    .border_1()
                    .border_color(t.line)
                    .rounded(px(8.))
                    .child(avatar(t, &crate::org::initials(&w.account), 28.))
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
                                    .child(w.account.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(TEXT_XS)
                                    .text_color(t.text_muted)
                                    .child(format!("{} · {domain}", o.m.name)),
                            ),
                    )
                    .child(chip(t, Tone::Ok, tr("Signed in"), true))
                    .child(
                        icon_button("signin-again", t, "refresh", !ui.signing)
                            .tooltip(tip(tr("Sign in with another account")))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.work_sign_in(which, cx)),
                            )
                            .test_support(),
                    )
                    .test_support(),
            )
        }
    };
    // Advanced: the registration's details (one's own registration goes here).
    let adv = ui.advanced;
    body = body.child(
        div()
            .id("signin-advanced")
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .child(icon(
                if adv { "chevron" } else { "chevronR" },
                12.,
                t.text_muted,
            ))
            .child(tr("Advanced"))
            .child(hint(
                "signin-advanced-info",
                t,
                if google {
                    "Your own Google client: id, secret, domains"
                } else {
                    "Your own Microsoft Entra registration: tenant, client id, domains"
                },
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(ui) = org_mut(this).and_then(|o| o.ui.sending.as_mut()) {
                    ui.advanced = !ui.advanced;
                }
                cx.notify();
            }))
            .test_support(),
    );
    if adv {
        body = if google {
            body.child(field(
                "Client id",
                "Google Cloud › APIs & Services › Credentials › OAuth client ID of type Desktop app",
                &ui.g_id,
                "g-id",
            ))
            .child(field(
                "Client secret",
                if g_kept {
                    "Kept on the server: leave empty to keep it"
                } else {
                    "Shown with the client id; a desktop client's secret is handed to the apps"
                },
                &ui.g_secret,
                "g-secret",
            ))
            .child(field(
                "Domains",
                "Only these e-mail domains, separated by commas; empty: any member's address",
                &ui.g_domains,
                "g-domains",
            ))
        } else {
            body.child(field(
                "Tenant",
                "Microsoft Entra › the registration's Overview › Directory (tenant) ID; {tenantid} accepts any account the registration allows",
                &ui.m_tenant,
                "m-tenant",
            ))
            .child(field(
                "Client id",
                "Microsoft Entra › App registrations › Application (client) ID; platform Mobile and desktop applications, redirect http://127.0.0.1",
                &ui.m_id,
                "m-id",
            ))
            .child(field(
                "Domains",
                "Only these e-mail domains, separated by commas; empty: any member's address",
                &ui.m_domains,
                "m-domains",
            ))
        };
    }
    // Microsoft signed in: the shared mailbox.
    if !google && ui.work.is_some() {
        body = body
            .child(div().h(px(1.)).bg(t.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().font_weight(W_MEDIUM).child(tr("Shared mailbox")))
                    .child(hint(
                        "signin-mbox-info",
                        t,
                        "A mailbox the team opens in Outlook (team@…): its calendars and contacts kept in step with the organization. Empty: the account's own. Its sign-in is sealed in the organization: any admin's Cleis syncs it.",
                    ))
                    .when(ui.cals_busy, |d| {
                        d.child(
                            div()
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(tr("Reading…")),
                        )
                    }),
            )
            .child(Input::new(&ui.shared).id("signin-shared"));
        let seg = |prefix: &'static str, write: bool, cx: &mut Context<CleisApp>| {
            let mut sb = super::agenda::SegBox::new(prefix);
            for (k, label, on) in [("ro", "Read only", !write), ("rw", "Read and write", write)] {
                let to = k == "rw";
                sb = sb.opt(
                    super::agenda::seg_button(
                        match (prefix, k) {
                            ("signin-cal", "ro") => "signin-cal-ro",
                            ("signin-cal", _) => "signin-cal-rw",
                            (_, "ro") => "signin-con-ro",
                            _ => "signin-con-rw",
                        },
                        t,
                        label,
                        on,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(ui) = org_mut(this).and_then(|o| o.ui.sending.as_mut()) {
                            if prefix == "signin-cal" {
                                ui.cal_write = to;
                            } else {
                                ui.con_write = to;
                            }
                        }
                        cx.notify();
                    }))
                    .test_support(),
                    on,
                );
            }
            div().flex().child(sb.build(t))
        };
        let choice = |id: &'static str,
                      on: bool,
                      label: &'static str,
                      info: &'static str,
                      write: bool,
                      cx: &mut Context<CleisApp>| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .id(id)
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .cursor_pointer()
                        .child(tick_box(t, on))
                        .child(div().whitespace_nowrap().child(tr(label)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(ui) = org_mut(this).and_then(|o| o.ui.sending.as_mut()) {
                                if id == "signin-cal-on" {
                                    ui.cal_on = !ui.cal_on;
                                } else {
                                    ui.con_on = !ui.con_on;
                                }
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .child(hint(&format!("{id}-info"), t, info))
                .child(div().flex_1())
                .child(seg(
                    if id == "signin-cal-on" {
                        "signin-cal"
                    } else {
                        "signin-con"
                    },
                    write,
                    cx,
                ))
        };
        body = body.child(choice(
            "signin-cal-on",
            ui.cal_on,
            "Calendars → Team Planning",
            "Private events show as Busy, hatched",
            ui.cal_write,
            cx,
        ));
        if ui.cal_on {
            let mut list = div().flex().flex_col().gap(px(2.)).pl(px(26.));
            for (i, c) in ui.cals.iter().flatten().enumerate() {
                let colour = crate::theme::parse_hex(&c.colour)
                    .map(Into::into)
                    .unwrap_or(t.accent_text);
                list = list.child(
                    div()
                        .id(SharedString::from(format!("signin-cal-{i}")))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .cursor_pointer()
                        .child(tick_box_coloured(t, c.on, colour))
                        .child(c.name.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(c) = org_mut(this)
                                .and_then(|o| o.ui.sending.as_mut())
                                .and_then(|ui| ui.cals.as_mut())
                                .and_then(|l| l.get_mut(i))
                            {
                                c.on = !c.on;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            body = body.child(list);
        }
        body = body.child(choice(
            "signin-con-on",
            ui.con_on,
            "Contacts → Organization contacts",
            "Labels and fields Outlook doesn't have stay in Cleis when Outlook changes the contact",
            ui.con_write,
            cx,
        ));
    }
    body = body.when_some(ui.error.clone(), |d, e| {
        d.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.danger_text)
                .child(crate::i18n::tr_dynamic(&e).to_string()),
        )
    });
    let ready = ui.work.is_some() || adv || set;
    body = body.child(
        div()
            .pt(px(4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .when(set, |d| {
                d.child(
                    button(
                        SharedString::from(format!("{which}-off")),
                        t,
                        BtnKind::DangerGhost,
                        false,
                    )
                    .child(tr("Turn off"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.save_sending(which, true, cx);
                        if let Some(ui) = org_mut(this).and_then(|o| o.ui.sending.as_mut()) {
                            ui.dialog = None;
                        }
                    }))
                    .test_support(),
                )
            })
            .child(div().flex_1())
            .child(
                button("signin-cancel", t, BtnKind::Default, false)
                    .child(tr("Cancel"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(ui) = org_mut(this).and_then(|o| o.ui.sending.as_mut()) {
                            ui.dialog = None;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
            .when(ready, |d| {
                d.child(
                    button(
                        SharedString::from(format!("{which}-save")),
                        t,
                        BtnKind::Primary,
                        busy,
                    )
                    .child(if busy { tr("Saving…") } else { tr("Save") })
                    .when(!busy, |b| {
                        b.on_click(cx.listener(move |this, _, _, cx| this.save_signin(which, cx)))
                    })
                    .test_support(),
                )
            }),
    );
    Some(body)
}

/// A card's title with its info mark (the explanation in its tooltip, audit U-14).
fn titled(t: &Tokens, title: &str, info: Option<&'static str>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(section_title(t, title))
        .when_some(info, |d, i| {
            d.child(hint(&format!("st-{title}-info"), t, i))
        })
}

/// The server version offered: the Seamline this app was built with (D-257); a newer app
/// brings a newer one. `_app_update` (the app's own check) no longer names the server's.
pub fn latest_known(_app_update: Option<&str>) -> String {
    SERVER_LATEST
        .lock()
        .ok()
        .and_then(|l| l.clone())
        .unwrap_or_else(|| seamline_server::VERSION.to_owned())
}

static SERVER_LATEST: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Une version de Seamline trouvée par la vérification : proposée si plus récente.
pub fn offer_server(v: &str) {
    if crate::update::newer(v, &latest_known(None)) {
        set_server_latest(Some(v.to_owned()));
    }
}

/// Tests: a Seamline version newer than the app's (mockup 60a).
pub fn set_server_latest(v: Option<String>) {
    if let Ok(mut l) = SERVER_LATEST.lock() {
        *l = v;
    }
}

/// D-257: a server from before Seamline (0.4.x, named Seamline Server) looks for its updates in
/// Cleis's versions, where Seamline's are not: it is updated by hand once.
pub fn updates_itself(server: &str) -> bool {
    !crate::update::newer("0.5.0", server)
}

/// Mockup 60a: the server's version, and Update when a newer one is known (a Super Admin).
pub fn version_row(
    o: &crate::org::OrgSession,
    latest: &str,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Div> {
    let ui = o.ui.sending.as_ref()?;
    let v = ui.server_version.clone()?;
    let admin = o.can(Perm::Admins) && !o.m.in_folder();
    let newer = admin && crate::update::newer(latest, &v);
    let mut r = row(t, false)
        .child(div().flex_1().min_w_0().child(tr("Version")))
        .child(
            div()
                .font_family(FONT_MONO)
                .text_color(t.text_muted)
                .child(v.clone()),
        );
    // 08/12/2026 (user's request): a click on the state opens the update's panel again.
    let reopen = |el: gpui_kit::Stateful<Div>, cx: &mut Context<CleisApp>| {
        el.cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.open_update_panel(cx)))
    };
    let asked = ui.updating.is_some();
    match &ui.updating {
        Some((_, state, None)) if state == "done" => {
            r = r.child(
                reopen(div().id("server-up-to-date"), cx)
                    .child(chip(t, Tone::Ok, tr("Up to date"), false))
                    .tooltip(tip(tr("Show what the update did")))
                    .test_support(),
            );
        }
        Some((to, _, None)) => {
            r = r.child(
                reopen(div().id("server-updating"), cx)
                    .child(chip(
                        t,
                        Tone::Auto,
                        crate::trf!("Updating to {}…", to),
                        false,
                    ))
                    .tooltip(tip(tr("Show the update's log")))
                    .test_support(),
            );
        }
        Some((_, _, Some(e))) => {
            r = r.child(
                reopen(div().id("server-update-failed"), cx)
                    .child(chip(t, Tone::Danger, tr("Not updated"), false))
                    .tooltip(tip(e.clone()))
                    .test_support(),
            );
        }
        None => {}
    }
    // Chercher maintenant une version plus récente de Seamline, pré-versions comprises.
    if admin
        && !newer
        && ui
            .updating
            .as_ref()
            .is_none_or(|u| u.2.is_some() || u.1 == "done")
    {
        match &ui.server_check {
            Some(None) => {
                r = r.child(chip(t, Tone::Auto, tr("Checking…"), false));
            }
            Some(Some(Ok(_))) => {
                r = r.child(
                    div()
                        .id("server-check-none")
                        .child(chip(t, Tone::Ok, tr("Latest version"), false))
                        .tooltip(tip(tr("No newer Seamline, pre-releases included"))),
                );
            }
            Some(Some(Err(e))) => {
                r = r.child(
                    div()
                        .id("server-check-failed")
                        .child(chip(t, Tone::Danger, tr("Not checked"), false))
                        .tooltip(tip(e.clone())),
                );
            }
            None => {}
        }
        let checking = matches!(ui.server_check, Some(None));
        r = r.child(
            icon_button("server-check", t, "refresh", true)
                .tooltip(tip(tr("Check for a newer version, pre-releases included")))
                .when(!checking, |b| {
                    b.on_click(cx.listener(|this, _, _, cx| this.check_server_version(cx)))
                })
                .test_support(),
        );
    }
    if newer && !updates_itself(&v) {
        r = r.child(
            div()
                .id("server-by-hand")
                .child(chip(
                    t,
                    Tone::Set,
                    crate::trf!("{} available", latest),
                    false,
                ))
                .tooltip(tip(tr(
                    "Seamline Server replaces Cleis Server: install it on the server by hand once",
                ))),
        );
    } else if newer {
        let busy = ui
            .updating
            .as_ref()
            .is_some_and(|u| u.2.is_none() && u.1 != "done");
        if !busy {
            let c = chip(t, Tone::Set, crate::trf!("{} available", latest), false);
            // An update tried before: its panel again.
            r = r.child(if asked {
                reopen(div().id("server-available"), cx)
                    .child(c)
                    .into_any_element()
            } else {
                c.into_any_element()
            });
        }
        r = r.child(
            button("server-update", t, BtnKind::Default, busy)
                .child(icon("download", 13., t.text_muted))
                .child(tr("Update"))
                .when(!busy, |b| {
                    b.on_click(cx.listener(|this, _, _, cx| {
                        if let Some(ui) = org_mut(this).and_then(|o| o.ui.sending.as_mut()) {
                            ui.confirm_update = true;
                        }
                        cx.notify();
                    }))
                })
                .test_support(),
        );
    }
    Some(r)
}

/// Update the server to … ? (mockup 60a2)
pub fn update_dialog(
    o: &crate::org::OrgSession,
    latest: &str,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Div> {
    let ui = o.ui.sending.as_ref()?;
    if !ui.confirm_update {
        return None;
    }
    let to = latest.to_owned();
    Some(
        dialog_box(t)
            .w(px(500.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon("download", 16., t.text))
                    .child(
                        div()
                            .text_size(TEXT_LG)
                            .font_weight(W_MEDIUM)
                            .child(crate::trf!("Update the server to {}?", latest)),
                    ),
            )
            .child(div().text_color(t.text_muted).child(tr(
                "The server downloads it from GitHub, checks it against SHA256SUMS, replaces itself and restarts. Members are offline for a few seconds.",
            )))
            .child(
                div()
                    .pt(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(TEXT_SM)
                            .text_color(t.text_faint)
                            .child(format!("{} · {}", o.m.name, o.m.address)),
                    )
                    .child(
                        button("server-update-cancel", t, BtnKind::Default, false)
                            .child(tr("Cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ui) = org_mut(this).and_then(|o| o.ui.sending.as_mut()) {
                                    ui.confirm_update = false;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(
                        button("server-update-go", t, BtnKind::Primary, false)
                            .child(tr("Update"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.update_server(to.clone(), cx)
                            }))
                            .test_support(),
                    ),
            ),
    )
}

impl CleisApp {
    /// Asks the server to update itself, then follows it until it answers with the version.
    /// Versions de Seamline lues sur GitHub (pré-versions comprises ; un substitut dans la
    /// démonstration et les essais) ; une plus récente est proposée par Update.
    pub fn check_server_version(&mut self, cx: &mut Context<Self>) {
        let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut()) else {
            return;
        };
        let Some(server) = ui.server_version.clone() else {
            return;
        };
        ui.server_check = Some(None);
        cx.notify();
        let stand_in = crate::update::SEAMLINE_STAND_IN
            .lock()
            .ok()
            .is_some_and(|s| s.is_some());
        if self.demo && !stand_in {
            if let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut()) {
                ui.server_check = Some(Some(Ok(None)));
            }
            return;
        }
        let key = self
            .session()
            .and_then(|s| s.org.as_ref().map(|o| o.m.key()));
        let task = cx.background_spawn(async move { crate::update::check_server(&server) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(Some(v)) = &found {
                    super::sending::offer_server(v);
                }
                let shown = this
                    .session()
                    .and_then(|s| s.org.as_ref().map(|o| o.m.key()));
                if shown == key
                    && let Some(ui) = org_mut(this).and_then(|o| o.ui.sending.as_mut())
                {
                    ui.server_check = Some(Some(found));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn update_server(&mut self, to: String, cx: &mut Context<Self>) {
        if let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut()) {
            ui.confirm_update = false;
            ui.updating = Some((to.clone(), "downloading".into(), None));
            ui.panel = true;
            ui.log.clear();
            ui.began = Some(std::time::Instant::now());
            ui.took = None;
        }
        cx.notify();
        if self.demo {
            return;
        }
        let Some(mut conn) = self.org_conn() else {
            return;
        };
        let target = to.clone();
        // Mockup 67b: what the server said and what this app saw, read by the panel as it goes.
        let seen: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let shared = seen.clone();
        let task = cx.background_spawn(async move {
            #[derive(serde::Serialize)]
            struct Ask {
                version: String,
            }
            #[derive(serde::Deserialize)]
            struct St {
                state: String,
                #[serde(default)]
                error: Option<String>,
                #[serde(default)]
                log: Vec<String>,
            }
            let mine: std::cell::RefCell<Vec<String>> = Default::default();
            let push = |server: &[String], mine: &[String]| {
                if let Ok(mut v) = shared.lock() {
                    *v = server.iter().chain(mine).cloned().collect();
                }
            };
            let note = |line: &str| {
                mine.borrow_mut().push(format!(
                    "{}  {}",
                    chrono::Utc::now().format("%H:%M:%S"),
                    line
                ));
            };
            let mut server_log: Vec<String> = vec![];
            let st: St = conn
                .call(
                    "/v1/server-update",
                    &Ask {
                        version: target.clone(),
                    },
                )
                .map_err(|e| e.to_string())?;
            if st.state == "failed" {
                return Err(st.error.unwrap_or_default());
            }
            let mut away = false;
            // Followed for ten minutes at most (a QNAP package takes its time), by the clock: a
            // call that waits for its timeout does not stretch the wait.
            //
            // 14/12/2026: nothing here signs in again. The new server has forgotten this
            // session; signing in again asked for the authenticator code at every turn and
            // `/v1/hello` was never read (the NAS was already in 0.4.6, the app still waited).
            // `/v1/hello` needs no session; the update's own status is read with the session
            // of the old server, and "unauthorized" means a new process answers.
            let until = std::time::Instant::now() + std::time::Duration::from_secs(600);
            while std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_secs(2));
                match conn.client.get::<St>("/v1/server-update") {
                    Ok(st) => {
                        if !st.log.is_empty() {
                            server_log = st.log;
                        }
                        if st.state == "failed" {
                            push(&server_log, &mine.borrow());
                            return Err(st.error.unwrap_or_default());
                        }
                    }
                    Err(e) if !away => {
                        away = true;
                        // The log stays in English, as the server's (its steps are read from it).
                        note(if e.code() == Some("unauthorized") {
                            "the server forgot this session: a new process answers"
                        } else {
                            "the server stopped answering: it restarts"
                        });
                    }
                    Err(_) => {}
                }
                if let Ok(h) = conn.client.get::<Hello>("/v1/hello") {
                    if h.version.trim_start_matches('v') == target.trim_start_matches('v') {
                        note(&format!("the server answered · version {}", h.version));
                        push(&server_log, &mine.borrow());
                        return Ok(h.version);
                    }
                    if away && !mine.borrow().iter().any(|l| l.contains("still in version")) {
                        note(&format!(
                            "the server answers, still in version {}",
                            h.version
                        ));
                    }
                }
                push(&server_log, &mine.borrow());
            }
            Err(tr("The server did not come back with the new version").to_owned())
        });
        // The panel follows the log once a second while it runs.
        let follow = seen.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let lines = follow.lock().map(|v| v.clone()).unwrap_or_default();
                let going = this
                    .update(cx, |app, cx| {
                        let Some(ui) = org_mut(app).and_then(|o| o.ui.sending.as_mut()) else {
                            return false;
                        };
                        if !lines.is_empty() {
                            ui.log = lines;
                        }
                        cx.notify();
                        ui.took.is_none() && ui.updating.as_ref().is_some_and(|u| u.2.is_none())
                    })
                    .unwrap_or(false);
                if !going {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let lines = seen.lock().map(|v| v.clone()).unwrap_or_default();
            this.update(cx, |app, cx| {
                if let Some(ui) = org_mut(app).and_then(|o| o.ui.sending.as_mut()) {
                    if !lines.is_empty() {
                        ui.log = lines;
                    }
                    ui.took = ui.began.map(|b| b.elapsed().as_secs());
                    match &r {
                        Ok(v) => {
                            ui.server_version = Some(v.clone());
                            ui.updating = Some((v.clone(), "done".into(), None));
                        }
                        Err(e) => {
                            ui.updating = Some((to.clone(), "failed".into(), Some(e.clone())))
                        }
                    }
                }
                app.toast(
                    match r {
                        Ok(v) => crate::trf!("Server updated to {}", v),
                        Err(e) => crate::trf!("Server not updated: {}", e),
                    },
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    /// The update's panel shown again (a click on the version's state).
    pub fn open_update_panel(&mut self, cx: &mut Context<Self>) {
        if let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut())
            && ui.updating.is_some()
        {
            ui.panel = true;
        }
        cx.notify();
    }

    /// Close of the update's panel (mockup 67c, 67d).
    pub fn close_update_panel(&mut self, cx: &mut Context<Self>) {
        if let Some(ui) = org_mut(self).and_then(|o| o.ui.sending.as_mut()) {
            ui.panel = false;
        }
        cx.notify();
    }
}

/// Mockups 67b-67d: the panel at the bottom of the window while the server updates: the steps
/// on the left, the log on the right; Close once it ended. An older server sends no log: the
/// steps follow what this app sees.
pub fn update_panel(
    s: &Session,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<gpui_kit::AnyElement> {
    let o = s.org.as_ref()?;
    let ui = o.ui.sending.as_ref()?;
    if !ui.panel {
        return None;
    }
    let (to, state, err) = ui.updating.clone()?;
    let done = state == "done";
    let failed = err.is_some();
    let has = |needle: &str| ui.log.iter().any(|l| l.contains(needle));
    // Each step done when the log says so (or, the update done, all of them).
    let marks = [
        ("Version read on GitHub", has("read on GitHub")),
        ("Archive downloaded", has(" MB")),
        ("Checked against SHA256SUMS", has("matches SHA256SUMS")),
        // The server stops while it installs: done once it went away (or it answers).
        ("Installed", has("stopped answering") || done),
        ("Server started again", has("answered") || done),
        ("Answering", done),
    ];
    let first_open = marks.iter().position(|(_, ok)| !ok && !done);
    let steps = marks.iter().enumerate().fold(
        div().flex().flex_col().gap(px(4.)),
        |d, (i, (label, ok))| {
            let ok = *ok || done;
            let now = first_open == Some(i);
            let mark = if ok {
                icon("check", 13., t.success_text).into_any_element()
            } else if now && failed {
                icon("x", 13., t.danger_text).into_any_element()
            } else if now {
                icon("refresh", 13., t.accent_text).into_any_element()
            } else {
                div()
                    .size(px(11.))
                    .mx(px(1.))
                    .rounded_full()
                    .border_1()
                    .border_color(t.text_faint)
                    .into_any_element()
            };
            d.child(
                div()
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .text_color(if ok || now { t.text } else { t.text_faint })
                    .child(mark)
                    .child(tr(label)),
            )
        },
    );
    let log = if ui.log.is_empty() {
        div().text_color(t.text_faint).child(tr(
            "This server sends no log of its update (before 0.4.0): only what Cleis sees is shown.",
        ))
    } else {
        ui.log.iter().fold(div().flex().flex_col(), |d, l| {
            let inst = l.contains("[installer]");
            d.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(TEXT_XS)
                    .line_height(px(20.))
                    .text_color(if inst { t.accent_text } else { t.text_muted })
                    .whitespace_nowrap()
                    .child(l.clone()),
            )
        })
    };
    let head_icon = if done {
        icon("check", 15., t.success_text)
    } else if failed {
        icon("warn", 15., t.danger_text)
    } else {
        icon("refresh", 15., t.accent_text)
    };
    let title = if done {
        crate::trf!("The server runs {}", to)
    } else if failed {
        crate::trf!("The update stopped: {}", err.clone().unwrap_or_default())
    } else {
        crate::trf!("Updating the server to {}", to)
    };
    let all = ui.log.join("\n");
    let head = div()
        .h(px(46.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(20.))
        .border_b_1()
        .border_color(t.line)
        .child(head_icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_weight(W_MEDIUM)
                .child(title),
        )
        .when_some(ui.took.filter(|_| done), |d, secs| {
            d.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_faint)
                    .child(crate::trf!(
                        "Done in {}",
                        if secs >= 60 {
                            format!("{} min {} s", secs / 60, secs % 60)
                        } else {
                            format!("{secs} s")
                        }
                    )),
            )
        })
        .child(
            button("srv-update-copy", t, BtnKind::Ghost, false)
                .child(icon("copy", 13., t.text_muted))
                .child(tr("Copy"))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(all.clone()))
                }))
                .test_support(),
        )
        // Running, it can be hidden too; a click on the version's state shows it again.
        .child(
            button(
                "srv-update-close",
                t,
                if done {
                    BtnKind::Primary
                } else {
                    BtnKind::Default
                },
                false,
            )
            .child(tr(if done || failed { "Close" } else { "Hide" }))
            .on_click(cx.listener(|this, _, _, cx| this.close_update_panel(cx)))
            .test_support(),
        );
    Some(
        div()
            .id("srv-update-panel")
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(330.))
            .flex()
            .flex_col()
            .bg(t.surface)
            .border_t_1()
            .border_color(t.line_strong)
            .shadow_lg()
            .occlude()
            .child(head)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .w(px(300.))
                            .flex_none()
                            .px(px(20.))
                            .py(px(12.))
                            .border_r_1()
                            .border_color(t.line)
                            .child(steps),
                    )
                    .child(
                        div()
                            .id("srv-update-log")
                            .flex_1()
                            .min_w_0()
                            .px(px(20.))
                            .py(px(12.))
                            .overflow_y_scroll()
                            .child(log),
                    ),
            )
            .test_support()
            .into_any_element(),
    )
}

/// Mockups 67b-67d in the demo: an update running, done, or stopped by the installer.
fn demo_log(ui: &mut SendingUi, state: &str) {
    let mut log: Vec<String> = [
        "14:42:07  0.3.6 → v0.4.0, read on GitHub",
        "14:42:08  downloading Seamline-Server-0.4.0-ce38e51.zip",
        "14:42:19  Seamline-Server-0.4.0-ce38e51.zip · 18.4 MB",
        "14:42:19  matches SHA256SUMS",
        "14:42:20  qnap/SeamlineServer_0.4.0_x86_64.qpkg taken out",
        "14:42:20  the QNAP package installs (it stops this server)",
    ]
    .iter()
    .map(|l| (*l).to_owned())
    .collect();
    ui.panel = true;
    match state {
        "update-done" => {
            log.extend([
                "14:42:31  [installer] SeamlineServer 0.4.0 installed".to_owned(),
                "14:42:33  the server stopped answering: it restarts".to_owned(),
                "14:43:19  the server answered · version 0.4.0".to_owned(),
            ]);
            ui.server_version = Some("0.4.0".into());
            ui.updating = Some(("0.4.0".into(), "done".into(), None));
            ui.took = Some(72);
        }
        "update-failed" => {
            log.extend([
                "14:42:31  [installer] Need root to install the package".to_owned(),
                "14:42:36  [installer] exit 1".to_owned(),
                "14:42:36  the server kept its version".to_owned(),
            ]);
            ui.updating = Some((
                "0.4.0".into(),
                "failed".into(),
                Some("The installer ended (exit 1): Need root to install the package".into()),
            ));
        }
        _ => {
            log.push("14:42:24  [installer] Extracting…".to_owned());
            ui.updating = Some(("0.4.0".into(), "downloading".into(), None));
        }
    }
    ui.log = log;
}

#[cfg(test)]
mod seamline_tests {
    #[test]
    fn a_server_before_seamline_is_updated_by_hand() {
        assert!(!super::updates_itself("0.4.6"));
        assert!(super::updates_itself("0.5.0"));
        assert!(super::updates_itself("0.6.1"));
    }
}
