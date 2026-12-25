//! An organization's contacts kept in a mailbox (mockup 69d, D-237): the sign-in, sealed in
//! the admins' space of the organization (any admin's Cleis syncs), the folders linked and the
//! sync itself (`cleis_core::mailbox::plan`, carried out here).

use crate::app::{Session, SocleApp};
use crate::cloud::{self, Cloud, Endpoints};
use crate::i18n::tr;
use cleis_core::mailbox::{
    FolderLink, GRAPH_SELECT, Linked, MAILBOX_ID, MY_CONTACTS, Mailbox, PEOPLE_FIELDS,
    PEOPLE_UPDATE, Remote, Service, Step, from_graph, from_people, plan, take_fields, to_graph,
    to_people,
};
use cleis_core::{Contact, ContactId, EventId, SpaceId};
use gpui_kit::Context;
use gpui_kit::prelude::*;
use std::collections::BTreeMap;

pub const MS_SCOPES: &str = "openid profile email offline_access User.Read Contacts.ReadWrite";
/// Mockup 73d: the work account's sign-in, with a shared mailbox's contacts and calendars.
pub const MS_WORK_SCOPES: &str =
    "openid profile email offline_access User.Read Contacts.ReadWrite Contacts.ReadWrite.Shared";

/// The access a mailbox was signed in with: 73d's (a tenant read) or 69d's.
pub fn scopes_of(m: &Mailbox) -> &'static str {
    match m.service {
        Service::Outlook if !m.tenant.is_empty() => MS_WORK_SCOPES,
        Service::Outlook => MS_SCOPES,
        Service::Google => GOOGLE_SCOPES,
    }
}
pub const GOOGLE_SCOPES: &str = "openid email https://www.googleapis.com/auth/contacts";

pub fn cloud_of(s: Service) -> Cloud {
    match s {
        Service::Outlook => Cloud::Microsoft,
        Service::Google => Cloud::Google,
    }
}

/// People's host (the tests' stand-in serves both).
fn people(api: &str) -> String {
    if api == cloud::Endpoints::official(Cloud::Google).api {
        "https://people.googleapis.com".into()
    } else {
        api.trim_end_matches('/').to_owned()
    }
}

/// What the page shows while a mailbox is connected or its folders read.
#[derive(Default)]
pub struct MailboxUi {
    /// `connect`, `link`: the menu open.
    pub menu: Option<&'static str>,
    pub busy: bool,
    pub error: Option<String>,
}

/// The mailbox of the organization shown, if this vault opens it (an admin).
pub fn of_shown(s: &Session) -> Option<Mailbox> {
    let o = s.org.as_ref()?;
    s.vault
        .mailboxes()
        .ok()?
        .into_iter()
        .find(|m| o.hidden.contains(&m.space))
}

/// The organization's contacts folders a mailbox folder can be linked to (Uncategorized first).
pub fn org_folders(s: &Session) -> Vec<cleis_store::SpaceInfo> {
    let Some(o) = s.org.as_ref() else {
        return vec![];
    };
    let key = o.m.key();
    let mut out: Vec<_> = s
        .spaces
        .iter()
        .filter(|sp| sp.for_contacts && s.org_of(sp.id).is_some_and(|x| x.m.key() == key))
        .cloned()
        .collect();
    out.sort_by_key(|sp| (!sp.unfiled, cleis_core::text::fold(&sp.name)));
    out
}

/// One call of the mailbox's API.
fn call(
    m: &Mailbox,
    method: &str,
    url: &str,
    body: Option<&serde_json::Value>,
) -> Result<serde_json::Value, String> {
    match m.service {
        Service::Outlook => cloud::graph(method, url, &m.token, body).map(|r| r.1),
        Service::Google => cloud::google(method, url, &m.token, body).map(|r| r.1),
    }
}

/// The token renewed when it is about to end.
fn fresh(m: &mut Mailbox, e: &Endpoints) -> Result<(), String> {
    if m.refresh.is_empty() || m.expires - cleis_core::now() > 120 {
        return Ok(());
    }
    let g = match m.service {
        Service::Outlook => cloud::refresh_scoped(e, &m.refresh, scopes_of(m))?,
        Service::Google => cloud::refresh_google(e, &m.refresh)?,
    };
    m.token = g.token;
    if !g.refresh.is_empty() {
        m.refresh = g.refresh;
    }
    m.expires = g.expires;
    Ok(())
}

