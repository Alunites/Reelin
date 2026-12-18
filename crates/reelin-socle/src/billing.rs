//! Billing (lot 70, D-245): the records of the organization shown, who sees what, saving with
//! Ctrl+Z, and the figures an admin computes for the others. The model and the computations are
//! in `reelin_core::facturation`; the screens in `screens/billing.rs` and its neighbours.

use crate::app::{CleisApp, Session};
use cleis_core::{ContactId, MemberId, PageId, SpaceId};
use cleis_store::SpaceInfo;
use gpui_kit::Context;
use reelin_core::facturation::*;
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Every Billing record this vault opens, of every organization.
#[derive(Default)]
pub struct Billing {
    /// The Billing spaces this vault opens (taken out of `s.spaces`: never in the Vault).
    pub spaces: Vec<SpaceInfo>,
    pub markers: Vec<Marker>,
    pub settings: Vec<Settings>,
    pub rates: Vec<Rates>,
    pub costs: Vec<Costs>,
    pub quotes: Vec<Quote>,
    pub invoices: Vec<Invoice>,
    pub purchases: Vec<Purchase>,
    pub projects: Vec<ProjectBill>,
    pub shared: Vec<Shared>,
    /// Reelin : les commandes fournisseurs (D-38).
    pub orders: Vec<crate::commandes::Commande>,
    /// Reelin : le catalogue des activités (dossiers, codes, coûts, historique ; D-43).
    pub catalogue: Vec<crate::catalogue::Catalogue>,
    /// Reelin : statuts, bases et coefficients du coût des personnes (D-50).
    pub couts: Vec<crate::couts::CoutsPersonnes>,
    /// Reelin : les émissions de factures commencées (D-57, A6).
    pub emissions: Vec<reelin_core::numerotation::Emission>,
    /// Les émissions en attente ont été reprises depuis l'ouverture.
    pub repris: bool,
    /// Ctrl+Z in the Billing tab: the records as they were before each change.
    pub undo: Vec<Step>,
    pub redo: Vec<Step>,
    pub ui: crate::screens::billing::BillingUi,
}

/// A record as it was (`None`: it did not exist).
#[derive(Clone)]
pub struct Was {
    pub kind: &'static str,
    pub id: String,
    pub space: SpaceId,
    pub before: Option<String>,
}

#[derive(Clone, Default)]
pub struct Step {
    pub records: Vec<Was>,
    /// What it was, said in the message ("Quote D-2027-041").
    pub what: String,
}

/// A Billing record kind.
pub trait Rec: Serialize + DeserializeOwned + Clone + PartialEq {
    const KIND: &'static str;
    fn key(&self) -> String;
    fn space(&self) -> SpaceId;
    fn touch(&mut self, at: i64);
    fn list(b: &Billing) -> &Vec<Self>;
    fn list_mut(b: &mut Billing) -> &mut Vec<Self>;
}

macro_rules! rec {
    ($t:ty, $kind:literal, $field:ident, |$r:ident| $key:expr) => {
        impl Rec for $t {
            const KIND: &'static str = $kind;
            fn key(&self) -> String {
                let $r = self;
                $key
            }
            fn space(&self) -> SpaceId {
                self.space.c()
            }
            fn touch(&mut self, at: i64) {
                self.updated = at;
            }
            fn list(b: &Billing) -> &Vec<Self> {
                &b.$field
            }
            fn list_mut(b: &mut Billing) -> &mut Vec<Self> {
                &mut b.$field
            }
        }
    };
}

rec!(Settings, "bset", settings, |_r| "main".into());
rec!(Rates, "brates", rates, |_r| "main".into());
rec!(Costs, "bcosts", costs, |_r| "main".into());
rec!(Shared, "bshared", shared, |_r| "main".into());
rec!(Marker, "bspace", markers, |_r| "main".into());
rec!(Quote, "bquote", quotes, |r| r.id.to_string());
rec!(Invoice, "binvoice", invoices, |r| r.id.to_string());
rec!(Purchase, "bpurchase", purchases, |r| r.id.to_string());
rec!(ProjectBill, "bproj", projects, |r| r.page.to_string());
rec!(crate::catalogue::Catalogue, "r.catalog", catalogue, |_r| {
    "main".into()
});
rec!(crate::couts::CoutsPersonnes, "r.costs", couts, |_r| "main"
    .into());

impl Rec for reelin_core::numerotation::Emission {
    const KIND: &'static str = "r.emission";
    fn key(&self) -> String {
        self.id.clone()
    }
    fn space(&self) -> SpaceId {
        self.space.c()
    }
    fn touch(&mut self, at: i64) {
        self.modifie = at;
    }
    fn list(b: &Billing) -> &Vec<Self> {
        &b.emissions
    }
    fn list_mut(b: &mut Billing) -> &mut Vec<Self> {
        &mut b.emissions
    }
}

/// Enregistre une émission sans pas d'annulation (elle ne s'annule pas).
pub fn ecrire_emission(
    s: &mut Session,
    e: reelin_core::numerotation::Emission,
) -> Result<(), String> {
    write(s, e)
}

/// L'émission commencée d'une facture (D-57, A6).
pub fn emission(s: &Session, facture: DocId) -> Option<&reelin_core::numerotation::Emission> {
    in_space::<reelin_core::numerotation::Emission>(s, space(s)).find(|e| e.facture == facture)
}

fn load<R: Rec>(s: &mut Session) {
    let v: Vec<R> = s.vault.bills(R::KIND).unwrap_or_default();
    *R::list_mut(&mut s.billing) = v;
}

