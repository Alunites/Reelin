//! Fictitious data from the mockups, for `--demo`, screenshots and end-to-end tests.

use crate::billing::{VersCleis, VersReelin};
use cleis_core::Contact;
use cleis_core::column::Value;
use cleis_core::contact::{Address, Labeled, PartialDate};
use cleis_store::{EncryptionMode, SpaceKind, Vault};
use seamline_crypto::KdfParams;
use std::path::Path;

pub const PASSWORD: &str = "demo-password";

type Person<'a> = (
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a [&'a str],
    bool,
);

const PEOPLE: &[Person] = &[
    (
        "Camille",
        "Dubois",
        "Example Print",
        "Account manager",
        "camille@example-print.com",
        "+33 1 99 00 12 34",
        "Lyon",
        &["Fournisseur"],
        true,
    ),
    (
        "Julien",
        "Moreau",
        "Example Legal",
        "Lawyer",
        "j.moreau@example-legal.com",
        "+33 1 99 00 45 10",
        "Paris",
        &["Partenaire"],
        false,
    ),
    (
        "Nadia",
        "Benali",
        "Example Hosting",
        "Support lead",
        "support@example-hosting.com",
        "+33 1 99 00 77 02",
        "Lille",
        &["Fournisseur"],
        false,
    ),
    (
        "Paul",
        "Lefèvre",
        "Example Bakery",
        "Owner",
        "paul@example-bakery.com",
        "+33 6 99 00 21 88",
        "Annecy",
        &["Client"],
        true,
    ),
    (
        "Sofia",
        "Rossi",
        "Example Films",
        "Producer",
        "sofia@example-films.com",
        "+39 02 9900 1122",
        "Milan",
        &["Client", "VIP"],
        false,
    ),
    (
        "Marc",
        "Girard",
        "Example Bank",
        "Business adviser",
        "marc.girard@example-bank.com",
        "+33 1 99 00 63 40",
        "Paris",
        &["Fournisseur"],
        false,
    ),
    (
        "Léa",
        "Fontaine",
        "",
        "Photographer",
        "lea.fontaine@example.com",
        "+33 6 99 00 54 17",
        "Bordeaux",
        &["Prestataire"],
        false,
    ),
    (
        "Emma",
        "Laurent",
        "Example Retail",
        "Marketing director",
        "emma.laurent@example-retail.com",
        "+33 1 99 00 88 61",
        "Nantes",
        &["Prospect"],
        false,
    ),
];

/// Creates a vault at `path` filled with the mockup data. Cheap key derivation: demo only.
/// Creates a vault at `path` filled with the mockup data. Cheap key derivation: demo only.
pub fn create(path: &Path) -> anyhow::Result<()> {
    let mut v = Vault::create(path, PASSWORD, KdfParams::insecure_for_tests())?;
    let home = v.home_space();
    // The organization's spaces of the mockups (01, 09).
    let mut org = std::collections::BTreeMap::new();
    for (name, mode) in [
        ("General", EncryptionMode::Standard),
        ("Design", EncryptionMode::Standard),
        ("Accounting", EncryptionMode::EndToEnd),
        ("Dev", EncryptionMode::Standard),
        ("Interns", EncryptionMode::Standard),
    ] {
        org.insert(
            name,
            v.create_space(name, SpaceKind::Organization, mode, false)?,
        );
    }
    let contacts_space = v
        .spaces()?
        .into_iter()
        .find(|s| s.for_contacts)
        .map(|s| s.id)
        .unwrap_or(home);
    // A custom contact column, as in mockup 20 (VAT number).
    let mut ccols = v.contact_columns()?;
    let vat = cleis_core::column::add_custom(
        &mut ccols,
        cleis_core::column::Table::Contacts,
        "VAT number",
        cleis_core::column::ColumnKind::Text,
        cleis_core::column::ColumnScope::AllSpaces,
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    // Shown in the inspector only, as in the mockup.
    if let Some(c) = ccols.iter_mut().find(|c| c.id == vat) {
        c.visible = false;
    }
    v.set_contact_columns(&ccols)?;
    let mut cs = vec![];
    for (g, f, co, title, email, phone, city, labels, fav) in PEOPLE {
        let mut c = Contact::person(contacts_space, g, f);
        c.company = (*co).into();
        c.job_title = (*title).into();
        c.emails.push(Labeled::new("Work", (*email).into()));
        c.phones.push(Labeled::new("Work", (*phone).into()));
        c.addresses.push(Labeled::new(
            "Work",
            Address {
                city: (*city).into(),
                ..Default::default()
            },
        ));
        c.labels = labels.iter().map(|s| (*s).to_owned()).collect();
        c.favorite = *fav;
        if *g == "Camille" {
            c.birthday = PartialDate::parse("--0312");
            c.notes = "Quotes within 48 h · prefers email".into();
            c.photo = Some(sample_photo());
            c.fields
                .insert(vat.clone(), Value::Text("FR00 999999999".into()));
        }
        cs.push(c);
    }
    // Organisation folders, and a duplicate for Merge & fix (screen 21).
    let suppliers = v.create_space(
        "Suppliers",
        SpaceKind::Organization,
        EncryptionMode::Standard,
        true,
    )?;
    v.create_space(
        "Clients",
        SpaceKind::Organization,
        EncryptionMode::Standard,
        true,
    )?;
    let mut dup = Contact::person(suppliers, "C.", "Dubois");
    dup.company = "Example Print".into();
    dup.emails
        .push(Labeled::new("Work", "camille@example-print.com".into()));
    dup.phones
        .push(Labeled::new("Mobile", "+33 6 99 00 12 35".into()));
    cs.push(dup);
    v.put_contacts(&cs)?;
    // The organization's calendar (D-149): its shared events come with the organization.
    let cal = v.create_space(
        "Calendar",
        SpaceKind::Organization,
        EncryptionMode::Standard,
        false,
    )?;
    v.mark_calendar(cal)?;
    Ok(())
}

/// The demo's "today": a weekend shows the coming week (weekends hidden), so its Monday.
fn demo_today() -> i64 {
    let real = crate::screens::commun::today();
    if cleis_core::work::weekday(real) >= 5 {
        cleis_core::work::week_start(real) + 7
    } else {
        real
    }
}

/// A drawn photo for the demo (mockup 36e): a silhouette on a gradient, no real person.
fn sample_photo() -> String {
    let n = 256u32;
    let img = image::RgbImage::from_fn(n, n, |x, y| {
        let (fx, fy) = (x as f32 / n as f32, y as f32 / n as f32);
        let head = ((fx - 0.5).powi(2) + (fy - 0.40).powi(2)).sqrt() < 0.17;
        let body = ((fx - 0.5).powi(2) / 0.09 + (fy - 1.0).powi(2) / 0.16) < 1.;
        if head || body {
            image::Rgb([236, 226, 214])
        } else {
            let t = (fx + fy) / 2.;
            let mix = |a: f32, b: f32| (a + (b - a) * t) as u8;
            image::Rgb([mix(62., 196.), mix(120., 140.), mix(138., 80.)])
        }
    });
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)
        .expect("PNG in memory");
    crate::screens::contacts::portrait(png.get_ref()).expect("demo photo")
}