/// The mailbox's folders: (id, name); the default one first (id empty for Outlook).
pub fn folders(m: &Mailbox) -> Result<Vec<(String, String)>, String> {
    let api = m.api.trim_end_matches('/');
    let mut out = vec![];
    match m.service {
        Service::Outlook => {
            out.push((String::new(), "Contacts".to_owned()));
            let base = m.base();
            let v = call(
                m,
                "GET",
                &format!("{api}{base}/contactFolders?$top=200"),
                None,
            )?;
            for f in v["value"].as_array().into_iter().flatten() {
                out.push((
                    f["id"].as_str().unwrap_or_default().to_owned(),
                    f["displayName"].as_str().unwrap_or_default().to_owned(),
                ));
            }
        }
        Service::Google => {
            out.push((MY_CONTACTS.to_owned(), "Contacts".to_owned()));
            let url = format!("{}/v1/contactGroups?pageSize=1000", people(api));
            let v = call(m, "GET", &url, None)?;
            for g in v["contactGroups"].as_array().into_iter().flatten() {
                if g["groupType"].as_str() == Some("USER_CONTACT_GROUP") {
                    out.push((
                        g["resourceName"].as_str().unwrap_or_default().to_owned(),
                        g["name"].as_str().unwrap_or_default().to_owned(),
                    ));
                }
            }
        }
    }
    Ok(out)
}

/// The folder named `name` in the mailbox (made when missing); the default one for
/// Uncategorized.
fn folder_for(m: &Mailbox, name: &str, unfiled: bool) -> Result<(String, String), String> {
    let all = folders(m)?;
    if unfiled {
        return Ok(all[0].clone());
    }
    let fold = cleis_core::text::fold(name);
    if let Some(f) = all
        .iter()
        .skip(1)
        .find(|(_, n)| cleis_core::text::fold(n) == fold)
    {
        return Ok(f.clone());
    }
    let api = m.api.trim_end_matches('/');
    match m.service {
        Service::Outlook => {
            let v = call(
                m,
                "POST",
                &format!("{api}{}/contactFolders", m.base()),
                Some(&serde_json::json!({ "displayName": name })),
            )?;
            Ok((v["id"].as_str().unwrap_or_default().to_owned(), name.into()))
        }
        Service::Google => {
            let v = call(
                m,
                "POST",
                &format!("{}/v1/contactGroups", people(api)),
                Some(&serde_json::json!({ "contactGroup": { "name": name } })),
            )?;
            Ok((
                v["resourceName"].as_str().unwrap_or_default().to_owned(),
                name.into(),
            ))
        }
    }
}