/// Takes the Billing spaces out of the vault's spaces (they are never listed in the Vault).
pub fn take_spaces(s: &mut Session) {
    let (bill, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut s.spaces)
        .into_iter()
        .partition(|sp| sp.billing);
    s.spaces = rest;
    s.billing.spaces = bill;
}

/// Reads every Billing record this vault opens.
pub fn reload(s: &mut Session) {
    load::<Settings>(s);
    load::<Rates>(s);
    load::<Costs>(s);
    load::<Shared>(s);
    load::<Marker>(s);
    load::<Quote>(s);
    load::<Invoice>(s);
    load::<Purchase>(s);
    load::<ProjectBill>(s);
    load::<crate::catalogue::Catalogue>(s);
    load::<crate::couts::CoutsPersonnes>(s);
    load::<reelin_core::numerotation::Emission>(s);
    crate::commandes::charger(s);
}

// ------------------------------------------------------------------ scope

/// The key of the organization shown.
fn org_key(s: &Session) -> Option<String> {
    s.org.as_ref().map(|o| o.m.key())
}

pub fn of_shown(s: &Session, space: SpaceId) -> bool {
    let shown = org_key(s);
    shown.is_some() && s.org_of(space).map(|o| o.m.key()) == shown
}

/// The Billing space of the organization shown, when this vault opens it: the Billing tab is
/// for its members only.
pub fn space(s: &Session) -> Option<SpaceId> {
    s.billing
        .spaces
        .iter()
        .find(|sp| of_shown(s, sp.id))
        .map(|sp| sp.id)
}

/// The Billing space the organization shown has, opened here or not (its marker).
pub fn known_space(s: &Session) -> Option<SpaceId> {
    space(s).or_else(|| {
        s.billing
            .markers
            .iter()
            .find(|m| of_shown(s, m.space.c()))
            .map(|m| m.billing.c())
    })
}

/// Whether the Billing tab may be offered: a member of the Billing space, or an admin who can
/// make it (none yet).
pub fn offered(s: &Session) -> bool {
    space(s).is_some()
        || s.org
            .as_ref()
            .is_some_and(|o| o.can(cleis_core::org::Perm::Manage) && known_space(s).is_none())
}

/// The admins' space of the organization shown, when this vault opens it.
pub fn admin_space(s: &Session) -> Option<SpaceId> {
    let o = s.org.as_ref()?;
    o.hidden
        .iter()
        .find(|sp| s.vault.space_key(**sp).is_some())
        .copied()
}

pub fn is_admin(s: &Session) -> bool {
    s.org
        .as_ref()
        .is_some_and(|o| o.can(cleis_core::org::Perm::Manage))
}

pub fn me(s: &Session) -> Option<MemberId> {
    s.org.as_ref().and_then(|o| o.me()).map(|m| m.id)
}

fn in_space<'a, R: Rec + 'a>(
    s: &'a Session,
    space: Option<SpaceId>,
) -> impl Iterator<Item = &'a R> {
    R::list(&s.billing)
        .iter()
        .filter(move |r| Some(r.space()) == space)
}

/// The company's settings; until saved once, the defaults with the organization's name.
pub fn settings(s: &Session) -> Settings {
    let sp = space(s);
    in_space::<Settings>(s, sp)
        .next()
        .cloned()
        .unwrap_or_else(|| Settings {
            space: sp.unwrap_or_default().r(),
            legal_name: s.org.as_ref().map(|o| o.m.name.clone()).unwrap_or_default(),
            ..Default::default()
        })
}

/// The catalog; until saved once, the one a new Billing space starts with.
pub fn rates(s: &Session) -> Rates {
    let sp = space(s);
    in_space::<Rates>(s, sp)
        .next()
        .cloned()
        .unwrap_or_else(|| default_rates(sp.unwrap_or_default()))
}

/// Each person's cost: admins only (kept in the admins' space), or published by an admin when
/// Who sees what lets everyone see the day costs.
pub fn costs(s: &Session) -> Option<Costs> {
    if let Some(a) = admin_space(s) {
        return Some(
            in_space::<Costs>(s, Some(a))
                .next()
                .cloned()
                .unwrap_or(Costs {
                    space: a.r(),
                    ..Default::default()
                }),
        );
    }
    shared(s).and_then(|sh| sh.costs)
}

/// Reelin : statuts, bases et coefficients, dans l'espace des administrateurs (D-50).
pub fn couts_personnes(s: &Session) -> crate::couts::CoutsPersonnes {
    let Some(a) = admin_space(s) else {
        return Default::default();
    };
    in_space::<crate::couts::CoutsPersonnes>(s, Some(a))
        .next()
        .cloned()
        .unwrap_or(crate::couts::CoutsPersonnes {
            space: a.r(),
            ..Default::default()
        })
}

pub fn shared(s: &Session) -> Option<Shared> {
    in_space::<Shared>(s, space(s)).next().cloned()
}

pub fn quotes(s: &Session) -> Vec<&Quote> {
    in_space::<Quote>(s, space(s)).collect()
}
pub fn invoices(s: &Session) -> Vec<&Invoice> {
    in_space::<Invoice>(s, space(s)).collect()
}
pub fn purchases(s: &Session) -> Vec<&Purchase> {
    in_space::<Purchase>(s, space(s)).collect()
}
pub fn project_bill(s: &Session, page: PageId) -> Option<&ProjectBill> {
    in_space::<ProjectBill>(s, space(s)).find(|p| p.page == page.r())
}