/// A drawn logo for the demo organization (D-98): two shapes on a dark square, no real brand.
pub fn sample_logo() -> Vec<u8> {
    let n = 128u32;
    let img = image::RgbaImage::from_fn(n, n, |x, y| {
        let (fx, fy) = (x as f32 / n as f32, y as f32 / n as f32);
        let circle = ((fx - 0.38).powi(2) + (fy - 0.5).powi(2)).sqrt() < 0.18;
        let rect = (0.46..0.78).contains(&fx) && (0.32..0.68).contains(&fy);
        if rect {
            image::Rgba([242, 193, 78, 255])
        } else if circle {
            image::Rgba([79, 179, 191, 255])
        } else {
            image::Rgba([31, 59, 77, 255])
        }
    });
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)
        .expect("PNG in memory");
    png.into_inner()
}

/// The organization of the mockups (07–11, 13, 18) shown without a server: members, roles,
/// policy, spaces and an activity log, for `--demo` and screenshots.
pub fn org(s: &mut crate::app::Session) {
    use cleis_core::org::*;
    use cleis_core::{MemberId, SpaceId};
    let now = cleis_core::now();
    let org_kp = seamline_crypto::KeyPair::generate().expect("random");
    let super_kp = seamline_crypto::KeyPair::generate().expect("random");
    let cert = seamline_crypto::sha256(b"Example Studio demo certificate");
    let spaces: Vec<(SpaceId, String, bool)> = s
        .spaces
        .iter()
        .filter(|x| x.kind == SpaceKind::Organization && !x.for_contacts)
        .map(|x| (x.id, x.name.clone(), x.mode == EncryptionMode::EndToEnd))
        .collect();
    let sp = |n: &str| {
        spaces
            .iter()
            .find(|x| x.1 == n)
            .map(|x| x.0)
            .unwrap_or_default()
    };
    let key = || {
        seamline_crypto::KeyPair::generate()
            .expect("random")
            .public()
            .0
    };
    let member = |name: &str,
                  email: &str,
                  role: &str,
                  sps: Vec<SpaceId>,
                  two_fa: bool,
                  export: bool,
                  last: i64| MemberView {
        id: MemberId::new(),
        name: name.into(),
        email: email.into(),
        role: role.into(),
        spaces: sps,
        two_fa,
        export,
        last_sign_in: Some(last),
        last_device: String::new(),
        revoked: false,
        account_public: key(),
        verify_key: key(),
        factor: two_fa.then_some(Method::AuthenticatorApp),
        pin_locked: false,
        pin_reset: None,
        photo: None,
        limits: Default::default(),
        devices: 0,
        join_groups: vec![],
    };
    let calendars: Vec<SpaceId> = s.travail.spaces.iter().map(|x| x.id).collect();
    let all: Vec<SpaceId> = spaces.iter().map(|x| x.0).collect();
    let today = now - now.rem_euclid(86_400);
    let members = vec![
        member(
            "Lea Martin",
            "lea@example-studio.com",
            SUPER_ADMIN,
            all.clone(),
            true,
            true,
            today + 9 * 3600 + 12 * 60,
        ),
        member(
            "Hugo Bernard",
            "hugo@example-studio.com",
            "member",
            vec![sp("General"), sp("Design"), sp("Dev")],
            true,
            false,
            today + 10 * 3600 + 47 * 60,
        ),
        member(
            "Ines Petit",
            "ines@example-studio.com",
            "member",
            vec![sp("General"), sp("Accounting")],
            true,
            true,
            today - 86_400 + 17 * 3600 + 30 * 60,
        ),
        member(
            "Sarah Roux",
            "sarah@example-studio.com",
            "read_only",
            vec![sp("General")],
            false,
            false,
            today - 5 * 86_400 + 9 * 3600,
        ),
        member(
            "Tom Durand",
            "tom@example-studio.com",
            "intern",
            vec![sp("Interns")],
            true,
            false,
            today - 4 * 86_400 + 9 * 3600 + 3 * 60,
        ),
    ];
    let mut members = members;
    // The calendar is everyone's (D-149).
    for m in &mut members {
        m.spaces.extend(calendars.iter().copied());
    }
    // Mockup 46f: Hugo copies the Design passwords without seeing them.
    members[1].limits.insert(
        sp("Design"),
        cleis_core::org::SpaceLimit {
            no_edit: false,
            no_show: true,
        },
    );
    let lea = members[0].id;
    let space_views = spaces
        .iter()
        .map(|(id, _, e2e)| SpaceView {
            id: *id,
            sealed: vec![],
            mode: if *e2e {
                SpaceMode::EndToEnd
            } else {
                SpaceMode::Standard
            },
            key_gen: 1,
            wrapped: None,
            org_wrapped: None,
            recovery_wrapped: None,
            reserved: *e2e,
            members: members
                .iter()
                .filter(|m| m.spaces.contains(id))
                .map(|m| m.id)
                .collect(),
            items: 0,
            needs_rekey: false,
            owner: e2e.then_some(lea),
            escrowed: *e2e,
            escrow: None,
        })
        .collect();
    let policy = Policy {
        code_required: true,
        detail: LogDetail::Everything,
        ..Default::default()
    };
    let me = members[0].clone();
    let st = State {
        org: OrgInfo {
            id: uuid::Uuid::from_u128(0x0c1e_1500),
            name: "Example Studio".into(),
            cert,
            next_cert: None,
            org_public: Some(org_kp.public().0.to_vec()),
            recovery_public: Some(key().to_vec()),
            recovery_saved: Some(now - 11 * 86_400),
            super_public: Some(super_kp.public().0.to_vec()),
            logo: Some(sample_logo()),
        },
        me,
        roles: Role::defaults(),
        policy,
        here_since: None,
        moved_in: None,
        members,
        invites: vec![InviteView {
            id: uuid::Uuid::from_u128(1),
            name: String::new(),
            email: "noa@example-studio.com".into(),
            role: "member".into(),
            spaces: vec![sp("General")],
            created: now - 3 * 86_400,
            expires: now + 4 * 86_400 + 3600,
        }],
        spaces: space_views,
        pending: vec![],
        org_key: None,
        pending_admins: vec![],
        super_key: None,
        pending_supers: vec![],
        seq: 0,
        integrity: Some(Integrity {
            checked: 214,
            intact: true,
            problem: None,
            at: (today + 11 * 3600 + 30 * 60).min(now),
        }),
        events: 214,
        methods: vec![Method::AuthenticatorApp, Method::Google],
        providers: vec![],
        pin_set: false,
        access_secret: None,
    };
    // The organization's contact folders belong to it too (audit L-13).
    let names = spaces
        .iter()
        .map(|x| (x.0, x.1.clone()))
        .chain(s.travail.spaces.iter().map(|x| (x.id, x.name.clone())))
        .chain(
            s.spaces
                .iter()
                .filter(|x| x.kind == SpaceKind::Organization && x.for_contacts)
                .map(|x| (x.id, x.name.clone())),
        )
        .collect();
    let ui = crate::screens::org::OrgUi {
        devices: Some(vec![
            DeviceView {
                device: "MAC-LEA · macOS 15".into(),
                last_active: now,
                remembered_until: None,
                current: true,
            },
            DeviceView {
                device: "PC-STUDIO · Windows 11".into(),
                last_active: today - 86_400 + 18 * 3600 + 2 * 60,
                remembered_until: Some(today + 29 * 86_400),
                current: false,
            },
            DeviceView {
                device: "MAC-HOME · macOS 14".into(),
                last_active: today - 7 * 86_400 + 20 * 3600,
                remembered_until: None,
                current: false,
            },
        ]),
        ..Default::default()
    };
    s.org = Some(crate::org::OrgSession {
        m: crate::org::Membership {
            org: st.org.id,
            name: "Example Studio".into(),
            address: "vault.example-studio.lan:8443".into(),
            pins: vec![seamline_crypto::hex(&cert)],
            member: lea,
            addresses: vec![],
            mine: vec![],
        },
        token: None,
        local: crate::org::Local {
            remembered: None,
            last_ok: Some(now - 120),
            offline_days: None,
            pin_hours: None,
            pin_len: None,
            pin_until: None,
            logo: Some(data_encoding::BASE64.encode(&sample_logo())),
            ..Default::default()
        },
        state: Some(st),
        busy: false,
        again: false,
        last_attempt: None,
        error: None,
        org_key: Some(org_kp),
        super_key: Some(super_kp),
        full: vec![],
        making: Default::default(),
        full_after: None,
        code: None,
        names,
        hidden: Default::default(),
        pin: None,
        offline_locked: false,
        ui,
        // Shown only: nothing sent from a screenshot.
        profile_sent: true,
        live: Default::default(),
        attente: Default::default(),
        attente_ecrite: None,
    });
}