/// The contacts of a mailbox folder.
fn remotes(m: &Mailbox, folder: &str) -> Result<Vec<Remote>, String> {
    let api = m.api.trim_end_matches('/');
    let mut out = vec![];
    match m.service {
        Service::Outlook => {
            let me = m.base();
            let base = if folder.is_empty() {
                format!("{api}{me}/contacts")
            } else {
                format!("{api}{me}/contactFolders/{folder}/contacts")
            };
            let mut url = format!("{base}?$top=999&$select={GRAPH_SELECT}");
            for _ in 0..500 {
                let v = call(m, "GET", &url, None)?;
                out.extend(v["value"].as_array().into_iter().flatten().map(from_graph));
                match v["@odata.nextLink"].as_str() {
                    Some(n) => url = n.to_owned(),
                    None => break,
                }
            }
        }
        Service::Google => {
            let base = format!(
                "{}/v1/people/me/connections?pageSize=1000&personFields={PEOPLE_FIELDS}",
                people(api)
            );
            let mut url = base.clone();
            for _ in 0..500 {
                let v = call(m, "GET", &url, None)?;
                out.extend(
                    v["connections"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(from_people)
                        .filter(|r| {
                            r.groups.iter().any(|g| g == folder)
                                || (folder == MY_CONTACTS && r.groups.is_empty())
                        }),
                );
                match v["nextPageToken"].as_str() {
                    Some(n) if !n.is_empty() => url = format!("{base}&pageToken={n}"),
                    _ => break,
                }
            }
        }
    }
    Ok(out)
}

/// Writes a Cleis contact in the mailbox (`remote`: over that one); gives its id and stamp.
fn write(
    m: &Mailbox,
    folder: &str,
    c: &Contact,
    remote: Option<(&str, &str)>,
) -> Result<(String, String), String> {
    let api = m.api.trim_end_matches('/');
    match m.service {
        Service::Outlook => {
            let body = to_graph(c);
            let me = m.base();
            let v = match remote {
                Some((id, _)) => {
                    call(m, "PATCH", &format!("{api}{me}/contacts/{id}"), Some(&body))?
                }
                None if folder.is_empty() => {
                    call(m, "POST", &format!("{api}{me}/contacts"), Some(&body))?
                }
                None => call(
                    m,
                    "POST",
                    &format!("{api}{me}/contactFolders/{folder}/contacts"),
                    Some(&body),
                )?,
            };
            Ok((
                v["id"].as_str().unwrap_or_default().to_owned(),
                v["changeKey"].as_str().unwrap_or_default().to_owned(),
            ))
        }
        Service::Google => {
            let mut body = to_people(c, folder);
            let v = match remote {
                Some((id, stamp)) => {
                    body["etag"] = serde_json::json!(stamp);
                    body["resourceName"] = serde_json::json!(id);
                    call(
                        m,
                        "PATCH",
                        &format!(
                            "{}/v1/{id}:updateContact?updatePersonFields={PEOPLE_UPDATE}&personFields={PEOPLE_FIELDS}",
                            people(api)
                        ),
                        Some(&body),
                    )?
                }
                None => call(
                    m,
                    "POST",
                    &format!(
                        "{}/v1/people:createContact?personFields={PEOPLE_FIELDS}",
                        people(api)
                    ),
                    Some(&body),
                )?,
            };
            Ok((
                v["resourceName"].as_str().unwrap_or_default().to_owned(),
                v["etag"].as_str().unwrap_or_default().to_owned(),
            ))
        }
    }
}

fn delete(m: &Mailbox, remote: &str) -> Result<(), String> {
    let api = m.api.trim_end_matches('/');
    let url = match m.service {
        Service::Outlook => format!("{api}{}/contacts/{remote}", m.base()),
        Service::Google => format!("{}/v1/{remote}:deleteContact", people(api)),
    };
    call(m, "DELETE", &url, None).map(|_| ())
}

/// What a sync brings back to the vault, for one folder.
#[derive(Default)]
struct LinkOut {
    links: BTreeMap<ContactId, Linked>,
    add: Vec<(String, String, Contact)>,
    /// (contact, its remote id, stamp, the mailbox's fields, set the Cleis version aside).
    take: Vec<(ContactId, String, String, Contact, bool)>,
    trash: Vec<ContactId>,
    /// The mailbox's version set aside on a Cleis contact sent over it.
    kept: Vec<(ContactId, Contact)>,
}

/// The sync's network part (off the interface thread).
fn run(
    mut m: Mailbox,
    locals: Vec<Vec<Contact>>,
    e: Endpoints,
) -> Result<(Mailbox, Vec<LinkOut>), String> {
    fresh(&mut m, &e)?;
    let mut outs = vec![];
    if !m.contacts_on {
        return Ok((m, outs));
    }
    for (link, mine) in m.folders.iter().zip(&locals) {
        let theirs = remotes(&m, &link.remote)?;
        let mut out = LinkOut {
            links: link.links.clone(),
            ..Default::default()
        };
        for step in plan(link, mine, &theirs, m.write) {
            match step {
                Step::Keep { id, linked } => match linked {
                    Some(l) => {
                        out.links.insert(id, l);
                    }
                    None => {
                        out.links.remove(&id);
                    }
                },
                Step::Take {
                    id,
                    remote,
                    stamp,
                    both,
                } => {
                    if let Some(r) = theirs.iter().find(|r| r.id == remote) {
                        out.take.push((id, remote, stamp, r.contact.clone(), both));
                    }
                }
                Step::Add {
                    remote,
                    stamp,
                    contact,
                } => {
                    out.links.retain(|_, l| l.remote != remote);
                    out.add.push((remote, stamp, *contact));
                }
                Step::Trash { id } => {
                    out.links.remove(&id);
                    out.trash.push(id);
                }
                Step::Create { id } => {
                    if let Some(c) = mine.iter().find(|c| c.id == id) {
                        let (remote, stamp) = write(&m, &link.remote, c, None)?;
                        out.links.insert(
                            id,
                            Linked {
                                remote,
                                stamp,
                                local: c.updated,
                            },
                        );
                    }
                }
                Step::Send {
                    id,
                    remote,
                    stamp,
                    both,
                } => {
                    if both && let Some(r) = theirs.iter().find(|r| r.id == remote) {
                        out.kept.push((id, r.contact.clone()));
                    }
                    if let Some(c) = mine.iter().find(|c| c.id == id) {
                        let (_, stamp) = write(&m, &link.remote, c, Some((&remote, &stamp)))?;
                        out.links.insert(
                            id,
                            Linked {
                                remote,
                                stamp,
                                local: c.updated,
                            },
                        );
                    }
                }
                Step::Delete { remote } => {
                    delete(&m, &remote)?;
                    out.links.retain(|_, l| l.remote != remote);
                }
            }
        }
        outs.push(out);
    }
    Ok((m, outs))
}

/// Who syncs, as shown under the mailbox ("Lea Martin's computer").
fn syncer(s: &Session) -> String {
    let me = crate::screens::profile::effective(s).name;
    crate::trf!(
        "{}'s computer",
        if me.is_empty() {
            crate::org::device_name()
        } else {
            me
        }
    )
}

/// 15/12/2026 (request of 17:01): a mailbox's calendars are no longer read (Graph does not
/// serve a shared mailbox's calendars to Cleis); the events read before (`mbox:…`) are taken
/// out of the organization's calendar. Gives whether anything went.
pub fn drop_mailbox_events(s: &mut Session) -> bool {
    // From the vault: the list shown has left them out already (`agenda_org::reload`).
    let gone: Vec<EventId> = s
        .vault
        .events()
        .unwrap_or_default()
        .iter()
        .filter(|e| {
            e.outside
                .as_ref()
                .is_some_and(|r| cleis_core::mailbox::is_mailbox_calendar(&r.calendar))
        })
        .map(|e| e.id)
        .collect();
    for id in &gone {
        let _ = s.vault.purge_event(*id);
    }
    s.travail.events.retain(|e| !gone.contains(&e.id));
    !gone.is_empty()
}

impl SocleApp {
    /// Connect a mailbox (mockup 69d): the provider's page in the browser, then the mailbox
    /// kept in the admins' space of the organization shown.
    pub fn mailbox_connect(&mut self, service: Service, cx: &mut Context<Self>) {
        let c = cloud_of(service);
        let e = self.cloud_hosts.of(c).clone();
        if let Some(s) = self.session() {
            s.mailbox.menu = None;
        }
        if !e.usable(c) {
            self.toast(tr("Not available in this build"), cx);
            return;
        }
        // D-250: everything Cleis can use, asked at once.
        let pending = match cloud::prepare_scoped(c, &e, c.scopes()) {
            Ok(p) => p,
            Err(err) => {
                self.toast(err, cx);
                return;
            }
        };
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
        if let Some(s) = self.session() {
            s.mailbox.busy = true;
            s.mailbox.error = None;
        }
        let api = e.api.clone();
        let task = cx.background_spawn(async move {
            let g = cloud::finish(pending)?;
            let account = match service {
                Service::Outlook => {
                    let (_, me) = cloud::graph("GET", &format!("{api}/me"), &g.token, None)?;
                    me["mail"]
                        .as_str()
                        .or(me["userPrincipalName"].as_str())
                        .map(str::to_owned)
                        .unwrap_or(g.account.clone())
                }
                Service::Google => g.account.clone(),
            };
            Ok::<_, String>((g, account, api))
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| {
                app.in_org(&key, |app| match r {
                    Ok((g, account, api)) => app.mailbox_adopt(service, g, account, api, cx),
                    Err(e) => {
                        if let Some(s) = app.session() {
                            s.mailbox.busy = false;
                            s.mailbox.error = (e != "Cancelled").then_some(e);
                        }
                        cx.notify();
                    }
                });
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn mailbox_adopt(
        &mut self,
        service: Service,
        g: cloud::Grant,
        account: String,
        api: String,
        cx: &mut Context<Self>,
    ) {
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
        let m = Mailbox {
            id: MAILBOX_ID.into(),
            space,
            service,
            account,
            api,
            token: g.token,
            refresh: g.refresh,
            expires: g.expires,
            write: false,
            folders: vec![],
            updated: cleis_core::now(),
            contacts_on: true,
            ..Default::default()
        };
        let _ = s.vault.put_mailbox(&m);
        s.mailbox = Default::default();
        cx.notify();
    }

    /// Changes the mailbox of the organization shown.
    pub fn mailbox_with(&mut self, f: impl FnOnce(&mut Mailbox), cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(mut m) = of_shown(s) else { return };
        f(&mut m);
        m.updated = cleis_core::now();
        let _ = s.vault.put_mailbox(&m);
        cx.notify();
    }

    /// Disconnect: the sign-in forgotten, the contacts left as they are on both sides.
    pub fn mailbox_disconnect(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if let Some(m) = of_shown(s) {
            let _ = s.vault.purge_mailbox(m.space, &m.id);
        }
        s.mailbox = Default::default();
        cx.notify();
    }

    /// Link a folder: the mailbox's folder of the same name (made when missing), its default
    /// one for Uncategorized.
    pub fn mailbox_link(&mut self, space: SpaceId, cx: &mut Context<Self>) {
        self.mailbox_link_all(vec![space], cx);
    }

    /// Links several folders at once (mockup 73d: Contacts → Organization contacts links every
    /// folder of the organization), then syncs.
    pub fn mailbox_link_all(&mut self, spaces: Vec<SpaceId>, cx: &mut Context<Self>) {
        if self.contacts_en_essai(cx) {
            return;
        }
        let Some(s) = self.session() else { return };
        let Some(m) = of_shown(s) else { return };
        let infos: Vec<_> = spaces
            .iter()
            .filter_map(|sp| s.spaces.iter().find(|x| x.id == *sp).cloned())
            .collect();
        if infos.is_empty() {
            return;
        }
        let Some(key) = s.org.as_ref().map(|o| o.m.key()) else {
            return;
        };
        s.mailbox.menu = None;
        s.mailbox.busy = true;
        let e = self.cloud_hosts.of(cloud_of(m.service)).clone();
        let task = cx.background_spawn(async move {
            let mut m = m;
            fresh(&mut m, &e)?;
            let mut got = vec![];
            for info in &infos {
                got.push((info.id, folder_for(&m, &info.name, info.unfiled)?));
            }
            Ok::<_, String>((m, got))
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| {
                app.in_org(&key, |app| {
                    let Some(s) = app.session() else { return };
                    s.mailbox.busy = false;
                    match r {
                        Ok((fresh, got)) => {
                            app.mailbox_with(
                                |m| {
                                    m.token = fresh.token;
                                    m.refresh = fresh.refresh;
                                    m.expires = fresh.expires;
                                    for (space, (remote, name)) in got {
                                        m.folders.retain(|f| f.space != space);
                                        m.folders.push(FolderLink {
                                            space,
                                            remote,
                                            remote_name: name,
                                            links: BTreeMap::new(),
                                            from: String::new(),
                                        });
                                    }
                                },
                                cx,
                            );
                            app.mailbox_sync(cx);
                        }
                        Err(e) => {
                            s.mailbox.error = Some(e);
                            cx.notify();
                        }
                    }
                });
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn mailbox_unlink(&mut self, space: SpaceId, cx: &mut Context<Self>) {
        self.mailbox_with(|m| m.folders.retain(|f| f.space != space), cx);
    }

    /// Whether the mailbox of the organization shown is due (every few minutes, any admin).
    pub fn mailbox_due(&self) -> bool {
        let crate::app::Phase::Main(s) = &self.phase else {
            return false;
        };
        if self.demo || self.no_shortcuts || s.mailbox.busy || s.essai {
            return false;
        }
        let Some(o) = s.org.as_ref() else {
            return false;
        };
        if o.hidden.is_empty() || o.pin.is_some() {
            return false;
        }
        // 15/12/2026: one admin's computer syncs, the one that did last; another takes over
        // when it has been silent three rounds. (Every admin's Cleis wrote the mailbox's record
        // at once: the server kept one and refused the others, "refused by your role".)
        let me = syncer(s);
        of_shown(s).is_some_and(|m| {
            let since = cleis_core::now() - m.last_at;
            m.contacts_on
                && !m.folders.is_empty()
                && since >= cleis_core::mailbox::EVERY_SECS
                && (m.last_by.is_empty()
                    || m.last_by == me
                    || since >= 3 * cleis_core::mailbox::EVERY_SECS)
        })
    }

    /// Organisation d'essai (D-60) : les vrais contacts d'une boîte n'y entrent pas, et les siens
    /// n'en sortent pas.
    fn contacts_en_essai(&mut self, cx: &mut Context<Self>) -> bool {
        let essai = self.session().is_some_and(|s| s.essai);
        if essai {
            self.toast("Organisation d'essai : contacts non synchronisés", cx);
        }
        essai
    }

    /// Syncs the mailbox of the organization shown with its folders.
    pub fn mailbox_sync(&mut self, cx: &mut Context<Self>) {
        if self.contacts_en_essai(cx) {
            return;
        }
        let Some(s) = self.session() else { return };
        let Some(m) = of_shown(s) else { return };
        let Some(key) = s.org.as_ref().map(|o| o.m.key()) else {
            return;
        };
        let locals: Vec<Vec<Contact>> = m
            .folders
            .iter()
            .map(|f| {
                s.contacts
                    .iter()
                    .filter(|c| c.space == f.space)
                    .cloned()
                    .collect()
            })
            .collect();
        s.mailbox.busy = true;
        s.mailbox.error = None;
        let e = self.cloud_hosts.of(cloud_of(m.service)).clone();
        let task = cx.background_spawn(async move { run(m, locals, e) });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| {
                app.in_org(&key, |app| app.mailbox_synced(r, cx));
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    #[allow(clippy::type_complexity)]
    fn mailbox_synced(
        &mut self,
        r: Result<(Mailbox, Vec<LinkOut>), String>,
        cx: &mut Context<Self>,
    ) {
        let by = self.session().map(|s| syncer(s)).unwrap_or_default();
        let Some(s) = self.session() else { return };
        s.mailbox.busy = false;
        let Some(mut now) = of_shown(s) else { return };
        let (m, outs) = match r {
            Ok(x) => x,
            Err(e) => {
                now.last_error = Some(e.clone());
                now.last_at = cleis_core::now();
                now.updated = cleis_core::now();
                let _ = s.vault.put_mailbox(&now);
                s.mailbox.error = Some(e);
                cx.notify();
                return;
            }
        };
        let at = cleis_core::now();
        let mut changed = false;
        let cals_changed = drop_mailbox_events(s);
        let mut folders = m.folders.clone();
        for (link, out) in folders.iter_mut().zip(outs) {
            let mut links = out.links;
            for (remote, stamp, mut c) in out.add {
                c.id = ContactId::new();
                c.space = link.space;
                c.created = at;
                c.updated = at;
                if s.vault.put_contact(&c).is_ok() {
                    links.insert(
                        c.id,
                        Linked {
                            remote,
                            stamp,
                            local: at,
                        },
                    );
                    changed = true;
                }
            }
            let source = match m.service {
                Service::Outlook => "Outlook",
                Service::Google => "Google",
            };
            for (id, from) in out.kept {
                let Some(mut c) = s.contacts.iter().find(|c| c.id == id).cloned() else {
                    continue;
                };
                c.set_aside(&from, source);
                let mut l = links.get(&id).cloned().unwrap_or_default();
                if s.vault.put_contact(&c).is_ok() {
                    // The version set aside is not a change to send.
                    l.local = c.updated;
                    links.insert(id, l);
                    changed = true;
                }
            }
            for (id, remote, stamp, from, both) in out.take {
                let Some(mut c) = s.contacts.iter().find(|c| c.id == id).cloned() else {
                    continue;
                };
                if both {
                    let mine = c.clone();
                    c.set_aside(&mine, "Cleis");
                }
                take_fields(&mut c, &from);
                // D-242: Outlook's categories are the labels.
                if m.service == Service::Outlook {
                    c.labels.clone_from(&from.labels);
                }
                c.updated = at;
                if s.vault.put_contact(&c).is_ok() {
                    links.insert(
                        id,
                        Linked {
                            remote,
                            stamp,
                            local: at,
                        },
                    );
                    changed = true;
                }
            }
            for id in out.trash {
                if s.vault.delete_contact(id).is_ok() {
                    changed = true;
                }
            }
            link.links = links;
        }
        // The folders as they are now (one unlinked meanwhile stays unlinked).
        now.folders = now
            .folders
            .iter()
            .map(|f| {
                folders
                    .iter()
                    .find(|x| x.space == f.space)
                    .cloned()
                    .unwrap_or_else(|| f.clone())
            })
            .collect();
        now.token = m.token;
        now.refresh = m.refresh;
        now.expires = m.expires;
        now.last_at = at;
        now.last_by = by;
        now.last_error = None;
        now.updated = at;
        let _ = s.vault.put_mailbox(&now);
        if changed {
            let _ = crate::app::reload(s);
        }
        if changed || cals_changed {
            self.org_sync(None, cx);
        }
        cx.notify();
    }
}