pub fn quote(s: &Session, id: DocId) -> Option<&Quote> {
    in_space::<Quote>(s, space(s)).find(|q| q.id == id)
}
pub fn invoice(s: &Session, id: DocId) -> Option<&Invoice> {
    in_space::<Invoice>(s, space(s)).find(|q| q.id == id)
}
pub fn purchase(s: &Session, id: DocId) -> Option<&Purchase> {
    in_space::<Purchase>(s, space(s)).find(|q| q.id == id)
}

// ------------------------------------------------------------------ projects

/// A project of the Library seen by Billing.
#[derive(Clone)]
pub struct Project {
    pub page: PageId,
    pub name: String,
    pub no: String,
    pub client: Option<ContactId>,
    pub people: Vec<MemberId>,
    pub due: Option<i64>,
    /// Its status in the Library is Done.
    pub done: bool,
}

/// The projects of the organization's project tables (the Library's rows).
pub fn projects(s: &Session) -> Vec<Project> {
    use cleis_core::library::Cell;
    crate::screens::page_blocks::projects(s, "")
        .into_iter()
        .filter_map(|(page, name, _, no)| {
            let n = s.library.nodes.get(&page)?;
            // The Library's pages of this organization (or personal, for a vault without one).
            let sp = n.space;
            if s.org.is_some() && !of_shown(s, sp) {
                return None;
            }
            let table = n.meta.parent.and_then(|p| s.library.nodes.get(&p));
            let done = match (n.cells.get("status"), table) {
                (Some(c @ Cell::Choice(_)), Some(t)) => t
                    .fields
                    .iter()
                    .find(|f| f.id == "status")
                    .map(|f| {
                        let l = cleis_core::text::fold(&c.display(&f.kind));
                        l == "done" || l == "termine" || l == "fait"
                    })
                    .unwrap_or(false),
                _ => false,
            };
            Some(Project {
                page,
                name,
                no,
                client: match n.cells.get("client") {
                    Some(Cell::Contact(c)) => Some(*c),
                    _ => None,
                },
                people: match n.cells.get("people") {
                    Some(Cell::People(p)) => p.clone(),
                    _ => vec![],
                },
                due: match n.cells.get("due") {
                    Some(Cell::Date(d)) => Some(*d),
                    _ => None,
                },
                done,
            })
        })
        .collect()
}

/// The time counted on each project: its tasks and events (Calendar, 70f).
pub fn work_of(s: &Session, page: PageId) -> Vec<Work> {
    let st = settings(s);
    let done_only = rates(s).visibility.done_only;
    let mad = st.minutes_a_day();
    let mut w: Vec<Work> = s
        .agenda
        .tasks
        .iter()
        .filter(|t| t.page == Some(page))
        .flat_map(|t| task_work(t, mad, done_only))
        .collect();
    w.extend(
        s.agenda
            .events
            .iter()
            .filter(|e| e.page == Some(page) && e.outside.is_none())
            .flat_map(event_work),
    );
    w
}

/// A project's figures (70a, 70b).
pub fn figures_of(s: &Session, page: PageId) -> Figures {
    let st = settings(s);
    let r = rates(s);
    let c = costs(s);
    let sh = shared(s);
    let qs: Vec<&Quote> = quotes(s)
        .into_iter()
        .filter(|q| q.project == Some(page.r()))
        .collect();
    let inv: Vec<&Invoice> = invoices(s)
        .into_iter()
        .filter(|i| i.project == Some(page.r()))
        .collect();
    let pu: Vec<&Purchase> = purchases(s)
        .into_iter()
        .filter(|p| p.project == Some(page.r()))
        .collect();
    let key = page.to_string();
    let sp = sh.as_ref().and_then(|x| x.projects.get(&key));
    // Margins: admins; leads too, or everyone (Who sees what).
    let sees = sees_margin(s, page);
    figures(&Inputs {
        quotes: qs,
        invoices: inv,
        purchases: pu,
        work: work_of(s, page),
        rates: &r,
        settings: &st,
        costs: c.as_ref().filter(|_| is_admin(s)),
        shared: sp.filter(|_| sees),
        today: crate::screens::agenda::today(),
    })
}

/// The project's lead: its Billing lead, else the first person of the project.
pub fn lead_of(s: &Session, p: &Project) -> Option<MemberId> {
    project_bill(s, p.page)
        .and_then(|b| b.lead)
        .map(VersCleis::c)
        .or_else(|| p.people.first().copied())
}

/// Whether this member sees a project's net margin (70i).
pub fn sees_margin(s: &Session, page: PageId) -> bool {
    if is_admin(s) {
        return true;
    }
    match rates(s).visibility.margins {
        Who::Admins => false,
        Who::Everyone => true,
        Who::Some => projects(s)
            .iter()
            .find(|p| p.page == page)
            .is_some_and(|p| lead_of(s, p) == me(s) && me(s).is_some()),
    }
}

/// Whether this member sees the people's day costs (70i).
pub fn sees_costs(s: &Session) -> bool {
    is_admin(s) && admin_space(s).is_some() || rates(s).visibility.day_costs == Who::Everyone
}

/// Whether this member sees another's time (70i, Calendar's Time view).
pub fn sees_time_of(s: &Session, m: MemberId) -> bool {
    is_admin(s)
        || match rates(s).visibility.time {
            Who::Admins => false,
            Who::Some => me(s) == Some(m),
            Who::Everyone => true,
        }
}

/// A project's billing status (70a).
pub fn status_of(_s: &Session, p: &Project, f: &Figures) -> ProjectStatus {
    status(f, p.done)
}

// ------------------------------------------------------------------ the company's contacts