/// The organization's projects (a Project table in its calendar space), whose quotes, invoices
/// and purchases `billing` makes.
pub fn projects(s: &mut crate::app::Session) {
    use cleis_core::PageId;
    use cleis_core::library::Cell;
    use cleis_core::templates::{self, Template};
    let tr = |x: &str| crate::i18n::tr_dynamic(x);
    // The team's pages in the organization's section (its calendar space), the rest Private.
    let home = s.vault.home_space();
    let team = s.travail.spaces.first().map(|x| x.id).unwrap_or(home);
    let members: Vec<(cleis_core::MemberId, String)> = s
        .org
        .as_ref()
        .and_then(|o| o.state.as_ref())
        .map(|st| st.members.iter().map(|m| (m.id, m.name.clone())).collect())
        .unwrap_or_default();
    let who = |n: &str| members.iter().find(|m| m.1.starts_with(n)).map(|m| m.0);
    let me = s
        .org
        .as_ref()
        .and_then(|o| o.state.as_ref())
        .map(|st| st.me.id);
    let today = demo_today();
    // Projects (a Project Table), every view on.
    let mut opts = templates::options(Template::ProjectTable, "EUR", &tr);
    if let Some(o) = opts.as_mut() {
        for v in &mut o.views {
            v.1 = true;
        }
    }
    let projects = templates::build(
        Template::ProjectTable,
        PageId::new(),
        &tr("Projects"),
        None,
        opts.as_ref(),
        &tr,
    );
    let _ = projects.set_order(1.);
    let choice = |field: &str, label: &str| -> Option<Cell> {
        projects
            .fields()
            .iter()
            .find(|f| f.id == field)
            .and_then(|f| match &f.kind {
                cleis_core::library::FieldKind::Choice { options } => options
                    .iter()
                    .find(|o| o.label == tr(label))
                    .map(|o| Cell::Choice(o.id.clone())),
                _ => None,
            })
    };
    let contacts: Vec<cleis_core::ContactId> = s.contacts.iter().map(|c| c.id).collect();
    #[allow(clippy::type_complexity)]
    let rows: [(f64, usize, &str, &str, &str, &str, &[&str], i64, i64); 9] = [
        (
            5725.,
            0,
            "Project",
            "Site redesign",
            "In progress",
            "Not billable",
            &["Hugo", "Ines"],
            47,
            0,
        ),
        (
            5738.,
            1,
            "Project",
            "Brand film",
            "In progress",
            "To bill",
            &["Sarah", "Tom"],
            19,
            0,
        ),
        (
            5750.,
            1,
            "Project",
            "Social campaign — winter",
            "In progress",
            "Not billable",
            &["Ines", "Hugo"],
            23,
            0,
        ),
        (
            5749.,
            2,
            "Tender",
            "New shop opening",
            "To do",
            "Not billable",
            &["Tom"],
            40,
            0,
        ),
        (
            5702.,
            3,
            "Project",
            "Annual report 2026",
            "In progress",
            "To bill",
            &["Hugo", "Sarah"],
            12,
            0,
        ),
        (
            5649.,
            0,
            "Project",
            "Catalogue spring",
            "Stand-by",
            "Not billable",
            &["Ines"],
            0,
            0,
        ),
        (
            5534.,
            1,
            "Project",
            "Recruitment videos",
            "Done",
            "Billed",
            &["Tom", "Sarah"],
            -9,
            0,
        ),
        (
            5511.,
            3,
            "Project",
            "Employer brand",
            "In progress",
            "Not billable",
            &["Hugo"],
            65,
            0,
        ),
        (
            5428.,
            2,
            "Project",
            "Packaging",
            "To do",
            "Not billable",
            &["Ines", "Tom"],
            92,
            0,
        ),
    ];
    let _ = s
        .vault
        .put_page(projects.id, team, cleis_core::now(), &projects.to_bytes());
    let mut docs = vec![];
    for (i, (no, client, _kind, title, status, billing, people, due, _)) in rows.iter().enumerate()
    {
        let r = templates::new_row(&projects, PageId::new(), &tr(title));
        let _ = r.set_order(i as f64);
        let _ = r.set_cell("no", Some(&Cell::Number(*no)));
        if let Some(c) = contacts.get(*client) {
            let _ = r.set_cell("client", Some(&Cell::Contact(*c)));
        }
        for (f, l) in [("status", *status), ("billing", *billing)] {
            let _ = r.set_cell(f, choice(f, l).as_ref());
        }
        let ppl: Vec<_> = people.iter().filter_map(|p| who(p)).collect();
        if !ppl.is_empty() {
            let _ = r.set_cell("people", Some(&Cell::People(ppl)));
        }
        if *due != 0 {
            let _ = r.set_cell("due", Some(&Cell::Date(today + due)));
        }
        if let Some(m) = me {
            let _ = r.set_author(m);
            r.touch(who("Ines").or(Some(m)));
        }
        docs.push((team, r));
    }
    for (sp, d) in &docs {
        let _ = s
            .vault
            .put_page(d.id, *sp, cleis_core::now(), &d.to_bytes());
    }
    s.pages = Default::default();
}