/// The contact as an invoice prints it (70g), kept when the document is issued.
pub fn party_of(s: &Session, c: Option<ContactId>) -> Party {
    let Some(c) = c.and_then(|id| s.contacts.iter().find(|x| x.id == id)) else {
        return Party::default();
    };
    let b = c.billing.clone().unwrap_or_default();
    let email = if b.invoice_email.trim().is_empty() {
        c.emails
            .first()
            .map(|e| e.value.clone())
            .unwrap_or_default()
    } else {
        b.invoice_email.clone()
    };
    let address = if b.billing_address.trim().is_empty() {
        b.head_office.clone()
    } else {
        b.billing_address.clone()
    };
    Party {
        contact: Some(c.id.r()),
        name: c.display_name(),
        legal_name: b.legal_name,
        siren: b.siren,
        vat_number: b.vat_number,
        address,
        delivery: b.delivery_address,
        email,
        person: String::new(),
        person_email: String::new(),
        purchase_order: String::new(),
    }
}

/// The clients: contacts of the projects, quotes and invoices, and companies with their SIREN.
pub fn clients(s: &Session) -> Vec<ContactId> {
    let mut v: Vec<ContactId> = projects(s).iter().filter_map(|p| p.client).collect();
    v.extend(
        quotes(s)
            .iter()
            .filter_map(|q| q.client.contact.map(VersCleis::c)),
    );
    v.extend(
        invoices(s)
            .iter()
            .filter_map(|q| q.client.contact.map(VersCleis::c)),
    );
    v.extend(s.contacts.iter().filter_map(|c| {
        c.billing
            .as_ref()
            .filter(|b| !b.siren.trim().is_empty() && b.rate_day.is_none() && b.rate_hour.is_none())
            .map(|_| c.id)
    }));
    v.sort();
    v.dedup();
    v.retain(|id| s.contacts.iter().any(|c| c.id == *id));
    v
}

/// The freelancers: contacts with a purchase rate, or in the costs as freelancers.
pub fn freelancers(s: &Session) -> Vec<ContactId> {
    let mut v: Vec<ContactId> = s
        .contacts
        .iter()
        .filter(|c| {
            c.billing
                .as_ref()
                .is_some_and(|b| b.rate_day.is_some() || b.rate_hour.is_some())
        })
        .map(|c| c.id)
        .collect();
    if let Some(c) = costs(s) {
        v.extend(
            c.people
                .iter()
                .filter(|p| p.kind == CostKind::Freelancer)
                .filter_map(|p| p.contact.map(VersCleis::c)),
        );
    }
    v.sort();
    v.dedup();
    v.retain(|id| s.contacts.iter().any(|c| c.id == *id));
    v
}

// ------------------------------------------------------------------ saving, Ctrl+Z

fn json<R: Rec>(r: &R) -> String {
    serde_json::to_string(r).unwrap_or_default()
}

/// What a record was before a change, for Ctrl+Z.
pub fn was<R: Rec>(s: &Session, key: &str, space: SpaceId) -> Was {
    Was {
        kind: R::KIND,
        id: key.to_owned(),
        space,
        before: R::list(&s.billing)
            .iter()
            .find(|r| r.key() == key && r.space() == space)
            .map(json),
    }
}

/// Writes a record (dated now) and keeps it in the session; no step (the caller makes one).
pub fn write<R: Rec>(s: &mut Session, mut r: R) -> Result<(), String> {
    r.touch(cleis_core::now());
    let (key, space) = (r.key(), r.space());
    if R::KIND.starts_with("r.") {
        // Reelin : ses sortes passent par le coffre comme celles de la facturation.
        s.vault.put_reelin(
            R::KIND,
            &format!("{key}-{space}"),
            space,
            cleis_core::now(),
            &r,
        )
    } else {
        s.vault
            .put_bill(R::KIND, &key, space, cleis_core::now(), &r)
    }
    .map_err(|e| e.to_string())?;
    let list = R::list_mut(&mut s.billing);
    match list
        .iter()
        .position(|x| x.key() == key && x.space() == space)
    {
        Some(i) => list[i] = r,
        None => list.push(r),
    }
    Ok(())
}

fn erase<R: Rec>(s: &mut Session, key: &str, space: SpaceId) -> Result<(), String> {
    if R::KIND.starts_with("r.") {
        s.vault.purge_reelin(R::KIND, &format!("{key}-{space}"))
    } else {
        s.vault.purge_bill(R::KIND, key, space)
    }
    .map_err(|e| e.to_string())?;
    R::list_mut(&mut s.billing).retain(|x| !(x.key() == key && x.space() == space));
    Ok(())
}

fn push(s: &mut Session, step: Step) {
    if step.records.is_empty() {
        return;
    }
    s.billing.redo.clear();
    s.billing.undo.push(step);
    if s.billing.undo.len() > 100 {
        s.billing.undo.remove(0);
    }
}

/// Saves a record as one Ctrl+Z step.
pub fn save<R: Rec>(s: &mut Session, r: R, what: &str) -> Result<(), String> {
    let w = was::<R>(s, &r.key(), r.space());
    if w.before.as_deref() == Some(json(&r).as_str()) {
        return Ok(());
    }
    write(s, r)?;
    push(
        s,
        Step {
            records: vec![w],
            what: what.to_owned(),
        },
    );
    Ok(())
}

/// Saves several records as one Ctrl+Z step.
pub fn save_all(
    s: &mut Session,
    f: impl FnOnce(&mut Session, &mut Vec<Was>) -> Result<(), String>,
    what: &str,
) -> Result<(), String> {
    let mut ws = vec![];
    let r = f(s, &mut ws);
    push(
        s,
        Step {
            records: ws,
            what: what.to_owned(),
        },
    );
    r
}