/// Lot 70 (D-245): Billing of the mockups 70a-70j, on the demo's projects: a Billing space
/// (Lea and Ines in it), the admins' space with the costs, the catalog, companies with their
/// SIREN, freelancers with their rate, quotes, invoices (deposit cashed, one late, one
/// rejected), purchases, and the projects' time in the Calendar.
pub fn billing(s: &mut crate::app::Session) {
    use cleis_core::contact::{Contact, ContactKind, Labeled};
    use cleis_core::library::Cell;
    use cleis_core::work::{Person, Task};
    use cleis_store::{EncryptionMode, SpaceKind};
    use reelin_core::facturation::*;
    if s.org.is_none() {
        return;
    }
    // The demo's projects, read for now, let go at the end: they are read again when a tab
    // needs them.
    for (id, space, bytes) in s.vault.pages().unwrap_or_default() {
        if let Ok(doc) = cleis_core::library::PageDoc::from_bytes(id, &bytes) {
            s.pages
                .nodes
                .insert(id, crate::pages::Node::new(space, doc));
        }
    }
    let Ok(bill) = s.vault.create_space(
        "Billing",
        SpaceKind::Organization,
        EncryptionMode::EndToEnd,
        false,
    ) else {
        return;
    };
    let _ = s.vault.mark_billing(bill);
    let Ok(admins) = s.vault.create_space(
        "Admins",
        SpaceKind::Organization,
        EncryptionMode::Standard,
        false,
    ) else {
        return;
    };
    let _ = s.vault.mark_admin(admins);
    if let Some(o) = s.org.as_mut() {
        o.names.insert(bill, "Billing".into());
        o.names.insert(admins, "Admins".into());
        o.hidden.insert(admins);
        if let Some(st) = o.state.as_mut() {
            for m in st.members.iter_mut() {
                if m.name.starts_with("Lea") || m.name.starts_with("Ines") {
                    m.spaces.push(bill);
                }
            }
            st.me.spaces.push(bill);
        }
    }
    if let Ok(spaces) = s.vault.spaces() {
        s.billing.spaces = spaces.into_iter().filter(|x| x.billing).collect();
    }
    let member = |s: &crate::app::Session, n: &str| {
        s.org
            .as_ref()
            .and_then(|o| o.state.as_ref())
            .and_then(|st| st.members.iter().find(|m| m.name.starts_with(n)))
            .map(|m| m.id)
    };
    let (lea, hugo, ines) = (member(s, "Lea"), member(s, "Hugo"), member(s, "Ines"));
    let today = demo_today();
    let contacts_space = s
        .contacts
        .first()
        .map(|c| c.space)
        .unwrap_or_else(|| s.vault.home_space());
    // Companies and freelancers.
    let company = |name: &str, legal: &str, siren: &str, vat: &str, head: &str, city: &str| {
        let mut c = Contact::person(contacts_space, "", "");
        c.kind = ContactKind::Organization;
        c.company = name.into();
        c.emails.push(Labeled::new(
            "Work",
            format!("accounts@{}.com", name.to_lowercase().replace(' ', "-")),
        ));
        c.addresses.push(Labeled::new(
            "Work",
            cleis_core::contact::Address {
                city: city.into(),
                ..Default::default()
            },
        ));
        c.billing = Some(cleis_core::billing::ContactBilling {
            legal_name: legal.into(),
            siren: siren.into(),
            siret: if siren.is_empty() {
                String::new()
            } else {
                format!("{siren} 00017")
            },
            vat_number: vat.into(),
            head_office: head.into(),
            billing_address: head.into(),
            payment_terms: "30 days end of month · transfer".into(),
            ..Default::default()
        });
        c
    };
    let mut made = vec![
        company(
            "Example Bank",
            "Example Bank SA",
            "900 990 001",
            "FR 12 900990001",
            "4 rue de l'Exemple, 75002 Paris",
            "Paris",
        ),
        company(
            "Example Legal",
            "Example Legal SARL",
            "900 990 002",
            "FR 23 900990002",
            "9 quai de l'Exemple, 69002 Lyon",
            "Lyon",
        ),
        company(
            "Example Retail",
            "Example Retail SAS",
            "900 990 003",
            "FR 34 900990003",
            "21 cours de l'Exemple, 33000 Bordeaux",
            "Bordeaux",
        ),
        company(
            "Example Films",
            "Example Films SAS",
            "",
            "",
            "3 rue de l'Exemple, 69001 Lyon",
            "Lyon",
        ),
        company(
            "Example Hosting",
            "Example Hosting SA",
            "900 990 005",
            "FR 56 900990005",
            "5 place de l'Exemple, 59000 Lille",
            "Lille",
        ),
        company(
            "Example Rental",
            "Example Rental SAS",
            "900 990 006",
            "FR 67 900990006",
            "12 rue de l'Exemple, 93100 Montreuil",
            "Montreuil",
        ),
    ];
    let mut freelance = |g: &str, f: &str, city: &str, day: Option<i64>, hour: Option<i64>| {
        let mut c = Contact::person(contacts_space, g, f);
        c.emails.push(Labeled::new(
            "Work",
            format!("{}@example-freelance.com", g.to_lowercase()),
        ));
        c.addresses.push(Labeled::new(
            "Work",
            cleis_core::contact::Address {
                city: city.into(),
                ..Default::default()
            },
        ));
        c.billing = Some(cleis_core::billing::ContactBilling {
            rate_day: day,
            rate_hour: hour,
            ..Default::default()
        });
        made.push(c);
    };
    freelance("Nadia", "Petit", "Marseille", Some(40_000), None);
    freelance("Theo", "Roux", "Nantes", None, Some(9_000));
    for c in &made {
        let _ = s.vault.put_contact(c);
    }
    let ids: Vec<cleis_core::ContactId> = made.iter().map(|c| c.id).collect();
    s.contacts.extend(made);
    let (bank, legal, retail, films, hosting, rental, nadia, theo) = (
        ids[0], ids[1], ids[2], ids[3], ids[4], ids[5], ids[6], ids[7],
    );
    // The company, the catalog, the costs.
    let settings = Settings {
        space: bill.r(),
        legal_name: "Example Studio SAS".into(),
        legal_form: "SAS".into(),
        capital: "10 000 €".into(),
        rcs: "Lyon".into(),
        siren: "900 990 042".into(),
        siret: "900 990 042 00021".into(),
        vat_number: "FR 34 900990042".into(),
        address: "8 rue de l'Exemple, 69002 Lyon".into(),
        iban: "FR76 9900 0000 0000 0000 0000 042".into(),
        bic: "EXMPFRPP".into(),
        ..Default::default()
    };
    let act = |id: &str,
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
    let rates = Rates {
        space: bill.r(),
        activities: vec![
            act(
                "cam",
                "Cadreur",
                "camera",
                Unit::Day,
                Some(65_000),
                None,
                "Tournage",
            ),
            act(
                "edit",
                "Montage",
                "film",
                Unit::Day,
                Some(55_000),
                Some(7_000),
                "Post-production",
            ),
            act(
                "grade",
                "Étalonnage",
                "palette",
                Unit::Day,
                Some(60_000),
                Some(8_000),
                "Post-production",
            ),
            act(
                "sound",
                "Mixage son",
                "headphones",
                Unit::Hour,
                None,
                Some(9_000),
                "Post-production",
            ),
            act(
                "motion",
                "Motion design",
                "sparkle",
                Unit::Day,
                Some(62_000),
                None,
                "Post-production",
            ),
            act(
                "pm",
                "Gestion de projet",
                "briefcase",
                Unit::Day,
                Some(60_000),
                None,
                "Gestion",
            ),
            act(
                "cuts",
                "Déclinaisons réseaux sociaux (×3)",
                "tag",
                Unit::Flat,
                Some(45_000),
                None,
                "Livraison",
            ),
        ],
        visibility: Visibility::default(),
        updated: 0,
    };
    let interne = reelin_core::couts::CoutInterne {
        space: admins.r(),
        jour: Some(33_000),
        ..Default::default()
    };
    let _ = crate::billing::write(s, settings.clone());
    // Reelin (D-43) : un catalogue fictif en français, rangé en dossiers.
    let (rates, catalogue) = crate::catalogue::demo(rates, cleis_core::now());
    let _ = crate::billing::write(s, rates);
    let _ = crate::billing::write(s, catalogue);
    let _ = crate::billing::write(s, interne);
    // The projects of the demo Library, given their clients.
    let tr = |x: &str| crate::i18n::tr_dynamic(x);
    let project = |s: &crate::app::Session, title: &str| {
        crate::billing::projects(s)
            .into_iter()
            .find(|p| p.name == tr(title))
            .map(|p| p.page)
    };
    let set_client = |s: &mut crate::app::Session,
                      page: Option<cleis_core::PageId>,
                      c: cleis_core::ContactId| {
        if let Some(n) = page.and_then(|p| s.pages.nodes.get_mut(&p)) {
            let _ = n.doc.set_cell("client", Some(&Cell::Contact(c)));
            n.refresh();
            let (id, sp, bytes) = (n.doc.id, n.space, n.doc.to_bytes());
            let _ = s.vault.put_page(id, sp, cleis_core::now(), &bytes);
        }
    };
    let film = project(s, "Brand film");
    let social = project(s, "Social campaign — winter");
    let site = project(s, "Site redesign");
    let report = project(s, "Annual report 2026");
    let recruit = project(s, "Recruitment videos");
    let employer = project(s, "Employer brand");
    for (p, c) in [
        (film, bank),
        (social, retail),
        (site, legal),
        (report, hosting),
        (recruit, films),
        (employer, hosting),
    ] {
        set_client(s, p, c);
    }
    let vat = settings.vat_rate;
    let line = |a: &str, desc: &str, unit: Unit, days: f64, price: i64| Line {
        id: uid(),
        kind: LineKind::Activity(a.into()),
        description: desc.into(),
        unit,
        qty: (days * 1000.) as i64,
        price,
        discount: 0,
        vat,
        ..Default::default()
    };
    let section = |name: &str| Line {
        id: uid(),
        kind: LineKind::Section,
        description: name.into(),
        ..Default::default()
    };
    let mut quotes = vec![];
    let mut quote = |s: &crate::app::Session,
                     n: u32,
                     page: Option<cleis_core::PageId>,
                     client: cleis_core::ContactId,
                     status: QuoteStatus,
                     age: i64,
                     lines: Vec<Line>| {
        let mut party = crate::billing::party_of(s, Some(client));
        if client == bank {
            party.person = "Sofia Rossi · Responsable de marque".into();
            party.person_email = "sofia@example-bank.com".into();
        }
        let q = Quote {
            id: doc_id(),
            space: bill.r(),
            number: number("D-{YYYY}-{###}", crate::billing::year_of(today - age), n),
            title: crate::billing::project_name(s, page),
            project: page.r(),
            client: party,
            date: today - age,
            valid_days: 30,
            lines,
            status,
            signed: (status == QuoteStatus::Signed).then_some(today - age + 3),
            sent: (status != QuoteStatus::Draft).then_some(cleis_core::now() - age * 86_400),
            deposit: 30,
            operation: Operation::Services,
            payment: "30 jours, virement".into(),
            created: cleis_core::now() - age * 86_400,
            ..Default::default()
        };
        quotes.push(q.clone());
        q
    };
    let q_film = quote(
        s,
        41,
        film,
        bank,
        QuoteStatus::Signed,
        20,
        vec![
            section("Tournage"),
            line("cam", "Cadreur", Unit::Day, 3., 65_000),
            section("Post-production"),
            line("edit", "Montage", Unit::Day, 3., 55_000),
            section("Gestion"),
            line("pm", "Gestion de projet", Unit::Day, 2., 60_000),
        ],
    );
    let q_social = quote(
        s,
        38,
        social,
        retail,
        QuoteStatus::Signed,
        45,
        vec![
            section("Tournage"),
            line("cam", "Cadreur", Unit::Day, 6., 65_000),
            section("Post-production"),
            line("edit", "Montage", Unit::Day, 8., 55_000),
            line("motion", "Motion design", Unit::Day, 4., 62_000),
            section("Livraison"),
            Line {
                kind: LineKind::Activity("cuts".into()),
                description: "Déclinaisons réseaux sociaux (×3)".into(),
                unit: Unit::Flat,
                qty: 1000,
                price: 45_000,
                vat,
                id: uid(),
                discount: 0,
                ..Default::default()
            },
        ],
    );
    let _q_site = quote(
        s,
        36,
        site,
        legal,
        QuoteStatus::Signed,
        60,
        vec![
            line("motion", "Motion design", Unit::Day, 2., 62_000),
            line("edit", "Montage", Unit::Day, 2., 55_000),
            line("pm", "Gestion de projet", Unit::Day, 1., 60_000),
            Line {
                kind: LineKind::Text,
                description: "Mise en place de l'hébergement".into(),
                unit: Unit::Flat,
                qty: 1000,
                price: 1_000,
                vat,
                id: uid(),
                discount: 0,
                ..Default::default()
            },
        ],
    );
    let q_report = quote(
        s,
        33,
        report,
        hosting,
        QuoteStatus::Signed,
        80,
        vec![
            line("edit", "Montage", Unit::Day, 2., 55_000),
            line("grade", "Étalonnage", Unit::Day, 1., 60_000),
            line("pm", "Gestion de projet", Unit::Day, 0.5, 60_000),
            Line {
                kind: LineKind::Activity("sound".into()),
                description: "Mixage son".into(),
                unit: Unit::Hour,
                qty: 2000,
                price: 9_000,
                vat,
                id: uid(),
                discount: 0,
                ..Default::default()
            },
        ],
    );
    let q_recruit = quote(
        s,
        42,
        recruit,
        films,
        QuoteStatus::Sent,
        6,
        vec![
            section("Tournage"),
            line("cam", "Cadreur", Unit::Day, 6., 65_000),
            section("Post-production"),
            line("edit", "Montage", Unit::Day, 6., 55_000),
            section("Gestion"),
            line("pm", "Gestion de projet", Unit::Day, 2.5, 60_000),
        ],
    );
    let q_employer = quote(
        s,
        35,
        employer,
        hosting,
        QuoteStatus::Signed,
        70,
        vec![
            line("cam", "Cadreur", Unit::Day, 1., 65_000),
            line("edit", "Montage", Unit::Day, 1., 55_000),
            line("pm", "Gestion de projet", Unit::Day, 1., 60_000),
            Line {
                kind: LineKind::Text,
                description: "Drone".into(),
                unit: Unit::Flat,
                qty: 1000,
                price: 10_000,
                vat,
                id: uid(),
                discount: 0,
                ..Default::default()
            },
        ],
    );
    let _ = quote(
        s,
        43,
        film,
        bank,
        QuoteStatus::Draft,
        1,
        vec![
            section("Post-production"),
            line("edit", "Montage (dépassement)", Unit::Day, 1.5, 55_000),
        ],
    );
    // Reelin (maquette « DevisEditeur2 ») : un brouillon qui montre l'éditeur de devis
    // (sous-sections, descriptifs, ligne offerte, options, remise commerciale).
    let sous = |name: &str| Line {
        sous: true,
        ..section(name)
    };
    let _ = quote(
        s,
        44,
        film,
        bank,
        QuoteStatus::Draft,
        0,
        vec![
            Line {
                texte: "Écriture, repérages et organisation du tournage.".into(),
                ..section("Préparation")
            },
            line("pm", "Gestion de projet", Unit::Day, 1., 57_000),
            line("pm", "Repérages", Unit::Day, 1., 57_000),
            section("Tournage"),
            sous("Équipe"),
            Line {
                texte: "Réalisation et direction d'acteurs sur les deux jours.".into(),
                ..line("cam", "Réalisateur", Unit::Day, 2., 95_000)
            },
            line("cam", "Chef opérateur", Unit::Day, 2., 75_000),
            Line {
                offert: true,
                ..line("cam", "Photographe de plateau", Unit::Day, 1., 40_000)
            },
            sous("Matériel"),
            line("cam", "Caméra et optiques", Unit::Day, 2., 65_000),
            Line {
                saut: true,
                ..section("Post-production")
            },
            line("edit", "Montage", Unit::Day, 4., 55_000),
            line("edit", "Étalonnage", Unit::Day, 1., 60_000),
            Line {
                option: true,
                texte: "Non comprises dans le total ; à confirmer à la signature.".into(),
                ..section("Options")
            },
            line(
                "motion",
                "Version anglaise sous-titrée",
                Unit::Flat,
                1.,
                120_000,
            ),
        ],
    );
    if let Some(q) = quotes.last_mut() {
        q.title = "Film de marque, version longue".into();
        q.objet = "Film de marque de 90 secondes et ses déclinaisons".into();
        // Retour du 21/12/2026 : un descriptif de prestation, pas un courrier.
        q.introduction = "Réalisation d’un film de marque de 90 secondes et de ses déclinaisons \
                          pour les réseaux sociaux. Tournage de deux jours, post-production au \
                          forfait."
            .into();
        q.remise = 500;
    }
    for q in &quotes {
        let _ = crate::billing::write(s, q.clone());
    }
    // Invoices.
    let at = |days_ago: i64, h: i64| cleis_core::now() - days_ago * 86_400 + h * 60;
    // Un an d'activité passée, encaissée : de quoi comparer deux exercices.
    let mut rang = std::collections::BTreeMap::<i32, u32>::new();
    for (i, (client, titre, ht)) in [
        (retail, "Campagne de rentrée", 640_000),
        (bank, "Convention annuelle", 1_180_000),
        (hosting, "Film institutionnel", 520_000),
        (legal, "Portraits d'associés", 210_000),
        (films, "Teaser de festival", 330_000),
        (retail, "Vidéos produits, printemps", 760_000),
        (bank, "Podcast interne, 6 épisodes", 480_000),
        (hosting, "Visite virtuelle", 390_000),
        (retail, "Campagne d'été", 870_000),
    ]
    .into_iter()
    .enumerate()
    {
        let jour = today - 440 + 40 * i as i64;
        let annee = crate::billing::year_of(jour);
        let n = rang.entry(annee).or_insert(0);
        *n += 1;
        let mut f = Invoice {
            id: doc_id(),
            space: bill.r(),
            number: format!("F-{annee}-{:04}", *n),
            title: titre.into(),
            client: crate::billing::party_of(s, Some(client)),
            date: jour,
            due: jour + 30,
            lines: vec![Line {
                id: uid(),
                description: titre.into(),
                unit: Unit::Flat,
                qty: 1000,
                price: ht,
                vat,
                ..Default::default()
            }],
            created: cleis_core::now() - (today - jour) * 86_400,
            ..Default::default()
        };
        for (state, apres) in [
            (InvoiceState::Issued, 0),
            (InvoiceState::Sent, 0),
            (InvoiceState::Cashed, 28),
        ] {
            f.steps.push(Step {
                state,
                at: cleis_core::now() - (today - jour - apres) * 86_400,
                note: String::new(),
            });
        }
        f.payments.push(Payment {
            day: jour + 28,
            cents: f.totals().incl,
            note: "Virement".into(),
        });
        let _ = crate::billing::write(s, f);
    }
    // Les factures récentes suivent celles-là.
    let mut inv_n = rang.values().copied().max().unwrap_or(0).max(6);
    let mut invoice = |s: &mut crate::app::Session,
                       q: &Quote,
                       kind: InvoiceKind,
                       lines: Vec<Line>,
                       age: i64,
                       steps: Vec<(InvoiceState, i64, &str)>,
                       paid: bool| {
        inv_n += 1;
        let mut i = Invoice {
            id: doc_id(),
            space: bill.r(),
            number: number(
                "F-{YYYY}-{####}",
                crate::billing::year_of(today - age),
                inv_n,
            ),
            kind,
            title: q.title.clone(),
            quote: Some(q.id),
            project: q.project,
            client: q.client.clone(),
            date: today - age,
            due: today - age + 30,
            lines,
            operation: Operation::Services,
            created: at(age, 0),
            ..Default::default()
        };
        i.steps.push(Step {
            state: InvoiceState::Issued,
            at: at(age, 2),
            note: String::new(),
        });
        for (st, a, note) in steps {
            i.steps.push(Step {
                state: st,
                at: at(a, 7),
                note: note.into(),
            });
        }
        if paid {
            let incl = i.totals().incl;
            i.payments.push(Payment {
                day: (today - age + 7).min(today),
                cents: incl,
                note: "Virement".into(),
            });
            i.steps.push(Step {
                state: InvoiceState::Cashed,
                at: at((age - 7).max(0), 9),
                note: "paiement enregistré".into(),
            });
        }
        let _ = crate::billing::write(s, i.clone());
        i
    };
    // Numbered in the order they were issued (no gap, in sequence).
    invoice(
        s,
        &q_report,
        InvoiceKind::Full,
        q_report.lines.clone(),
        41,
        vec![
            (InvoiceState::Sent, 41, "accounts@example-hosting.com"),
            (InvoiceState::Approved, 38, ""),
        ],
        true,
    );
    invoice(
        s,
        &q_social,
        InvoiceKind::Deposit(30),
        deposit_lines(&q_social, 30, "Acompte 30 %, devis D-038"),
        40,
        vec![
            (InvoiceState::Sent, 40, ""),
            (InvoiceState::Approved, 39, ""),
        ],
        true,
    );
    // Employer brand: late by three days, counted from the real day (the demo's is already Monday
    // on a weekend).
    let age = 33 + today - crate::screens::commun::today();
    invoice(
        s,
        &q_employer,
        InvoiceKind::Full,
        q_employer.lines.clone(),
        age,
        vec![(InvoiceState::Sent, age, "accounts@example-hosting.com")],
        false,
    );
    invoice(
        s,
        &q_social,
        InvoiceKind::Step(50),
        deposit_lines(&q_social, 50, "Étape 50 %, devis D-038"),
        12,
        vec![(InvoiceState::Sent, 12, "accounts@example-retail.com")],
        false,
    );
    // Recruitment videos: a deposit rejected (the client has no SIREN).
    let mut q_r = q_recruit.clone();
    q_r.status = QuoteStatus::Signed;
    invoice(
        s,
        &q_r,
        InvoiceKind::Deposit(30),
        deposit_lines(&q_r, 30, "Acompte 30 %, devis D-042"),
        5,
        vec![
            (InvoiceState::Sent, 5, "accounts@example-films.com"),
            (
                InvoiceState::Rejected,
                4,
                "Le SIREN du client manque : ajoutez-le à Example Films dans Contacts, puis renvoyez",
            ),
        ],
        false,
    );
    let mut dep = invoice(
        s,
        &q_film,
        InvoiceKind::Deposit(30),
        deposit_lines(&q_film, 30, "Acompte 30 %, devis D-041"),
        2,
        vec![
            (InvoiceState::Sent, 2, "sofia@example-bank.com"),
            (InvoiceState::Approved, 1, "Sofia Rossi"),
        ],
        true,
    );
    dep.payments[0].day = today;
    let _ = crate::billing::write(s, dep);
    // Purchases.
    let buy = |supplier: Option<cleis_core::ContactId>,
               name: &str,
               no: &str,
               age: i64,
               excl: i64,
               vat: i64,
               desc: &str,
               project: Option<cleis_core::PageId>,
               activity: Option<&str>,
               cat: &str,
               status: PurchaseStatus,
               mention: &str| Purchase {
        id: doc_id(),
        space: bill.r(),
        supplier: supplier.r(),
        supplier_name: name.into(),
        number: no.into(),
        date: today - age,
        excl,
        vat,
        description: desc.into(),
        mention: mention.into(),
        project: project.r(),
        activity: activity.map(Into::into),
        category: cat.into(),
        status,
        file: Some((cleis_core::PageId::new().to_string(), format!("{no}.pdf"))),
        created: cleis_core::now() - age * 86_400,
        ..Default::default()
    };
    for p in [
        buy(
            Some(nadia),
            "Nadia Petit",
            "NP-2027-003",
            1,
            120_000,
            0,
            "3 jours de cadreur × 400 €",
            film,
            Some("cam"),
            "Freelance",
            PurchaseStatus::Received,
            "TVA non applicable, art. 293 B du CGI",
        ),
        buy(
            Some(rental),
            "Example Rental",
            "LOC-88412",
            1,
            45_000,
            9_000,
            "Kit caméra, 3 jours",
            film,
            None,
            "Matériel",
            PurchaseStatus::Approved,
            "",
        ),
        buy(
            None,
            "Example Rail",
            "TR-55190",
            2,
            12_000,
            2_400,
            "Train, 2 personnes",
            film,
            None,
            "Travel",
            PurchaseStatus::Paid,
            "",
        ),
        buy(
            Some(theo),
            "Theo Roux",
            "TR-2027-01",
            30,
            18_000,
            0,
            "Sound mix, 2 h",
            report,
            Some("sound"),
            "Freelance",
            PurchaseStatus::Paid,
            "VAT not applicable, art. 293 B of the CGI",
        ),
        buy(
            Some(nadia),
            "Nadia Petit",
            "NP-2027-001",
            35,
            240_000,
            0,
            "6 days camera operator × 400 €",
            social,
            Some("cam"),
            "Freelance",
            PurchaseStatus::Paid,
            "VAT not applicable, art. 293 B of the CGI",
        ),
        buy(
            None,
            "Example Software",
            "SUB-2027-01",
            9,
            5_900,
            1_180,
            "Editing software, monthly",
            None,
            None,
            "Software",
            PurchaseStatus::Paid,
            "",
        ),
        buy(
            None,
            "Example Sound",
            "ES-1204",
            50,
            62_000,
            12_400,
            "Studio, 1 day",
            site,
            None,
            "Subcontracting",
            PurchaseStatus::Paid,
            "",
        ),
    ] {
        let mut p = p;
        // Une facture fournisseur validée se rappelle avant son échéance.
        if p.status == PurchaseStatus::Approved {
            p.echeance = Some(today + 5);
        }
        let _ = crate::billing::write(s, p);
    }
    // Commandes : une par étape, dont une sur un dossier encore sans devis signé.
    use reelin_core::commandes::{Commande, Statut};
    for (i, (page, qui, nom, objet, ht, age, statut)) in [
        (
            film,
            Some(rental),
            "Example Rental",
            "Optiques, 2 jours",
            60_000,
            4,
            Statut::Confirmee,
        ),
        (
            social,
            None,
            "Studio Exemple",
            "Studio photo, 1 jour",
            90_000,
            20,
            Statut::Recue,
        ),
        (
            recruit,
            Some(nadia),
            "Nadia Petit",
            "Repérages, 1 jour",
            40_000,
            2,
            Statut::Envoyee,
        ),
        (
            site,
            Some(theo),
            "Theo Roux",
            "Habillage sonore",
            27_000,
            0,
            Statut::Brouillon,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let jour = today - age;
        let _ = crate::billing::write(
            s,
            Commande {
                id: uid(),
                space: bill.r(),
                numero: format!("BC-{}-{:04}", crate::billing::year_of(jour), i + 1),
                projet: page.r(),
                fournisseur: qui.r(),
                fournisseur_nom: nom.into(),
                objet: objet.into(),
                ht,
                tva: 2000,
                date: jour,
                livraison: Some(today + 6),
                statut,
                cree: (cleis_core::now() - age * 86_400) * 1000,
                ..Default::default()
            },
        );
    }
    // Notes de frais du film : un hôtel à trois taux, un repas à valider.
    let ligne = |libelle: &str, ttc, taux, recup| reelin_core::frais::LigneFrais {
        libelle: libelle.into(),
        ttc,
        taux: Some(taux),
        recup,
    };
    use reelin_core::frais::Recup;
    for (nom, no, age, cat, status, lignes) in [
        (
            "Hôtel Exemple",
            "4471",
            3,
            "Hébergement",
            PurchaseStatus::Approved,
            vec![
                ligne("Chambre", 11_000, 1000, Recup::Non),
                ligne("Taxe de séjour", 260, 0, Recup::Non),
                ligne("Petit-déjeuner", 1_400, 1000, Recup::Oui),
            ],
        ),
        (
            "Bistrot Exemple",
            "",
            2,
            "Repas",
            PurchaseStatus::Received,
            vec![ligne("Repas équipe, 3 couverts", 8_640, 1000, Recup::Oui)],
        ),
    ] {
        let mut p = buy(None, nom, no, age, 0, 0, "", film, None, cat, status, "");
        p.file = None;
        p.frais = Some(reelin_core::frais::Frais {
            paye_par: hugo.r(),
            lignes,
            marge: 0,
        });
        reelin_core::frais::reporter(&mut p);
        let _ = crate::billing::write(s, p);
    }
    // Who carries the film's overrun, its lead.
    if let Some(p) = film {
        let _ = crate::billing::write(
            s,
            ProjectBill {
                page: p.r(),
                space: bill.r(),
                carried: Carried::Project,
                lead: lea.r(),
                fusion: None,
                updated: 0,
            },
        );
    }
    // The time in the Calendar: this week and the one before.
    let cal = s
        .travail
        .spaces
        .first()
        .map(|x| x.id)
        .unwrap_or_else(|| s.vault.home_space());
    let week = cleis_core::work::week_start(today);
    let filmname = crate::billing::project_name(s, film);
    let socialname = crate::billing::project_name(s, social);
    let reportname = crate::billing::project_name(s, report);
    let mut task = |title: &str,
                    page: Option<cleis_core::PageId>,
                    activity: &str,
                    who: Option<Person>,
                    named: Option<&str>,
                    day: i64,
                    duration: Option<u32>,
                    end: Option<i64>,
                    done: bool| {
        let t = Task {
            space: cal,
            title: title.into(),
            day: Some(day),
            end_day: end,
            duration,
            assignees: who.into_iter().collect(),
            named: named.map(|n| vec![n.to_owned()]).unwrap_or_default(),
            page,
            activity: Some(activity.into()),
            done: done.then(cleis_core::now),
            author: lea,
            ..Default::default()
        };
        let _ = s.vault.put_task(&t);
        s.travail.tasks.push(t);
    };
    for d in 0..3 {
        task(
            &format!("{} — {}", tr("Shooting"), filmname),
            film,
            "cam",
            None,
            Some("Nadia Petit"),
            week + d,
            Some(420),
            None,
            d < 2,
        );
    }
    task(
        &format!("{} — {}", tr("Editing"), filmname),
        film,
        "edit",
        hugo.map(Person::Member),
        None,
        week - 4,
        Some(420),
        None,
        true,
    );
    task(
        &format!("{} — {}", tr("Editing"), filmname),
        film,
        "edit",
        hugo.map(Person::Member),
        None,
        week + 1,
        Some(420),
        None,
        false,
    );
    task(
        &format!("{} — {}", tr("Editing"), filmname),
        film,
        "edit",
        hugo.map(Person::Member),
        None,
        week + 2,
        Some(420),
        None,
        false,
    );
    task(
        &format!("{} — {}", tr("Editing"), filmname),
        film,
        "edit",
        hugo.map(Person::Member),
        None,
        week + 3,
        Some(735),
        Some(week + 4),
        false,
    );
    task(
        &format!("{} — {}", tr("Kick-off"), filmname),
        film,
        "pm",
        lea.map(Person::Member),
        None,
        week - 7,
        Some(420),
        None,
        true,
    );
    task(
        &format!("{} — {}", tr("Client review"), filmname),
        film,
        "pm",
        lea.map(Person::Member),
        None,
        week + 3,
        Some(840),
        None,
        false,
    );
    task(
        &format!("{} — {}", tr("Editing"), socialname),
        social,
        "edit",
        hugo.map(Person::Member),
        None,
        week - 3,
        Some(2520),
        Some(week + 1),
        true,
    );
    task(
        &format!("{} — {}", tr("Motion design"), socialname),
        social,
        "motion",
        ines.map(Person::Member),
        None,
        week + 1,
        Some(1260),
        Some(week + 3),
        false,
    );
    task(
        &format!("{} — {}", tr("Colour grading"), reportname),
        report,
        "grade",
        hugo.map(Person::Member),
        None,
        week - 20,
        Some(630),
        None,
        true,
    );
    task(
        &format!("{} — {}", tr("Editing"), reportname),
        report,
        "edit",
        hugo.map(Person::Member),
        None,
        week - 22,
        Some(840),
        None,
        true,
    );
    // Billing on for the demo, the figures shared for the members who are not admins.
    s.prefs.tabs.billing = true;
    crate::billing::publish(s);
    // Créer le jeu d'essai n'est l'action de personne : son journal commence vide.
    for t in std::mem::take(&mut s.billing.journal) {
        let (nom, _) =
            <reelin_core::journal::Trace as crate::billing::Rec>::range(&t.id, t.space.c(), 0);
        let _ = s.vault.purge_reelin("r.journal", &nom);
    }
    s.pages = Default::default();
}