/// Inside `save_all`: one more record.
pub fn also<R: Rec>(s: &mut Session, ws: &mut Vec<Was>, r: R) -> Result<(), String> {
    if !ws
        .iter()
        .any(|w| w.kind == R::KIND && w.id == r.key() && w.space == r.space())
    {
        ws.push(was::<R>(s, &r.key(), r.space()));
    }
    write(s, r)
}

/// Deletes a record as one Ctrl+Z step (never an issued invoice).
pub fn remove<R: Rec>(
    s: &mut Session,
    key: &str,
    space: SpaceId,
    what: &str,
) -> Result<(), String> {
    let w = was::<R>(s, key, space);
    if w.before.is_none() {
        return Ok(());
    }
    erase::<R>(s, key, space)?;
    push(
        s,
        Step {
            records: vec![w],
            what: what.to_owned(),
        },
    );
    Ok(())
}

fn put_back<R: Rec>(s: &mut Session, w: &Was) -> Result<Was, String> {
    let now = was::<R>(s, &w.id, w.space);
    match &w.before {
        Some(j) => {
            let r: R = serde_json::from_str(j).map_err(|e| e.to_string())?;
            // Written as it was, but dated now (the newer copy wins on the other computers).
            write(s, r)?;
        }
        None => erase::<R>(s, &w.id, w.space)?,
    }
    Ok(now)
}

fn put_back_any(s: &mut Session, w: &Was) -> Result<Was, String> {
    match w.kind {
        "bset" => put_back::<Settings>(s, w),
        "brates" => put_back::<Rates>(s, w),
        "bcosts" => put_back::<Costs>(s, w),
        "bquote" => put_back::<Quote>(s, w),
        "binvoice" => put_back::<Invoice>(s, w),
        "bpurchase" => put_back::<Purchase>(s, w),
        "bproj" => put_back::<ProjectBill>(s, w),
        "r.catalog" => put_back::<crate::catalogue::Catalogue>(s, w),
        "r.costs" => put_back::<crate::couts::CoutsPersonnes>(s, w),
        // Une émission commencée reste : son numéro est peut-être donné (D-57, A6).
        "r.emission" => Ok(was::<reelin_core::numerotation::Emission>(
            s, &w.id, w.space,
        )),
        "contact" => put_back_contact(s, w),
        k => Err(format!("unknown kind {k}")),
    }
}

/// A contact's Billing details changed from Billing: undone with the rest.
fn put_back_contact(s: &mut Session, w: &Was) -> Result<Was, String> {
    let id: ContactId =
        serde_json::from_str(&format!("\"{}\"", w.id)).map_err(|e| e.to_string())?;
    let Some(c) = s.contacts.iter().find(|c| c.id == id).cloned() else {
        return Err("contact gone".into());
    };
    let now = Was {
        before: Some(serde_json::to_string(&c.billing).unwrap_or_default()),
        ..w.clone()
    };
    let mut c = c;
    c.billing = w
        .before
        .as_deref()
        .and_then(|j| serde_json::from_str(j).ok())
        .flatten();
    c.updated = cleis_core::now();
    s.vault.put_contact(&c).map_err(|e| e.to_string())?;
    if let Some(x) = s.contacts.iter_mut().find(|x| x.id == id) {
        *x = c;
    }
    Ok(now)
}

/// A contact's Billing details (70g), as one Ctrl+Z step in the tab it was changed in.
pub fn save_contact_billing(
    s: &mut Session,
    id: ContactId,
    b: Option<cleis_core::billing::ContactBilling>,
) -> Result<(), String> {
    let Some(mut c) = s.contacts.iter().find(|c| c.id == id).cloned() else {
        return Ok(());
    };
    if c.billing == b {
        return Ok(());
    }
    if s.tab == crate::app::Tab::Contacts {
        s.remember_contacts(&[id]);
    } else {
        push(
            s,
            Step {
                records: vec![Was {
                    kind: "contact",
                    id: id.to_string(),
                    space: c.space,
                    before: Some(serde_json::to_string(&c.billing).unwrap_or_default()),
                }],
                what: c.display_name(),
            },
        );
    }
    c.billing = b;
    c.updated = cleis_core::now();
    s.vault.put_contact(&c).map_err(|e| e.to_string())?;
    if let Some(x) = s.contacts.iter_mut().find(|x| x.id == id) {
        *x = c;
    }
    Ok(())
}

impl CleisApp {
    /// Ctrl+Z / Ctrl+Shift+Z in the Billing tab.
    pub fn billing_undo(&mut self, redo: bool, cx: &mut Context<Self>) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        let Some(step) = (if redo {
            s.billing.redo.pop()
        } else {
            s.billing.undo.pop()
        }) else {
            return false;
        };
        let mut back = Step {
            what: step.what.clone(),
            records: vec![],
        };
        // Une facture émise ne revient pas en brouillon (numérotation continue, D-57) : le pas
        // entier est refusé, rien n'est remis.
        let bloque = step.records.iter().any(|w| {
            w.kind == "binvoice" && {
                let avant: Option<Invoice> = w
                    .before
                    .as_deref()
                    .and_then(|j| serde_json::from_str(j).ok());
                let id = w.id.parse().ok();
                let actuelle = id.and_then(|id| invoice(s, id));
                !reelin_core::numerotation::annulable(actuelle, avant.as_ref())
            }
        });
        if bloque {
            if redo {
                s.billing.redo.push(step);
            } else {
                s.billing.undo.push(step);
            }
            self.toast(
                crate::i18n::tr("An issued invoice is corrected by a credit note").to_owned(),
                cx,
            );
            return true;
        }
        let mut failed = None;
        for w in step.records.iter().rev() {
            match put_back_any(s, w) {
                Ok(now) => back.records.push(now),
                Err(e) => failed = Some(e),
            }
        }
        if redo {
            s.billing.undo.push(back);
        } else {
            s.billing.redo.push(back);
        }
        s.billing.ui.refresh_boxes();
        let msg = match failed {
            Some(e) => e,
            None if redo => crate::trf!("Redone: {}", step.what),
            None => crate::trf!("Undone: {}", step.what),
        };
        self.toast(msg, cx);
        self.billing_saved(cx);
        true
    }

    /// After a change: the organization synced, the figures published for the others.
    pub fn billing_saved(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            publish(s);
        }
        // Sent by the next sync (two at once would send the same records twice).
        if let Some(o) = self.session().and_then(|s| s.org.as_mut()) {
            o.again = true;
        }
        cx.notify();
    }

    /// Runs a change on the session and saves; an error is shown.
    pub fn billing_do(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Session) -> Result<(), String>,
    ) {
        let Some(s) = self.session() else { return };
        if let Err(e) = f(s) {
            self.toast(e, cx);
        }
        self.billing_saved(cx);
    }

    /// Makes the Billing space of the organization shown (its maker alone in it), and its
    /// marker in the organization's calendar so that the others know it exists.
    pub fn billing_create_space(&mut self, cx: &mut Context<Self>) -> Option<SpaceId> {
        if let Some(sp) = self.session().and_then(|s| space(s)) {
            return Some(sp);
        }
        let id = self.org_new_billing_space(cx)?;
        // The marker goes in the organization's calendar (everyone's), made if need be.
        let key = self.session().and_then(|s| org_key(s));
        let cal = key.and_then(|k| self.ensure_calendar(&k, cx));
        if let Some(s) = self.session()
            && let Some(cal) = cal
        {
            let _ = write(
                s,
                Marker {
                    space: cal.r(),
                    billing: id.r(),
                    updated: 0,
                },
            );
        }
        Some(id)
    }
}

/// The catalog a new Billing space starts with (70i).
pub fn default_rates(space: SpaceId) -> Rates {
    let a = |id: &str,
             name: &str,
             icon: &str,
             unit: Unit,
             day: Option<i64>,
             hour: Option<i64>,
             section: &str| Activity {
        id: id.into(),
        name: name.into(),
        icon: Some(icon.into()),
        unit,
        day,
        hour,
        flat: if unit == Unit::Flat { day } else { None },
        section: section.into(),
    };
    Rates {
        space: space.r(),
        activities: vec![a(
            "pm",
            "Project management",
            "briefcase",
            Unit::Day,
            Some(60_000),
            None,
            "Management",
        )],
        visibility: Visibility::default(),
        updated: 0,
    }
}

/// An admin's Cleis computes each project's internal cost for the members who may not see the
/// people's costs (`bshared`), and the costs themselves when Who sees what lets everyone.
pub fn publish(s: &mut Session) {
    let (Some(sp), true) = (space(s), is_admin(s) && admin_space(s).is_some()) else {
        return;
    };
    let r = rates(s);
    let Some(c) = costs(s) else { return };
    let st = settings(s);
    let mad = st.minutes_a_day();
    let mut projects_out = std::collections::BTreeMap::new();
    for p in projects(s) {
        let mut sp_out = SharedProject::default();
        for w in work_of(s, p.page) {
            if let Some(pc) = w.member.and_then(|m| c.of_member(m))
                && pc.kind == CostKind::Staff
            {
                let cost = pc.cost_of(w.minutes, mad);
                sp_out.internal_cost += cost;
                if let Some(a) = &w.activity {
                    *sp_out.by_activity.entry(a.clone()).or_default() += cost;
                }
            }
        }
        if sp_out.internal_cost > 0 {
            projects_out.insert(p.page.to_string(), sp_out);
        }
    }
    let new = Shared {
        space: sp.r(),
        projects: projects_out,
        costs: (r.visibility.day_costs == Who::Everyone).then(|| Costs {
            space: sp.r(),
            ..c.clone()
        }),
        updated: 0,
    };
    let old = in_space::<Shared>(s, Some(sp)).next().cloned();
    if old.as_ref().is_some_and(|o| {
        Shared {
            updated: 0,
            ..o.clone()
        } == new
    }) {
        return;
    }
    let _ = write(s, new);
}

/// Days for a number of minutes: `3 d`, `3.5 d`.
pub fn days(minutes: i64, mad: i64) -> String {
    crate::trf!("{} d", days_n(minutes, mad))
}

/// The number of days alone: `3`, `3.5`.
pub fn days_n(minutes: i64, mad: i64) -> String {
    let tenths = (minutes * 10 + mad / 2) / mad.max(1);
    if tenths % 10 == 0 {
        format!("{}", tenths / 10)
    } else {
        let v = format!("{}.{}", tenths / 10, tenths.abs() % 10);
        if crate::i18n::is_french() {
            v.replace('.', ",")
        } else {
            v
        }
    }
}

/// `0,66 €`, `650 €`: the amount to the cent, `,00` left out. Prices and costs of the catalogue
/// (18/12/2026: `whole` showed 0,66 € as 1 €, and a case validated again saved 1 €).
pub fn exact(cents: i64, currency: &str) -> String {
    let full = crate::format::money_cents(cents, currency);
    if cents % 100 == 0 {
        full.replace(",00", "").replace(".00", "")
    } else {
        full
    }
}

/// `4 800 €`: whole units (tables, cards); documents keep the cents (`money_cents`).
pub fn whole(cents: i64, currency: &str) -> String {
    let r = (cents + if cents < 0 { -50 } else { 50 }) / 100 * 100;
    let full = crate::format::money_cents(r, currency);
    full.replace(",00", "").replace(".00", "")
}

/// A typed amount in cents (`650`, `650,00 €`, `1 200`).
pub fn parse_cents(v: &str) -> Option<i64> {
    cleis_core::Money::parse(v, "EUR", None).map(|m| m.cents)
}

/// A typed quantity in thousandths (`3`, `3,5`, `0.25`).
pub fn parse_qty(v: &str) -> Option<i64> {
    let t: String = v
        .trim()
        .replace(',', ".")
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    let f: f64 = t.parse().ok()?;
    Some((f * 1000.).round() as i64)
}

/// `3`, `3.5`, `0.25` for thousandths.
pub fn qty_text(q: i64) -> String {
    let v = if q % 1000 == 0 {
        format!("{}", q / 1000)
    } else {
        format!("{}", q as f64 / 1000.)
    };
    if crate::i18n::is_french() {
        v.replace('.', ",")
    } else {
        v
    }
}

/// `20 %` for basis points.
pub fn pct_text(bp: u32) -> String {
    if bp.is_multiple_of(100) {
        format!("{}\u{a0}%", bp / 100)
    } else {
        let v = format!("{}.{:02}", bp / 100, bp % 100);
        let v = v.trim_end_matches('0').to_owned();
        format!(
            "{}\u{a0}%",
            if crate::i18n::is_french() {
                v.replace('.', ",")
            } else {
                v
            }
        )
    }
}

pub fn parse_pct(v: &str) -> Option<u32> {
    let t: String = v
        .trim()
        .replace(',', ".")
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let f: f64 = t.parse().ok()?;
    (0.0..=100.0)
        .contains(&f)
        .then(|| (f * 100.).round() as u32)
}

/// A short date: `8 Jan` (`8 janv.`), with the year when it is not this one.
pub fn short_day(day: i64) -> String {
    let (y, m, d) = cleis_core::work::ymd(day);
    let (ty, _, _) = cleis_core::work::ymd(crate::screens::agenda::today());
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const FR: [&str; 12] = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    let mo = if crate::i18n::is_french() {
        FR[(m - 1) as usize]
    } else {
        EN[(m - 1) as usize]
    };
    if y == ty {
        format!("{d} {mo}")
    } else {
        format!("{d} {mo} {y}")
    }
}

/// A date on a document, always with its year: `8 Jan 2027` (`8 janv. 2027`).
pub fn full_day(day: i64) -> String {
    let short = short_day(day);
    let (y, _, _) = cleis_core::work::ymd(day);
    if short.ends_with(&y.to_string()) {
        short
    } else {
        format!("{short} {y}")
    }
}

/// A setting left at its default (written in English) printed in the documents' language.
pub fn doc_default(v: &str) -> String {
    let d = reelin_core::facturation::Settings::default();
    if v == d.payment_terms || v == d.penalties {
        crate::i18n::tr_owned(v)
    } else {
        v.to_owned()
    }
}

/// The operation's category, printed on quotes and invoices.
pub fn operation_mention(o: reelin_core::facturation::Operation) -> String {
    use reelin_core::facturation::Operation;
    crate::i18n::tr(match o {
        Operation::Goods => "Operation: delivery of goods",
        Operation::Services => "Operation: provision of services",
        Operation::Both => "Operation: delivery of goods and provision of services",
    })
    .to_owned()
}

/// A member's name and initials.
pub fn member(s: &Session, m: MemberId) -> (String, String) {
    let name = s.org.as_ref().map(|o| o.member_name(m)).unwrap_or_default();
    let ini = crate::org::initials(&name);
    (name, ini)
}

/// A contact's name.
pub fn contact_name(s: &Session, c: Option<ContactId>) -> String {
    c.and_then(|id| s.contacts.iter().find(|x| x.id == id))
        .map(|c| c.display_name())
        .unwrap_or_default()
}

/// The name of a project page.
pub fn project_name(s: &Session, page: Option<PageId>) -> String {
    page.map(|p| crate::screens::library::title_of(&s.library, p))
        .unwrap_or_default()
}

/// Reelin : le numéro de dossier d'un projet (colonne « no » du tableau des projets).
pub fn project_no(s: &Session, page: PageId) -> Option<u32> {
    match s.library.nodes.get(&page)?.cells.get("no") {
        Some(cleis_core::library::Cell::Number(n)) => Some(*n as u32),
        Some(cleis_core::library::Cell::Text(t)) => t.trim().parse().ok(),
        _ => None,
    }
}

/// The organization's year to number a document.
pub fn year_of(day: i64) -> i32 {
    cleis_core::work::ymd(day).0 as i32
}

/// The next number of a kind of document this year (no gaps: issued ones are kept).
pub fn next_quote_number(s: &Session, day: i64) -> String {
    let st = settings(s);
    let qs = quotes(s);
    next_number(
        &st.quote_pattern,
        year_of(day),
        qs.iter().map(|q| q.number.as_str()),
    )
}

pub fn next_invoice_number(s: &Session, day: i64, credit: bool) -> String {
    let st = settings(s);
    let inv = invoices(s);
    let pattern = if credit {
        &st.credit_pattern
    } else {
        &st.invoice_pattern
    };
    next_number(
        pattern,
        year_of(day),
        inv.iter().filter(|i| i.issued()).map(|i| i.number.as_str()),
    )
}

/// Whether an invoice's number follows the last issued one (70d checks).
pub fn in_sequence(s: &Session, inv: &Invoice) -> bool {
    if !inv.issued() {
        return true;
    }
    let mut same: Vec<&Invoice> = invoices(s)
        .into_iter()
        .filter(|i| i.issued() && i.is_credit() == inv.is_credit())
        .collect();
    same.sort_by_key(|i| (i.date, i.number.clone()));
    let at = same.iter().position(|i| i.id == inv.id);
    at.is_none_or(|i| {
        same[..i]
            .iter()
            .all(|x| x.number < inv.number && x.date <= inv.date)
    })
}

// ------------------------------------------------------------------ temps passé lu dans l'agenda

/// Passage des identifiants de Cleis et Seamline à ceux du moteur, et retour (D-57 : le moteur
/// a ses propres types, de même forme).
pub trait VersReelin {
    type R;
    fn r(self) -> Self::R;
}
pub trait VersCleis {
    type C;
    fn c(self) -> Self::C;
}
macro_rules! ponts {
    ($($t:ident),*) => {$(
        impl VersReelin for cleis_core::$t {
            type R = reelin_core::ids::$t;
            fn r(self) -> Self::R {
                reelin_core::ids::$t(self.0)
            }
        }
        impl VersCleis for reelin_core::ids::$t {
            type C = cleis_core::$t;
            fn c(self) -> Self::C {
                cleis_core::$t(self.0)
            }
        }
    )*};
}
ponts!(ContactId, SpaceId, MemberId, EventId, TaskId, PageId);

/// Un identifiant déjà du bon côté reste tel quel (utile aux macros qui servent les deux).
macro_rules! identite {
    ($($t:ident),*) => {$(
        impl VersReelin for reelin_core::ids::$t {
            type R = Self;
            fn r(self) -> Self {
                self
            }
        }
        impl VersCleis for cleis_core::$t {
            type C = Self;
            fn c(self) -> Self {
                self
            }
        }
    )*};
}
identite!(ContactId, SpaceId, MemberId, EventId, TaskId, PageId);

impl<T: VersReelin> VersReelin for Option<T> {
    type R = Option<T::R>;
    fn r(self) -> Self::R {
        self.map(T::r)
    }
}
impl<T: VersCleis> VersCleis for Option<T> {
    type C = Option<T::C>;
    fn c(self) -> Self::C {
        self.map(T::c)
    }
}
impl<T: VersReelin + Copy> VersReelin for &T {
    type R = T::R;
    fn r(self) -> Self::R {
        (*self).r()
    }
}
impl<T: VersCleis + Copy> VersCleis for &T {
    type C = T::C;
    fn c(self) -> Self::C {
        (*self).c()
    }
}

/// Le temps qu'une tâche compte : sa durée pour chaque personne (repris de Cleis, 70f).
pub fn task_work(t: &cleis_core::work::Task, minutes_a_day: i64, done_only: bool) -> Vec<Work> {
    let Some(project) = t.page else {
        return vec![];
    };
    if t.uncounted || (done_only && t.done.is_none()) {
        return vec![];
    }
    // Une tâche en jours entiers, sans durée : un jour par jour.
    let minutes = match t.duration {
        Some(d) => i64::from(d),
        None => (t.span() + 1) * minutes_a_day,
    };
    let day = t.day.unwrap_or(0);
    let un = |member: Option<cleis_core::MemberId>, name: String| Work {
        project: project.r(),
        activity: t.activity.clone(),
        member: member.map(VersReelin::r),
        name,
        minutes,
        day,
        task: Some(t.id.r()),
        event: None,
    };
    let mut out = vec![];
    for p in &t.assignees {
        if let cleis_core::work::Person::Member(m) = p {
            out.push(un(Some(*m), String::new()));
        }
    }
    for n in &t.named {
        out.push(un(None, n.clone()));
    }
    if out.is_empty() {
        out.push(un(t.author, String::new()));
    }
    out
}

/// Le temps qu'un événement compte : sa durée pour chaque membre présent (repris de Cleis, 70f).
pub fn event_work(e: &cleis_core::work::Event) -> Vec<Work> {
    let Some(project) = e.page else {
        return vec![];
    };
    if e.uncounted {
        return vec![];
    }
    let minutes = i64::from(e.minutes().unwrap_or(0));
    let un = |member: Option<cleis_core::MemberId>| Work {
        project: project.r(),
        activity: e.activity.clone(),
        member: member.map(VersReelin::r),
        name: String::new(),
        minutes,
        day: e.day,
        task: None,
        event: Some(e.id.r()),
    };
    let mut out: Vec<Work> = e
        .people
        .iter()
        .filter_map(|p| match p {
            cleis_core::work::Person::Member(m) => Some(*m),
            _ => None,
        })
        .chain(e.author)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|m| un(Some(m)))
        .collect();
    if out.is_empty() && minutes > 0 {
        out.push(un(None));
    }
    out
}

#[cfg(test)]
mod tests_exact {
    use super::*;

    /// 18/12/2026 : 0,66 € ne devient plus 1 € dans le catalogue ; relu, il garde ses centimes.
    /// La langue n'est pas changée ici : les autres essais tournent en même temps.
    #[test]
    fn centimes_gardes() {
        assert_eq!(exact(66, "EUR"), crate::format::money_cents(66, "EUR"));
        assert_eq!(parse_cents(&exact(66, "EUR")), Some(66));
        assert_eq!(parse_cents(&exact(65_000, "EUR")), Some(65_000));
        let rond = exact(65_000, "EUR");
        assert!(!rond.contains(",00") && !rond.contains(".00"));
        assert_eq!(parse_cents(&exact(2_850, "EUR")), Some(2_850));
        assert_eq!(whole(66, "EUR"), whole(100, "EUR"));
    }
}
