//! Fictitious data from the mockups, for `--demo`, screenshots and end-to-end tests.

use crate::billing::VersReelin;
use cleis_core::column::Value;
use cleis_core::contact::{Address, Labeled, PartialDate};
use cleis_core::entry::Subscription;
use cleis_core::totp::Totp;
use cleis_core::{Contact, Entry, Money, Period};
use cleis_store::{EncryptionMode, SpaceKind, Vault};
use seamline_crypto::KdfParams;
use std::path::Path;

pub const PASSWORD: &str = "demo-password";

type Row<'a> = (
    &'a str,
    &'a str,
    Option<&'a str>,
    Subscription,
    Option<(i64, Period)>,
    Option<u32>,
    &'a str,
);

const ROWS: &[Row] = &[
    (
        "OVHcloud",
        "admin@example-studio.com",
        Some("JBSWY3DPEHPK3PXP"),
        Subscription::Active,
        Some((999, Period::Month)),
        Some(1),
        "ovhcloud.com",
    ),
    (
        "Cloudflare",
        "admin@example-studio.com",
        Some("KRSXG5CTMVRXEZLU"),
        Subscription::Free,
        None,
        None,
        "cloudflare.com",
    ),
    (
        "Figma",
        "design@example-studio.com",
        Some("GEZDGNBVGY3TQOJQ"),
        Subscription::Active,
        Some((1500, Period::Month)),
        Some(4),
        "figma.com",
    ),
    (
        "Adobe Creative Cloud",
        "studio@example-studio.com",
        None,
        Subscription::Active,
        Some((6999, Period::Month)),
        Some(2),
        "adobe.com",
    ),
    (
        "Notion",
        "team@example-studio.com",
        None,
        Subscription::RenewSoon,
        Some((1000, Period::Month)),
        Some(5),
        "notion.so",
    ),
    (
        "Google Workspace",
        "admin@example-studio.com",
        Some("MFRGGZDFMZTWQ2LK"),
        Subscription::Active,
        Some((680, Period::Month)),
        Some(6),
        "workspace.google.com",
    ),
    (
        "Microsoft 365",
        "accounting@example-studio.com",
        None,
        Subscription::Active,
        Some((1250, Period::Month)),
        Some(3),
        "microsoft365.com",
    ),
    (
        "Bank — business portal",
        "0042 1187",
        Some("NBSWY3DPO5XXE3DE"),
        Subscription::Free,
        None,
        None,
        "bank.example.com",
    ),
    (
        "GitHub",
        "dev@example-studio.com",
        Some("ONSWG4TFORZWK3DQ"),
        Subscription::Free,
        None,
        None,
        "github.com",
    ),
    (
        "Webflow",
        "design@example-studio.com",
        None,
        Subscription::Pending,
        Some((2900, Period::Month)),
        Some(1),
        "webflow.com",
    ),
    (
        "Slack",
        "team@example-studio.com",
        None,
        Subscription::Off,
        None,
        None,
        "slack.com",
    ),
    (
        "Office router",
        "admin",
        None,
        Subscription::Free,
        None,
        None,
        "192.168.1.1",
    ),
    (
        "Canva",
        "design@example-studio.com",
        None,
        Subscription::Active,
        Some((11000, Period::Year)),
        Some(1),
        "canva.com",
    ),
    (
        "Dropbox",
        "studio@example-studio.com",
        None,
        Subscription::Off,
        None,
        None,
        "dropbox.com",
    ),
];

/// given, family, company, title, email, phone, city, labels, favourite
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
pub fn create(path: &Path) -> anyhow::Result<()> {
    let mut v = Vault::create(path, PASSWORD, KdfParams::insecure_for_tests())?;
    let home = v.home_space();
    let now = cleis_core::now();
    // A personal folder (D-62).
    v.create_space(
        "Banking",
        SpaceKind::Personal,
        EncryptionMode::EndToEnd,
        false,
    )?;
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
    let space_of = |name: &str| match name {
        "Figma" | "Adobe Creative Cloud" | "Webflow" => org["Design"],
        "Microsoft 365" | "Bank — business portal" => org["Accounting"],
        "GitHub" | "Cloudflare" | "OVHcloud" => org["Dev"],
        "Canva" => org["Interns"],
        "Dropbox" => home,
        _ => org["General"],
    };
    let mut entries = vec![];
    for (i, (name, user, totp, sub, price, lic, url)) in ROWS.iter().enumerate() {
        let mut e = Entry::new(space_of(name), *name);
        e.username = (*user).into();
        e.password = format!(
            "Demo-{}-{:04}!x",
            name.split_whitespace().next().unwrap_or("x"),
            1000 + i * 37
        );
        e.totp = totp.and_then(|t| Totp::from_base32(t).ok());
        e.subscription = *sub;
        e.price = price.map(|(c, p)| Money::new(c, "EUR", Some(p)));
        e.licenses = *lic;
        e.urls = vec![(*url).into()];
        // Health report (screen 12): a weak and reused password, an old weak one.
        match *name {
            "Notion" | "Slack" | "Dropbox" => e.password = "Studio2024".into(),
            "Office router" => e.password = "admin1234".into(),
            "Microsoft 365" => e.password = "Compta2025".into(),
            _ => {}
        }
        e.favorite = matches!(*name, "Figma" | "GitHub" | "OVHcloud");
        // D-113 (mockup 50b): signed in with the studio's Google account.
        if matches!(*name, "Canva" | "Webflow") {
            e.sign_in = Some(cleis_core::SignIn::new("Google", "#e5683c"));
        }
        e.password_changed = now - (i as i64 * 41 + 3) * 86_400;
        // D-120: dates counted from today, so that "Renew soon" comes by itself (Notion, monthly,
        // 5 days) and Figma's renewal stays ahead.
        let in_days = |d: i64| {
            let (y, m, dd) = crate::format::civil(cleis_core::entry::today_days() + d);
            format!("{y:04}-{m:02}-{dd:02}")
        };
        if *name == "Figma" {
            e.notes = "Team account · invoices in the studio's name".into();
            e.renewal = Some(in_days(45));
        }
        if *name == "Notion" {
            e.renewal = Some(in_days(5));
        }
        // D-102: recovery keys (fictitious codes), one set nearly spent.
        let codes = |n: usize, seed: &str| -> Vec<String> {
            (0..n)
                .map(|k| {
                    let h = seamline_crypto::fingerprint(format!("{seed}{k}").as_bytes());
                    let a: String = h
                        .rsplit(':')
                        .next()
                        .unwrap_or_default()
                        .chars()
                        .filter(char::is_ascii_alphanumeric)
                        .collect();
                    format!("{}-{}", &a[..4], &a[4..8]).to_lowercase()
                })
                .collect()
        };
        match *name {
            "GitHub" => {
                e.add_recovery(codes(16, "gh"));
            }
            "Google Workspace" => {
                e.add_recovery(codes(10, "gw"));
                for c in e.recovery.iter_mut().take(8) {
                    c.used = true;
                }
            }
            "Adobe Creative Cloud" => {
                e.add_recovery(codes(6, "ad"));
                e.recovery[1].used = true;
                e.recovery[4].used = true;
                // D-119: product keys (made up).
                e.add_license_keys(vec![
                    "KT4WQ-9XB2M-7HD3P-2LZQ8".into(),
                    "R7XN2-4QW9K-HD8LM-3TZP6".into(),
                ]);
            }
            _ => {}
        }
        entries.push(e);
    }
    v.put_entries(&entries)?;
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
    if let Some(c) = cs.iter_mut().find(|c| c.given == "Camille")
        && let Some(e) = entries.iter().find(|e| e.name == "Figma")
    {
        c.linked_entries.push(e.id);
    }
    v.put_contacts(&cs)?;
    let camille = cs.iter().find(|c| c.given == "Camille").map(|c| c.id);
    agenda(&v, home, camille)?;
    // The organization's calendar (D-149): its shared events come with the organization.
    let cal = v.create_space(
        "Calendar",
        SpaceKind::Organization,
        EncryptionMode::Standard,
        false,
    )?;
    v.mark_calendar(cal)?;
    // The demo shows Health (off by default since 30/11/2026): its screens and captures.
    let mut prefs = v.preferences()?;
    prefs.tabs.health = true;
    v.set_preferences(&mut prefs)?;
    Ok(())
}

/// Accounts and subscribed links (D-163, D-165): a Microsoft work account with two calendars it
/// can change and one it cannot, a Google account (one's own colour, a read-only calendar left
/// without colour), a link read, a link in error; a Teams meeting today, a Meet call; my calendar
/// published.
fn outside_calendars(
    v: &Vault,
    home: cleis_core::SpaceId,
    mon: i64,
    today: i64,
) -> anyhow::Result<()> {
    use cleis_core::outside::{Details, OutsideCal, OutsideRef, Publish, Source};
    use cleis_core::work::{Colour, Event};
    let now = cleis_core::now();
    let acc = "camille.martin@example-studio.com";
    let outlook = |id: &str, name: &str, colour, can_edit, default, shown| OutsideCal {
        key: format!("ms:{acc}:{id}"),
        source: Source::Outlook {
            account: acc.into(),
            calendar: id.into(),
            can_edit,
            default,
            work: true,
            owner: None,
        },
        name: name.into(),
        colour,
        own: None,
        shown,
        used: true,
        every: 5,
        read: Some(now - 120),
        error: None,
        rename: None,
        org: None,
        tasks: false,
        // Mockup 69e: the account read and written, into its default calendar.
        mine: default,
        // Mockup 73a: each calendar shared on its own.
        share: match name {
            "Shoots" => Some(cleis_core::work::Share::Busy),
            "Company holidays" => Some(cleis_core::work::Share::Nobody),
            _ => None,
        },
        // Mockup 74a: Camille's work calendars kept in Cleis.
        keep: true,
    };
    let gacc = "camille@example-mail.com";
    let google = |id: &str, name: &str, colour, own: Option<&str>, can_edit, default| OutsideCal {
        key: format!("g:{gacc}:{id}"),
        source: Source::Google {
            account: gacc.into(),
            calendar: id.into(),
            can_edit,
            default,
            owner: None,
        },
        name: name.into(),
        colour,
        own: own.map(str::to_owned),
        shown: true,
        used: true,
        every: 5,
        read: Some(now - 180),
        error: None,
        rename: None,
        org: None,
        tasks: false,
        mine: false,
        share: None,
        keep: false,
    };
    let link =
        |id: &str, name: &str, url: &str, colour, every, read, error: Option<&str>| OutsideCal {
            key: format!("ics:{id}"),
            source: Source::Link { url: url.into() },
            name: name.into(),
            colour,
            own: None,
            shown: true,
            used: true,
            every,
            read,
            error: error.map(str::to_owned),
            rename: None,
            org: None,
            tasks: false,
            mine: false,
            share: None,
            keep: false,
        };
    let cals = vec![
        outlook("AAMkCal1", "Calendar", Colour::Blue, true, true, true),
        outlook("AAMkCal2", "Shoots", Colour::Purple, true, false, true),
        outlook(
            "AAMkCal3",
            "Company holidays",
            Colour::Orange,
            false,
            false,
            false,
        ),
        google(gacc, "Camille", Colour::Teal, None, true, true),
        google(
            "family-example@group.calendar.google.com",
            "Family",
            Colour::None,
            Some("#d9a05b"),
            true,
            false,
        ),
        google(
            "en.french#holiday@group.v.calendar.google.com",
            "Holidays in France",
            Colour::None,
            None,
            false,
            false,
        ),
        link(
            "school",
            "School holidays",
            "https://calendar.example-school.com/holidays.ics",
            Colour::Green,
            1440,
            Some(now - 3 * 3600),
            None,
        ),
        link(
            "club",
            "Football club",
            "https://www.example-club.com/feed/u7.ics",
            Colour::Pink,
            1440,
            // Read lately: neither the captures nor the tests reach the network for it.
            Some(now - 600),
            Some("The link answers 404"),
        ),
    ];
    let ext = |cal: &str, id: &str| OutsideRef {
        calendar: cal.into(),
        id: id.into(),
        change: "1".into(),
        ..Default::default()
    };
    let key = |id: &str| format!("ms:{acc}:{id}");
    let gkey = |id: &str| format!("g:{gacc}:{id}");
    let mk = |r: OutsideRef, title: &str, day: i64, start: Option<u16>, mins: u16| {
        let mut e = Event {
            id: crate::outlook::event_id(&r.calendar, &r.id),
            space: home,
            title: title.into(),
            day,
            end_day: day,
            start,
            end: start.map(|s| s + mins),
            created: now,
            updated: now,
            outside: Some(r),
            ..Default::default()
        };
        let fp = crate::outlook::fingerprint(&e);
        if let Some(r) = e.outside.as_mut() {
            r.seen = fp;
        }
        e
    };
    let mut teams = OutsideRef {
        join: Some("https://teams.microsoft.com/l/meetup-join/19%3ameeting_demo".into()),
        web: Some("https://outlook.office.com/calendar/item/demo".into()),
        organizer: Some("Léa Bernard".into()),
        place: Some("Microsoft Teams Meeting".into()),
        answer: Some("tentative".into()),
        ..ext(&key("AAMkCal1"), "AAMkEv1")
    };
    teams.change = "2".into();
    let mut review = mk(
        teams,
        "Client review — Example Client",
        today,
        Some(14 * 60),
        60,
    );
    review.notes = "Agenda: the cut, the music, the delivery dates.".into();
    let events = vec![
        review,
        mk(
            OutsideRef {
                organizer: Some("Hugo Petit".into()),
                answer: Some("organizer".into()),
                ..ext(&key("AAMkCal1"), "AAMkEv2")
            },
            "1:1 with Hugo",
            mon + 3,
            Some(10 * 60),
            30,
        ),
        mk(
            ext(&key("AAMkCal2"), "AAMkEv3"),
            "Location scouting",
            mon + 2,
            Some(9 * 60),
            180,
        ),
        mk(
            OutsideRef {
                join: Some("https://meet.google.com/abc-defg-hij".into()),
                web: Some("https://calendar.google.com/calendar/event?eid=demo".into()),
                organizer: Some("Ana Lopez".into()),
                answer: Some("accepted".into()),
                ..ext(&gkey(gacc), "g-demo-1")
            },
            "Call with the agency",
            mon + 1,
            Some(16 * 60),
            45,
        ),
        mk(
            ext(
                &gkey("family-example@group.calendar.google.com"),
                "g-demo-2",
            ),
            "Dentist",
            mon + 3,
            Some(17 * 60 + 30),
            30,
        ),
        Event {
            end_day: mon + 4 + 14,
            ..mk(
                ext("ics:school", "holidays-xmas@example-school.com"),
                "Christmas holidays",
                mon + 4,
                None,
                0,
            )
        },
    ];
    for e in &events {
        v.put_event(e)?;
    }
    // D-176: the two other computers that open this vault (this one writes itself at opening).
    let now = cleis_core::now();
    for (id, name, os, version, ago) in [
        (
            "demo-pc-studio-0000",
            "PC-STUDIO",
            "Windows",
            "0.3.2",
            3600 * 3,
        ),
        (
            "demo-mac-home-00000",
            "MAC-HOME",
            "macOS",
            "0.3.1",
            86_400 * 4,
        ),
    ] {
        v.put_device(&cleis_core::device::Device {
            id: id.into(),
            name: name.into(),
            os: os.into(),
            version: version.into(),
            first_seen: now - 86_400 * 60,
            last_seen: now - ago,
            forgotten: false,
        })?;
    }
    let mut prefs = v.preferences()?;
    prefs.calendar.outside = cals;
    prefs.calendar.publish = Publish {
        on: true,
        details: Details::Titles,
        token: "k7q2m9x4w1t8r6v3n5c0b2z7ya".into(),
        tasks: false,
        org: String::new(),
    };
    v.set_preferences(&mut prefs)?;
    Ok(())
}

/// The demo's "today": a weekend shows the coming week (weekends hidden), so its Monday.
fn demo_today() -> i64 {
    let real = crate::screens::agenda::today();
    if cleis_core::work::weekday(real) >= 5 {
        cleis_core::work::week_start(real) + 7
    } else {
        real
    }
}

/// My own week of the mockups (Main, Cal-Month, Cal-MyTasks), around today: personal events,
/// tasks with subtasks, one late, one done. The shared ones come with the organization
/// (`agenda_shared`).
fn agenda(
    v: &Vault,
    home: cleis_core::SpaceId,
    camille: Option<cleis_core::ContactId>,
) -> anyhow::Result<()> {
    use cleis_core::work::{Colour, Event, Person, Subtask, Task};
    let real = crate::screens::agenda::today();
    let today = demo_today();
    let mon = cleis_core::work::week_start(today);
    let now = cleis_core::now();
    let ev = |title: &str, day: i64, start: Option<u16>, mins: u16, colour: Colour| Event {
        space: home,
        title: title.into(),
        day,
        end_day: day,
        start,
        end: start.map(|s| s + mins),
        colour,
        created: now,
        updated: now,
        ..Default::default()
    };
    let events = vec![
        Event {
            people: camille.map(Person::Contact).into_iter().collect(),
            reminder: Some(15),
            ..ev(
                "Call Camille Dubois",
                mon + 1,
                Some(11 * 60),
                30,
                Colour::None,
            )
        },
        Event {
            private: true,
            ..ev("Dentist", mon + 3, Some(8 * 60 + 30), 45, Colour::None)
        },
        ev(
            "Studio Christmas lunch",
            mon + 16,
            Some(12 * 60 + 30),
            120,
            Colour::None,
        ),
        Event {
            end_day: mon + 8,
            ..ev("Shoot — Example Hotels", mon + 7, None, 0, Colour::Teal)
        },
    ];
    for e in &events {
        v.put_event(e)?;
    }
    outside_calendars(v, home, mon, today)?;
    let task = |title: &str, day: Option<i64>, mins: Option<u32>| Task {
        space: home,
        title: title.into(),
        day,
        duration: mins,
        created: now,
        updated: now,
        ..Default::default()
    };
    let sub = |t: &str, done: bool| Subtask {
        title: t.into(),
        done,
    };
    let tasks = vec![
        Task {
            notes: "Ask for the new paper prices first.".into(),
            ..task("Send the revised quote", Some(real - 1), Some(30))
        },
        Task {
            subtasks: vec![
                sub("Sitemap", true),
                sub("Hero section", true),
                sub("Services grid", false),
                sub("Case studies", false),
                sub("Contact block", false),
            ],
            notes:
                "Grid of 6 services. The copy arrives Friday: leave the hero text as a placeholder."
                    .into(),
            ..task("Homepage wireframes", Some(today), Some(120))
        },
        Task {
            subtasks: vec![
                sub("Outline", false),
                sub("Slides", false),
                sub("Rehearse", false),
            ],
            ..task("Prepare the client demo", Some(today), Some(120))
        },
        Task {
            done: Some(now - 3600),
            ..task("Book the meeting room", Some(today), Some(15))
        },
        task("Brand guidelines", Some(mon), Some(120)),
        task("Retouch key visual", Some(mon), Some(60)),
        task("Newsletter December", Some(mon + 1), Some(180)),
        task("Copy for the homepage", Some(mon + 4), Some(180)),
        Task {
            end_day: Some(mon + 4),
            ..task("Edit — Example Hotels", Some(mon + 2), Some(16 * 60))
        },
        task("Order business cards", None, None),
    ];
    for t in &tasks {
        v.put_task(t)?;
    }
    Ok(())
}

/// The organization's side of the demo calendar (mockups Main, Cal-Team, Cal-People,
/// Notifications): shared events and tasks in its calendar, answers, two groups, what Hugo
/// and Ines publish of their own calendars, and the people listed under People.
pub fn agenda_shared(s: &mut crate::app::Session) {
    use cleis_core::work::{
        Answer, Colour, Event, Group, Mirror, MirrorItem, Person, Repeat, Reply, Share, Task,
    };
    let Some(space) = s.agenda.spaces.first().map(|sp| sp.id) else {
        return;
    };
    let Some(st) = s.org.as_ref().and_then(|o| o.state.as_ref()) else {
        return;
    };
    let me = st.me.id;
    let id = |name: &str| {
        st.members
            .iter()
            .find(|m| m.name.starts_with(name))
            .map(|m| m.id)
            .unwrap_or(me)
    };
    let (hugo, ines, sarah, tom) = (id("Hugo"), id("Ines"), id("Sarah"), id("Tom"));
    let today = demo_today();
    let mon = cleis_core::work::week_start(today);
    let now = cleis_core::now();
    let ev = |author,
              title: &str,
              day: i64,
              start: Option<u16>,
              mins: u16,
              people: &[cleis_core::MemberId]| Event {
        space,
        author: Some(author),
        title: title.into(),
        day,
        end_day: day,
        start,
        end: start.map(|s| s + mins),
        people: people.iter().map(|m| Person::Member(*m)).collect(),
        created: now - 3600,
        updated: now - 3600,
        ..Default::default()
    };
    let budget = Event {
        invite: true,
        ..ev(
            hugo,
            "Quarterly budget",
            mon + 3,
            Some(16 * 60),
            60,
            &[me, ines],
        )
    };
    let review = Event {
        invite: true,
        ..ev(ines, "Design review", mon + 4, Some(10 * 60), 60, &[me])
    };
    let demo_call = Event {
        colour: Colour::Orange,
        invite: true,
        ..ev(
            me,
            "Client demo — Example Print",
            mon + 4,
            Some(11 * 60),
            90,
            &[hugo, ines],
        )
    };
    let events = vec![
        Event {
            colour: Colour::Accent,
            ..ev(
                me,
                "Kick-off — Site redesign",
                mon,
                Some(10 * 60),
                60,
                &[hugo, ines, sarah],
            )
        },
        Event {
            team: true,
            repeat: Repeat::Monthly,
            ..ev(
                hugo,
                "Monthly all-hands",
                mon + 2,
                Some(9 * 60 + 30),
                60,
                &[],
            )
        },
        ev(
            me,
            "Workshop — Example Print",
            mon + 2,
            Some(10 * 60),
            90,
            &[hugo],
        ),
        budget,
        review,
        demo_call.clone(),
        Event {
            colour: Colour::Purple,
            end_day: mon + 4,
            ..ev(ines, "Day off", mon + 3, None, 0, &[])
        },
    ];
    let task = |author, title: &str, day: i64, mins: u32, who: &[cleis_core::MemberId]| Task {
        space,
        author: Some(author),
        title: title.into(),
        day: Some(day),
        duration: Some(mins),
        assignees: who.iter().map(|m| Person::Member(*m)).collect(),
        created: now - 7200,
        updated: now - 7200,
        ..Default::default()
    };
    let tasks = vec![
        task(hugo, "Copy review", today + 1, 60, &[me]),
        task(me, "Navigation and footer", mon + 3, 180, &[hugo]),
        task(me, "Design tokens", mon + 1, 240, &[ines]),
        task(sarah, "Subtitles — Brand film", mon + 2, 180, &[tom]),
        task(tom, "Export masters", mon + 2, 180, &[tom]),
    ];
    let replies = vec![
        Reply {
            event: demo_call.id,
            member: hugo,
            answer: Answer::Yes,
            day: None,
            start: None,
            note: String::new(),
            at: now - 1800,
        },
        Reply {
            event: demo_call.id,
            member: ines,
            answer: Answer::Other,
            day: Some(mon + 4),
            start: Some(14 * 60),
            note: "The morning is taken by the shoot".into(),
            at: now - 900,
        },
    ];
    let groups = vec![
        Group {
            id: cleis_core::GroupId::new(),
            space: Some(space),
            name: "Studio".into(),
            members: vec![hugo, ines],
            updated: now,
        },
        Group {
            id: cleis_core::GroupId::new(),
            space: Some(space),
            name: "Post-prod".into(),
            members: vec![sarah, tom],
            updated: now,
        },
    ];
    let item = |day: i64, start: Option<u16>, end: Option<u16>, title: &str| MirrorItem {
        day,
        end_day: day,
        start,
        end,
        title: title.into(),
        minutes: None,
        private: false,
        task: false,
    };
    let mirrors = vec![
        Mirror {
            member: hugo,
            space: Some(space),
            share: Share::Members,
            items: vec![
                item(mon, Some(15 * 60), Some(17 * 60), "Colour grading — teaser"),
                item(mon + 1, Some(14 * 60), Some(15 * 60), "Newsletter proofs"),
                // 07/12/2026: a task of Hugo's, listed in My Tasks of the Team view.
                MirrorItem {
                    task: true,
                    minutes: Some(45),
                    ..item(today, Some(11 * 60), None, "Export the teaser")
                },
                // Mockup 59d: a private event, hatched "Busy".
                MirrorItem {
                    private: true,
                    ..item(mon + 2, Some(9 * 60), Some(10 * 60), "")
                },
            ],
            updated: now,
        },
        Mirror {
            member: ines,
            space: Some(space),
            share: Share::Busy,
            items: vec![item(mon + 1, Some(9 * 60), Some(11 * 60), "")],
            updated: now,
        },
    ];
    let v = &s.vault;
    for e in &events {
        let _ = v.put_event(e);
    }
    for t in &tasks {
        let _ = v.put_task(t);
    }
    for r in &replies {
        let _ = v.put_reply(space, r);
    }
    for g in &groups {
        let _ = v.put_group(space, g);
    }
    for m in &mirrors {
        let _ = v.put_mirror(space, m);
    }
    s.prefs.calendar.people = vec![hugo, ines];
    s.prefs.calendar.groups = groups.iter().map(|g| g.id).collect();
    crate::screens::agenda_org::reload(s);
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

/// Item for trying autofill against `design/tools/autofill-form.hta` (`--try-autofill`): its name
/// matches the form's window title. Fictitious values.
pub fn add_autofill_sample(path: &Path) -> anyhow::Result<()> {
    let v = cleis_store::LockedVault::open(path)?.unlock(PASSWORD)?;
    let mut e = Entry::new(v.home_space(), "Example Login");
    e.username = "ines@example-studio.com".into();
    e.password = "Sample-Pass-2026!".into();
    e.totp = Totp::from_base32("JBSWY3DPEHPK3PXP").ok();
    e.urls = vec!["https://login.example-studio.com".into()];
    v.put_entry(&e)?;
    Ok(())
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
    let calendars: Vec<SpaceId> = s.agenda.spaces.iter().map(|x| x.id).collect();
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
            items: s.entries.iter().filter(|e| e.space == *id).count() as u32,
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
    let mut events = vec![];
    let ev =
        |seq: u64, at: i64, who: usize, action: Action, item: &str, space: &str, device: &str| {
            Event {
                seq,
                at,
                member: Some(members[who].id),
                device: device.into(),
                action,
                space: (!space.is_empty()).then(|| sp(space)),
                item: None,
                detail: (!item.is_empty())
                    .then(|| {
                        let (i, f) = item.split_once(" · ").unwrap_or((item, ""));
                        serde_json::to_vec(&EventDetail {
                            item: i.into(),
                            field: f.into(),
                        })
                        .ok()
                    })
                    .flatten()
                    .and_then(|d| {
                        // Accounting is reserved: its details go to the Super Admin key.
                        let k = if space == "Accounting" {
                            &super_kp
                        } else {
                            &org_kp
                        };
                        seamline_crypto::seal_to(&k.public(), DETAIL_CONTEXT, &d).ok()
                    }),
                note: String::new(),
            }
        };
    let h = |hh: i64, mm: i64| today + hh * 3600 + mm * 60;
    let y = |hh: i64, mm: i64| today - 86_400 + hh * 3600 + mm * 60;
    events.push(ev(
        214,
        h(11, 31),
        1,
        Action::Copied,
        "Figma · password",
        "Design",
        "PC-HUGO · Windows 11",
    ));
    events.push(ev(
        213,
        h(11, 29),
        4,
        Action::Filled,
        "Canva",
        "Interns",
        "MAC-TOM · macOS 14",
    ));
    events.push(ev(
        212,
        h(10, 58),
        2,
        Action::Viewed,
        "Bank — business portal",
        "Accounting",
        "PC-INES · Windows 11",
    ));
    events.push(ev(
        211,
        h(10, 47),
        1,
        Action::SignedIn,
        "",
        "",
        "PC-HUGO · Windows 11",
    ));
    events.push(ev(
        210,
        h(9, 40),
        0,
        Action::Edited,
        "OVHcloud · password",
        "Dev",
        "MAC-LEA · macOS 15",
    ));
    events.push(ev(
        209,
        h(9, 38),
        0,
        Action::Created,
        "Webflow",
        "Design",
        "MAC-LEA · macOS 15",
    ));
    events.push(ev(
        208,
        y(18, 2),
        0,
        // Audit L-15: as the app records it (vCard export of shared contacts).
        Action::Exported,
        "5 contacts",
        "General",
        "MAC-LEA · macOS 15",
    ));
    events.push(ev(
        207,
        y(17, 30),
        2,
        Action::Copied,
        "Microsoft 365 · username",
        "Accounting",
        "PC-INES · Windows 11",
    ));
    events.push(ev(
        206,
        y(16, 12),
        1,
        Action::Deleted,
        "Old hosting",
        "Dev",
        "PC-HUGO · Windows 11",
    ));
    events.push(ev(
        205,
        y(15, 44),
        4,
        Action::Filled,
        "Google Workspace",
        "Interns",
        "MAC-TOM · macOS 14",
    ));
    events.push(ev(
        204,
        y(11, 20),
        3,
        Action::Viewed,
        "Slack",
        "General",
        "PC-SARAH · Windows 10",
    ));
    events.push(ev(
        203,
        y(9, 5),
        1,
        Action::Edited,
        "GitHub · 2FA code",
        "Dev",
        "PC-HUGO · Windows 11",
    ));
    events.push(ev(
        202,
        today - 4 * 86_400 + 9 * 3600 + 3 * 60,
        4,
        Action::SignedIn,
        "",
        "",
        "MAC-TOM · macOS 14",
    ));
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
            at: h(11, 30).min(now),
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
        .chain(s.agenda.spaces.iter().map(|x| (x.id, x.name.clone())))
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
        log: Some(LogPage { total: 214, events }),
        log_days: Some(7),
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
            host_dir: None,
            offline_days: None,
            pin_hours: None,
            pin_len: None,
            pin_until: None,
            folder: None,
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
    });
}

/// A second organization for the vault-tabs mockups (32 to 32d, D-69): Lea is a member of
/// "Acme Partners", with two spaces and three items.
pub fn second_org(s: &mut crate::app::Session) {
    use cleis_core::org::*;
    let Some(first) = s.org.as_ref().and_then(|o| o.state.clone()) else {
        return;
    };
    let mut ids = vec![];
    for name in ["Shared", "Projects"] {
        let id = s
            .spaces
            .iter()
            .find(|x| x.name == name)
            .map(|x| x.id)
            .or_else(|| {
                s.vault
                    .create_space(
                        name,
                        SpaceKind::Organization,
                        EncryptionMode::Standard,
                        false,
                    )
                    .ok()
            });
        if let Some(id) = id {
            ids.push(id);
        }
    }
    if ids.len() < 2 {
        return;
    }
    for (name, user, sp, url) in [
        (
            "Acme portal",
            "lea@example-acme.com",
            0,
            "portal.example-acme.com",
        ),
        (
            "Shared drive",
            "partners@example-acme.com",
            0,
            "drive.example-acme.com",
        ),
        (
            "Jira",
            "lea.martin@example-acme.com",
            1,
            "acme.example-jira.com",
        ),
    ] {
        if s.entries.iter().any(|e| e.name == name) {
            continue;
        }
        let mut e = Entry::new(ids[sp], name);
        e.username = user.into();
        e.password = format!(
            "Demo-{}-2048!x",
            name.split_whitespace().next().unwrap_or("x")
        );
        e.urls = vec![url.into()];
        let _ = s.vault.put_entry(&e);
    }
    let _ = crate::sync::reload(s);
    let now = cleis_core::now();
    let mut me = first.me.clone();
    me.id = cleis_core::MemberId::new();
    me.role = "member".into();
    me.email = "lea@example-acme.com".into();
    me.spaces = ids.clone();
    let mut other = me.clone();
    other.id = cleis_core::MemberId::new();
    other.name = "Paul Lefèvre".into();
    other.email = "paul@example-acme.com".into();
    other.role = SUPER_ADMIN.into();
    let spaces = ids
        .iter()
        .map(|id| SpaceView {
            id: *id,
            sealed: vec![],
            mode: SpaceMode::Standard,
            key_gen: 1,
            wrapped: None,
            org_wrapped: None,
            recovery_wrapped: None,
            reserved: false,
            members: vec![me.id, other.id],
            items: s.entries.iter().filter(|e| e.space == *id).count() as u32,
            needs_rekey: false,
            owner: None,
            escrowed: false,
            escrow: None,
        })
        .collect();
    let mut st = first;
    st.org.id = uuid::Uuid::from_u128(0xac3e_0001);
    st.org.name = "Acme Partners".into();
    st.me = me.clone();
    st.members = vec![other, me.clone()];
    st.invites = vec![];
    st.spaces = spaces;
    st.events = 0;
    let names = ids
        .iter()
        .zip(["Shared", "Projects"])
        .map(|(id, n)| (*id, n.to_owned()))
        .collect();
    s.orgs_idle.push(crate::org::OrgSession {
        m: crate::org::Membership {
            org: st.org.id,
            name: "Acme Partners".into(),
            address: "vault.example-acme.com:8443".into(),
            pins: vec![],
            member: me.id,
            addresses: vec![],
            mine: vec![],
        },
        token: None,
        local: crate::org::Local {
            last_ok: Some(now - 300),
            ..Default::default()
        },
        state: Some(st),
        busy: false,
        again: false,
        last_attempt: None,
        error: None,
        org_key: None,
        super_key: None,
        full: vec![],
        making: Default::default(),
        full_after: None,
        code: None,
        names,
        hidden: Default::default(),
        pin: None,
        offline_locked: false,
        ui: Default::default(),
        profile_sent: true,
        live: Default::default(),
    });
    s.refilter();
}

/// The Library of the mockups (Lib-Projects, Lib-Project, Lib-Wiki, Lib-Table): a Project
/// Table with its projects, a project's page with its tasks and notes, workflows, clients, a
/// social media planning, private notes.
pub fn library(s: &mut crate::app::Session) {
    use cleis_core::PageId;
    use cleis_core::library::{Block, BlockKind, Cell, NodeKind, PageDoc, Place};
    use cleis_core::templates::{self, Template};
    let tr = |x: &str| crate::i18n::tr_dynamic(x);
    // The team's pages in the organization's section (its calendar space), the rest Private.
    let home = s.vault.home_space();
    let team = s.agenda.spaces.first().map(|x| x.id).unwrap_or(home);
    let (general, design) = (team, team);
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
    let mut docs: Vec<(cleis_core::SpaceId, PageDoc)> = vec![];
    let mut order = 0.;
    let mut page = |space, kind, title: &str, icon: Option<&str>, parent: Option<PageId>| {
        let d = PageDoc::new(PageId::new(), kind, title, parent);
        if let Some(i) = icon {
            let _ = d.set_icon(Some(i));
        }
        order += 1.;
        let _ = d.set_order(order);
        if let Some(m) = me {
            let _ = d.set_author(m);
            d.touch(Some(m));
        }
        (space, d)
    };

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
    // D-164 mockups: a Shoots table linked from the projects (relation), its days summed
    // (rollup), tags, the client's e-mail, the last change.
    use cleis_core::library::{Choice, Field, FieldKind, Rollup, View, ViewKind};
    let shoots = PageDoc::new(PageId::new(), NodeKind::Table, &tr("Shoots"), None);
    let _ = shoots.set_icon(Some("🎬"));
    let _ = shoots.set_order(1.5);
    for f in [
        Field {
            id: cleis_core::library::TITLE.into(),
            name: tr("Shoot"),
            kind: FieldKind::Title,
            width: None,
        },
        Field {
            id: "days".into(),
            name: tr("Days"),
            kind: FieldKind::Number { decimals: 0 },
            width: None,
        },
        Field {
            id: "date".into(),
            name: tr("Date"),
            kind: FieldKind::Date,
            width: None,
        },
        Field {
            id: "booked".into(),
            name: tr("Crew booked"),
            kind: FieldKind::Checkbox,
            width: None,
        },
    ] {
        let _ = shoots.put_field(&f);
    }
    let _ = shoots.put_view(&View::new(&tr("Table"), ViewKind::Table));
    let mut shoot_ids = vec![];
    for (i, (title, days, at, booked)) in [
        ("Hotel lobby", 2.0, 9, true),
        ("Spa and pool", 1.0, 10, true),
        ("Rooftop at dusk", 1.0, 16, false),
        ("Interviews", 2.0, 23, false),
        ("Studio packshots", 1.0, 30, true),
    ]
    .into_iter()
    .enumerate()
    {
        let r = templates::new_row(&shoots, PageId::new(), &tr(title));
        let _ = r.set_order(i as f64);
        let _ = r.set_cell("days", Some(&Cell::Number(days)));
        let _ = r.set_cell("date", Some(&Cell::Date(today + at)));
        let _ = r.set_cell("booked", Some(&Cell::Bool(booked)));
        shoot_ids.push(r.id);
        docs.push((general, r));
    }
    let tags = vec![
        Choice::new(&tr("Video"), Some("set")),
        Choice::new(&tr("Print"), Some("auto")),
        Choice::new(&tr("Web"), Some("ok")),
        Choice::new(&tr("Urgent"), Some("danger")),
    ];
    for f in [
        Field {
            id: "tags".into(),
            name: tr("Tags"),
            kind: FieldKind::Multi {
                options: tags.clone(),
            },
            width: None,
        },
        Field {
            id: "shoots".into(),
            name: tr("Shoots"),
            kind: FieldKind::Relation {
                table: Some(shoots.id),
            },
            width: None,
        },
        Field {
            id: "shoot_days".into(),
            name: tr("Shoot days"),
            kind: FieldKind::Rollup {
                relation: "shoots".into(),
                field: "days".into(),
                how: Rollup::Sum,
            },
            width: None,
        },
        Field {
            id: "email".into(),
            name: tr("Client e-mail"),
            kind: FieldKind::Email,
            width: None,
        },
        Field {
            id: "edited".into(),
            name: tr("Last edited"),
            kind: FieldKind::Edited,
            width: None,
        },
        Field {
            id: "start".into(),
            name: tr("Start"),
            kind: FieldKind::Date,
            width: None,
        },
    ] {
        let _ = projects.put_field(&f);
    }
    // D-164: a gallery, a list, a timeline from Start to Due.
    for (name, kind) in [
        ("Gallery", ViewKind::Gallery),
        ("List", ViewKind::List),
        ("Timeline", ViewKind::Timeline),
    ] {
        let mut v = View::new(&tr(name), kind);
        if kind == ViewKind::Timeline {
            v.date = Some("start".into());
            v.until = Some("due".into());
        }
        let _ = projects.put_view(&v);
    }
    let mut site = None;
    for (i, (no, client, _kind, title, status, billing, people, due, _)) in rows.iter().enumerate()
    {
        let r = templates::new_row(&projects, PageId::new(), &tr(title));
        let tag_ids: Vec<String> = match i % 4 {
            0 => vec![tags[2].id.clone(), tags[3].id.clone()],
            1 => vec![tags[0].id.clone()],
            2 => vec![tags[0].id.clone(), tags[2].id.clone()],
            _ => vec![tags[1].id.clone()],
        };
        let _ = r.set_cell("tags", Some(&Cell::Choices(tag_ids)));
        if i == 1 {
            let _ = r.set_cell("shoots", Some(&Cell::Pages(shoot_ids[..3].to_vec())));
        }
        if i == 2 {
            let _ = r.set_cell("shoots", Some(&Cell::Pages(shoot_ids[3..].to_vec())));
        }
        let _ = r.set_cell(
            "email",
            Some(&Cell::Text(format!(
                "hello@example-client{}.com",
                client + 1
            ))),
        );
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
            let _ = r.set_cell(
                "start",
                Some(&Cell::Date(today + due - 10 - (i as i64 % 3) * 7)),
            );
        }
        if let Some(m) = me {
            let _ = r.set_author(m);
            r.touch(who("Ines").or(Some(m)));
        }
        if i == 0 {
            site = Some(r.id);
            // Its notes: a meeting page under it.
            let notes = templates::build(
                Template::MeetingNotes,
                PageId::new(),
                &tr("Kick-off — notes"),
                Some(r.id),
                None,
                &tr,
            );
            let blocks = notes.blocks();
            if let Some(b) = blocks.get(1) {
                let _ = notes.set_text(&b.id, &tr("Goals, pages, calendar"));
            }
            // D-168: a mention of the project (its "Linked from"), comments on it.
            if let Some(b) = blocks.get(2) {
                let label = tr("Site redesign");
                let text = format!("{} {label}", tr("Scope agreed for"));
                let mut rich = cleis_core::inline::Rich::from_source(&text);
                let from = text.len() - label.len();
                rich.set(
                    from..text.len(),
                    &cleis_core::inline::Mark::Link(Some(format!("cleis:page:{}", r.id))),
                    true,
                );
                let _ = notes.set_text(&b.id, &rich.to_source());
            }
            let mut c1 = cleis_core::library::Comment::new(
                who("Ines"),
                &tr("The client wants the home page first."),
            );
            c1.at -= 2 * 3600;
            let brief = page(
                general,
                NodeKind::Page,
                &tr("Wireframe brief"),
                None,
                Some(r.id),
            );
            let _ = brief.1.put_comment(&c1);
            let _ = brief.1.put_comment(&cleis_core::library::Comment::new(
                who("Hugo"),
                &tr("Wireframes on Thursday, then the review."),
            ));
            let mut done = cleis_core::library::Comment::new(me, &tr("Hosting checked."));
            done.resolved = true;
            done.at -= 86_400;
            let _ = brief.1.put_comment(&done);
            // D-171: a handbook with the new blocks; the brief shows its contact block,
            // synced, and the handbook as a preview.
            let (_, hb) = page(
                general,
                NodeKind::Page,
                &tr("Studio handbook"),
                Some("emoji:📘"),
                None,
            );
            let add = |b: Block| {
                let _ = hb.insert(Place::End, &b);
            };
            add(Block::new(BlockKind::Toc, ""));
            add(Block::new(BlockKind::H2, &tr("Rates")));
            let mut cols = Block::new(BlockKind::Columns, "");
            for (head, text) in [
                (
                    tr("Print"),
                    tr("Posters, flyers and books: priced by the sheet, proofs included."),
                ),
                (
                    tr("Web"),
                    tr("Sites and shops: priced by the day, hosting billed apart."),
                ),
            ] {
                cols.tabs.push(cleis_core::library::BlockTab {
                    id: Block::new(BlockKind::Text, "").id,
                    title: String::new(),
                    children: vec![
                        Block::new(BlockKind::H3, &head),
                        Block::new(BlockKind::Text, &text),
                    ],
                });
            }
            add(cols);
            add(Block::new(
                BlockKind::Equation,
                r"\text{Price} = \sum_{i=1}^{n} h_i \, r_i \times (1 + \tau)",
            ));
            add(Block::new(BlockKind::H2, &tr("Suppliers")));
            let mut bm = Block::new(BlockKind::Bookmark, "Example Print — Posters and prints");
            bm.target = Some("https://example-print.com/".into());
            bm.view = Some(tr(
                "Offset and digital printing for studios: posters, books, packaging. Proofs in 48 hours.",
            ));
            bm.icon = Some("Example Print".into());
            add(bm);
            add(Block::new(BlockKind::H2, &tr("Contacts")));
            let mut sync = Block::new(BlockKind::Synced, "");
            sync.children = vec![
                Block::new(
                    BlockKind::Text,
                    &tr("**Studio**: +33 1 99 00 12 34 · hello@example-studio.com"),
                ),
                Block::new(
                    BlockKind::Text,
                    &tr("Open Monday to Friday, 9:00 to 18:00."),
                ),
            ];
            let sync_key = crate::screens::lib_blocks::synced_key(hb.id, &sync.id);
            add(sync);
            let mut copy = Block::new(BlockKind::Synced, "");
            copy.target = Some(sync_key);
            let _ = brief.1.insert(Place::End, &copy);
            let mut prev = Block::new(BlockKind::Link, "");
            prev.target = Some(format!("page:{}", hb.id));
            prev.view = Some("preview".into());
            let _ = brief.1.insert(Place::End, &prev);
            docs.push((general, hb));
            docs.push((general, notes));
            docs.push(brief);
            let first = r.blocks().first().map(|b| b.id.clone());
            if let Some(f) = first {
                let _ = r.insert(
                    Place::Before(f),
                    &Block::new(
                        BlockKind::Text,
                        &tr("A new site for **Example Print**: six services, case studies, a contact block. Brief in [the shared folder](https://example-print.com/brief)."),
                    ),
                );
            }
        }
        docs.push((general, r));
    }
    docs.push((general, projects));
    docs.push((general, shoots));

    // Workflows, with two pages under it.
    let (_, wf) = page(
        general,
        NodeKind::Page,
        &tr("Workflows"),
        Some("cleis:kanban"),
        None,
    );
    let wf_id = wf.id;
    let built = templates::build(Template::Workflow, PageId::new(), "", None, None, &tr);
    for b in built.blocks() {
        let _ = wf.insert(Place::End, &b);
    }
    docs.push((general, wf));
    docs.push(page(
        general,
        NodeKind::Page,
        &tr("Colmap tracking"),
        None,
        Some(wf_id),
    ));
    let (sp, grading) = page(
        general,
        NodeKind::Page,
        &tr("Colour grading"),
        Some("emoji:🎨"),
        Some(wf_id),
    );
    for (k, text) in [
        (BlockKind::H2, "Before grading"),
        (BlockKind::Task, "Export the timeline as **XML**"),
        (BlockKind::Task, "Check the `LUT` of the camera"),
        (BlockKind::H2, "Settings"),
        (BlockKind::Bullet, "Colour space: Rec. 709"),
        (BlockKind::Bullet, "Gamma 2.4, *never* 2.2"),
        (BlockKind::Quote, "Grade on the calibrated screen only."),
    ] {
        let _ = grading.insert(Place::End, &Block::new(k, &tr(text)));
    }
    docs.push((sp, grading));
    // Clients: a folder with a page per client.
    let (_, clients) = page(general, NodeKind::Folder, &tr("Clients"), None, None);
    let cid = clients.id;
    docs.push((general, clients));
    docs.push(page(
        general,
        NodeKind::Page,
        "Example Hotels",
        Some("emoji:🏨"),
        Some(cid),
    ));
    docs.push(page(
        general,
        NodeKind::Page,
        "Example Print",
        None,
        Some(cid),
    ));
    docs.push(page(
        general,
        NodeKind::Page,
        &tr("Gear and tools"),
        Some("emoji:🎥"),
        None,
    ));

    // Social media planning, in a Strategy folder made by the team.
    let (_, strategy) = page(
        design,
        NodeKind::Folder,
        &tr("Strategy"),
        Some("emoji:🧠"),
        None,
    );
    let strategy_id = strategy.id;
    docs.push((design, strategy));
    let opts = templates::options(Template::SocialPlanning, "EUR", &tr);
    let social = templates::build(
        Template::SocialPlanning,
        PageId::new(),
        &tr("Social media planning"),
        Some(strategy_id),
        opts.as_ref(),
        &tr,
    );
    let sc = |field: &str, label: &str| -> Option<Cell> {
        social
            .fields()
            .iter()
            .find(|f| f.id == field)
            .and_then(|f| match &f.kind {
                cleis_core::library::FieldKind::Choice { options } => options
                    .iter()
                    .find(|o| o.label == tr(label))
                    .map(|o| Cell::Choice(o.id.clone())),
                cleis_core::library::FieldKind::Multi { options } => options
                    .iter()
                    .find(|o| o.label == tr(label))
                    .map(|o| Cell::Choices(vec![o.id.clone()])),
                _ => None,
            })
    };
    let posts: [(i64, &str, &str, &str, &str, &str, &str); 6] = [
        (
            -14,
            "Culture post",
            "Ines",
            "Instagram",
            "Carousel",
            "Between the Winter Games, the elections and the World Cup, culture stays at the heart of what we do. All year we will share a few cultural picks.",
            "Published",
        ),
        (
            -14,
            "Culture post",
            "Ines",
            "LinkedIn",
            "Carousel",
            "Culture stays at the heart of our work. All year long we will suggest a few exciting cultural picks — starting with January and February.",
            "Published",
        ),
        (
            2,
            "New year film",
            "Ines",
            "LinkedIn",
            "Video",
            "",
            "Scheduled",
        ),
        (
            2,
            "New year film",
            "Ines",
            "Instagram",
            "Reel",
            "",
            "Scheduled",
        ),
        (
            6,
            "Call for video makers",
            "Tom",
            "Instagram",
            "Story",
            "Calling all talents: we are looking for social media video partners. Mobile-first, sharp on hooks and rhythm? Details and application: link in bio.",
            "Scheduled",
        ),
        (
            9,
            "Behind the scenes — shoot",
            "Tom",
            "Instagram",
            "Reel",
            "",
            "Draft",
        ),
    ];
    for (i, (d, title, p, net, fmt, text, state)) in posts.iter().enumerate() {
        let r = templates::new_row(&social, PageId::new(), title);
        let _ = r.set_order(i as f64);
        let _ = r.set_cell("date", Some(&Cell::Date(today + d)));
        if let Some(m) = who(p) {
            let _ = r.set_cell("person", Some(&Cell::People(vec![m])));
        }
        let _ = r.set_cell("network", sc("network", net).as_ref());
        let _ = r.set_cell("format", sc("format", fmt).as_ref());
        if !text.is_empty() {
            let _ = r.set_cell("text", Some(&Cell::Text((*text).into())));
        }
        let _ = r.set_cell("state", sc("state", state).as_ref());
        docs.push((design, r));
    }
    // A view per month of its posts (09/12/2026), as a planning keeps by itself.
    let month_name =
        |y: i64, m: u32| format!("{} {y}", tr(cleis_core::work::MONTHS[m as usize - 1]));
    for v in cleis_core::library::missing_month_views(
        &social.views(),
        posts.iter().map(|p| today + p.0),
        &month_name,
    ) {
        let _ = social.put_view(&v);
    }
    let social_id = social.id;
    // Its posts on the calendar (a layer From Cleis, ticked in the demo).
    s.prefs
        .calendar
        .tables
        .insert(format!("table:{}", social.id));
    docs.push((design, social));

    // Private notes.
    let (_, notes) = page(home, NodeKind::Page, &tr("Notes"), None, None);
    let _ = notes.insert(
        Place::End,
        &Block::new(BlockKind::Task, &tr("Renew the domain names")),
    );
    let _ = notes.insert(
        Place::End,
        &Block::new(
            BlockKind::Text,
            &tr("Ideas for the studio's site: a page per workflow."),
        ),
    );
    docs.push((home, notes));
    // A page of gear: its text styled, a simple table (D-153).
    let (_, kit) = page(
        home,
        NodeKind::Page,
        &tr("Camera kit"),
        Some("emoji:📷"),
        None,
    );
    let _ = kit.insert(
        Place::End,
        &Block::new(
            BlockKind::Text,
            &tr("Kit for the **brand film** shoot: check the <c:red>batteries</c> the day before, *not* on the morning."),
        ),
    );
    let _ = kit.insert(
        Place::End,
        &Block::new(BlockKind::H2, &tr("Bodies and lenses")),
    );
    let mut g = PageDoc::new_grid(0, 0);
    let rows = [
        [tr("Item"), tr("Detail"), tr("Value")],
        [tr("Body"), tr("Full frame, 24 MP"), "1 800 €".to_owned()],
        [tr("Lens"), tr("24-70 mm f/2.8"), "1 200 €".to_owned()],
        [tr("Lens"), tr("85 mm f/1.8"), "500 €".to_owned()],
        [
            tr("Batteries"),
            tr("4, charged the day before"),
            "240 €".to_owned(),
        ],
    ];
    g.children = rows
        .iter()
        .map(|r| {
            Block::new(BlockKind::Row, "")
                .with_children(r.iter().map(|c| Block::new(BlockKind::Text, c)).collect())
        })
        .collect();
    let _ = kit.insert(Place::End, &g);
    let _ = kit.insert(
        Place::End,
        &Block::new(BlockKind::Text, &tr("Insurance renewed until `2027-06`.")),
    );
    docs.push((home, kit));
    docs.push(page(
        home,
        NodeKind::Page,
        &tr("Reading list"),
        Some("emoji:📚"),
        None,
    ));

    // Files (D-157): two folders; the brief shown at the end of the Camera kit page too.
    if let Some((_, brief)) = library_files(s, &mut docs, general, home)
        && let Some((_, kit)) = docs.iter().find(|(_, d)| d.title() == tr("Camera kit"))
    {
        let mut b = Block::new(BlockKind::File, "");
        b.target = Some(cleis_core::library::Target::Page(brief).key());
        let _ = kit.insert(Place::End, &b);
    }
    let projects_id = docs
        .iter()
        .find(|(_, d)| d.kind() == NodeKind::Table)
        .map(|(_, d)| d.id);
    for (sp, d) in &docs {
        let _ = s
            .vault
            .put_page(d.id, *sp, cleis_core::now(), &d.to_bytes());
    }
    // The project's tasks of the calendar.
    if let Some(site) = site {
        for k in s.agenda.tasks.iter_mut() {
            if [
                "Homepage wire",
                "Navigation and",
                "Copy for the ho",
                "Design tokens",
                "Brand guidelines",
            ]
            .iter()
            .any(|p| k.title.starts_with(p))
            {
                k.page = Some(site);
                let _ = s.vault.put_task(k);
            }
        }
    }
    s.prefs.library.favorites = [projects_id, Some(social_id)]
        .into_iter()
        .flatten()
        .map(|i| i.to_string())
        .collect();
    s.prefs.library.open.insert(wf_id.to_string());
    s.prefs.library.open.insert(cid.to_string());
    s.prefs.library.open.insert(strategy_id.to_string());
    s.library = Default::default();
}

/// Screenshots of the Library: `--lib projects|person|board|calendar|project|workflow|grading|
/// social|new|options|context|emoji|insert|trash|templates|rich|textbar|grid-menu|edit|mention|select|
/// files|viewer|viewer-sheet|viewer-doc|protection|uploading`.
pub fn library_shot(
    app: &mut crate::app::CleisApp,
    what: &str,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<crate::app::CleisApp>,
) {
    use cleis_core::library::NodeKind;
    let Some(s) = app.session() else { return };
    s.tab = crate::app::Tab::Library;
    app.load_library();
    let find = |app: &mut crate::app::CleisApp, title: &str| {
        let s = app.session()?;
        let t = crate::i18n::tr_dynamic(title);
        s.library
            .nodes
            .iter()
            // The demo's pages keep their English titles whatever the language shown.
            .find(|(_, n)| n.meta.title == t || n.meta.title == title)
            .map(|(id, _)| *id)
    };
    let view = |app: &mut crate::app::CleisApp,
                table: cleis_core::PageId,
                name: &str,
                cx: &mut gpui_kit::Context<crate::app::CleisApp>| {
        let vid = app.session().and_then(|s| {
            s.library
                .nodes
                .get(&table)?
                .views
                .iter()
                .find(|v| v.name == crate::i18n::tr_dynamic(name) || v.name == name)
                .map(|v| v.id.clone())
        });
        if let Some(v) = vid {
            app.pick_view(table, &v, cx);
        }
    };
    let general = app
        .session()
        .and_then(|s| crate::screens::library::sections(s).first().map(|x| x.0));
    match what {
        // D-167: a search found in the pages' text, the words highlighted.
        "search" => {
            if let Some(s) = app.session() {
                s.library.query = "calendar".into();
            }
        }
        // D-168: a page's links, comments and version history.
        "page-extras" | "history" | "comments" => {
            let name = if what == "comments" {
                "Wireframe brief"
            } else {
                "Site redesign"
            };
            if let Some(p) = find(app, name) {
                app.open_page(p, window, cx);
                if let Some(s) = app.session() {
                    s.library.backlinks_open = true;
                    s.library.resolved_open = true;
                }
                if what == "history" {
                    app.open_history(p, cx);
                }
            }
        }
        // Mockup 64i: the handbook's bookmark, its right-click (Show as), or shown as text.
        "bookmark-menu" | "bookmark-text" => {
            if let Some(p) = find(app, "Studio handbook") {
                app.open_page(p, window, cx);
                let bm = app
                    .session()
                    .and_then(|s| s.library.nodes.get(&p))
                    .and_then(|n| {
                        n.blocks
                            .iter()
                            .find(|b| b.kind == cleis_core::library::BlockKind::Bookmark)
                            .map(|b| b.id.clone())
                    });
                if let Some(bm) = bm {
                    if what == "bookmark-text" {
                        app.bookmark_show(p, &bm, "text", cx);
                    } else {
                        app.open_block_menu(
                            p,
                            &bm,
                            gpui_kit::point(gpui_kit::px(620.), gpui_kit::px(300.)),
                            window,
                            cx,
                        );
                    }
                }
            }
        }
        // D-171: columns, table of contents, formula, bookmark, synced block; a synced copy
        // and a page's preview; "/" › Synced block.
        "blocks" | "synced" | "slash-synced" => {
            let name = if what == "blocks" {
                "Studio handbook"
            } else {
                "Wireframe brief"
            };
            if let Some(p) = find(app, name) {
                app.open_page(p, window, cx);
                if what == "slash-synced" {
                    let last = app
                        .session()
                        .and_then(|s| s.library.nodes.get(&p))
                        .and_then(|n| n.blocks.last().map(|b| b.id.clone()));
                    if let Some(last) = last {
                        app.add_block_after(
                            p,
                            &last,
                            cleis_core::library::BlockKind::Text,
                            true,
                            window,
                            cx,
                        );
                        let line = app.editing_of().map(|(_, b, _)| b);
                        if let Some(line) = line {
                            app.choose_kind(
                                p,
                                &line,
                                cleis_core::library::BlockKind::Synced,
                                window,
                                cx,
                            );
                        }
                    }
                }
            }
        }
        "trash" => app.lib_mode(crate::screens::library::LibMode::Trash, cx),
        "templates" => app.lib_mode(crate::screens::library::LibMode::Templates, cx),
        "new" | "options" | "new-wide" | "new-in" => {
            if let Some(p) = find(app, "Projects") {
                app.open_page(p, window, cx);
            }
            if let Some(g) = general {
                app.open_new_page(
                    g,
                    None,
                    cleis_core::templates::Template::ProjectTable,
                    window,
                    cx,
                );
                if what == "options" {
                    app.new_page_options(cx);
                }
                if what == "new-wide" {
                    app.pick_template(cleis_core::templates::Template::MeetingNotes, None, cx);
                    app.toggle_new_previews(cx);
                }
                if what == "new-in" {
                    app.toggle_new_page_in(cx);
                }
            }
        }
        "context" | "page-menu" | "page-menu-b" => {
            if what == "page-menu-b"
                && let Some(s) = app.session()
            {
                s.prefs.library.menu_compact = true;
            }
            let name = if what == "context" {
                "Clients"
            } else {
                "Studio handbook"
            };
            if let Some(p) = find(app, name) {
                app.open_page(p, window, cx);
                let space = app
                    .session()
                    .and_then(|s| s.library.nodes.get(&p).map(|n| n.space));
                app.open_ctx(
                    crate::screens::ctx::CtxTarget::Lib(Some(p), space),
                    gpui_kit::point(gpui_kit::px(150.), gpui_kit::px(330.)),
                    window,
                    cx,
                );
                if what == "context"
                    && let Some(m) = app.session().and_then(|s| s.ctx.as_mut())
                {
                    m.sub = Some(crate::screens::ctx::Sub::NewPage);
                }
            }
        }
        // 08/12/2026: a block's own right-click menu, on a table shown in a page or on a line of
        // text; the "+" of a block, its menu, then Page chosen in it.
        "block-menu-table" | "block-menu-text" | "plus" | "plus-page" => {
            if let Some(p) = find(app, "Shoot day") {
                app.open_page(p, window, cx);
                let table = find(app, "Projects");
                let first = app.session().and_then(|s| {
                    s.library
                        .nodes
                        .get(&p)
                        .and_then(|n| n.blocks.first().map(|b| b.id.clone()))
                });
                match what {
                    "block-menu-table" => {
                        let mut b = cleis_core::library::Block::new(
                            cleis_core::library::BlockKind::TableView,
                            "",
                        );
                        b.target = table.map(|t| cleis_core::library::Target::Page(t).key());
                        let id = b.id.clone();
                        let place = match &first {
                            Some(f) => cleis_core::library::Place::Before(f.clone()),
                            None => cleis_core::library::Place::End,
                        };
                        app.lib_change(p, |d| d.insert(place, &b).map(|_| ()), cx);
                        app.open_block_menu(
                            p,
                            &id,
                            gpui_kit::point(gpui_kit::px(760.), gpui_kit::px(190.)),
                            window,
                            cx,
                        );
                    }
                    "block-menu-text" => {
                        if let Some(id) = first {
                            app.open_block_menu(
                                p,
                                &id,
                                gpui_kit::point(gpui_kit::px(560.), gpui_kit::px(170.)),
                                window,
                                cx,
                            );
                        }
                    }
                    _ => {
                        if let Some(id) = first {
                            app.plus_block(p, &id, false, window, cx);
                            if what == "plus-page" {
                                let at = app.session().and_then(|s| {
                                    s.library.editing.as_ref().map(|e| e.block.clone())
                                });
                                if let Some(at) = at {
                                    app.choose_pick(
                                        p,
                                        &at,
                                        crate::screens::page_blocks::Pick::SubPage,
                                        window,
                                        cx,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        // 01/12/2026: a page's menu, Full width ticked (a box, the menu stays open).
        "context-page" => {
            if let Some(p) = find(app, "Studio handbook") {
                app.open_page(p, window, cx);
                app.lib_change(p, |d| d.set_wide(true), cx);
                let space = app
                    .session()
                    .and_then(|s| s.library.nodes.get(&p).map(|n| n.space));
                app.open_ctx(
                    crate::screens::ctx::CtxTarget::Lib(Some(p), space),
                    gpui_kit::point(gpui_kit::px(150.), gpui_kit::px(290.)),
                    window,
                    cx,
                );
            }
        }
        // Mockup 75d: a page showing a file of each kind: a card, a thumbnail, previews.
        "file-glances" => {
            if let Some(p) = find(app, "Reading list") {
                let names = [
                    ("Launch kit.html", Some("card")),
                    ("Studio lease.docx", Some("thumb")),
                    ("Shoot plan.pptx", Some("thumb")),
                    ("render_farm.py", Some("thumb")),
                    ("Launch budget.csv", None),
                    ("crew-notes.md", Some("w:520 h:260")),
                ];
                let mut blocks = vec![];
                for (name, view) in names {
                    if let Some(id) = find(app, name) {
                        let mut b = cleis_core::library::Block::new(
                            cleis_core::library::BlockKind::File,
                            "",
                        );
                        b.target = Some(cleis_core::library::Target::Page(id).key());
                        b.view = view.map(str::to_owned);
                        blocks.push(b);
                    }
                }
                app.lib_change(
                    p,
                    |d| {
                        for b in &blocks {
                            d.insert(cleis_core::library::Place::End, b)?;
                        }
                        Ok(())
                    },
                    cx,
                );
                app.open_page(p, window, cx);
            }
        }
        // 01/12/2026: "/" › Comments placed at the end of a page, two comments in it.
        "comments-block" => {
            if let Some(p) = find(app, "Camera kit") {
                app.open_page(p, window, cx);
                // Before the file's preview, to be seen without scrolling.
                let last = app
                    .session()
                    .and_then(|s| s.library.nodes.get(&p))
                    .and_then(|n| {
                        n.blocks
                            .iter()
                            .find(|b| b.kind == cleis_core::library::BlockKind::File)
                            .or(n.blocks.last())
                            .map(|b| b.id.clone())
                    });
                if let Some(last) = last {
                    app.lib_change(
                        p,
                        |d| {
                            d.insert(
                                cleis_core::library::Place::Before(last.clone()),
                                &cleis_core::library::Block::new(
                                    cleis_core::library::BlockKind::Comments,
                                    "",
                                ),
                            )
                            .map(|_| ())
                        },
                        cx,
                    );
                }
                app.add_comment(
                    p,
                    crate::i18n::tr("Add the spare batteries to the list"),
                    cx,
                );
                app.add_comment(
                    p,
                    crate::i18n::tr("The 35 mm is at the shop until Friday"),
                    cx,
                );
            }
        }
        "edit" | "mention" | "select" => {
            if let Some(p) = find(app, "Camera kit") {
                app.open_page(p, window, cx);
                let ids: Vec<(String, cleis_core::library::BlockKind)> = app
                    .session()
                    .and_then(|s| s.library.nodes.get(&p))
                    .map(|n| n.blocks.iter().map(|b| (b.id.clone(), b.kind)).collect())
                    .unwrap_or_default();
                match what {
                    "edit" => {
                        if let Some((b, _)) = ids.first() {
                            app.edit_block(p, b, Some(0), window, cx);
                        }
                    }
                    "select" => {
                        if let Some(s) = app.session() {
                            s.library.blocks_selected =
                                ids.iter().take(2).map(|(b, _)| b.clone()).collect();
                        }
                    }
                    _ => {
                        let text = ids
                            .iter()
                            .filter(|(_, k)| *k == cleis_core::library::BlockKind::Text)
                            .nth(1)
                            .map(|(b, _)| b.clone());
                        if let Some(b) = text {
                            app.edit_block(p, &b, None, window, cx);
                            let e = app
                                .session()
                                .and_then(|s| s.library.editing.as_ref().map(|e| e.input.clone()));
                            if let Some(input) = e {
                                input.update(cx, |i, cx| {
                                    let v = format!("{} @", i.value());
                                    let end = v.len();
                                    i.set_value(v, window, cx);
                                    i.set_selected_range(end..end, cx);
                                    cx.emit(gpui_kit::component::input::InputEvent::Change);
                                });
                            }
                        }
                    }
                }
            }
        }
        // Media folders (D-159): shown in a page, or opened.
        "media" | "media-folder" | "media-sub" | "media-thumbs" | "media-cards" | "media-wide" => {
            if let Some(p) = find(app, "Shoot day") {
                app.open_page(p, window, cx);
                // 10/12/2026: in full width, the tiles keep their shape.
                if what == "media-wide" {
                    app.lib_change(p, |d| d.set_wide(true), cx);
                    return;
                }
            }
            // Mockup 64j: the folder's small tiles, or its cards.
            if matches!(what, "media-thumbs" | "media-cards")
                && let Some(f) = find(app, "Rushes")
            {
                use cleis_core::library::FolderView;
                let v = if what == "media-thumbs" {
                    FolderView::Thumbs
                } else {
                    FolderView::Cards
                };
                app.set_folder_view(f, v, cx);
                return;
            }
            if what != "media"
                && let Some(f) = find(app, "Rushes")
            {
                if what == "media-folder" {
                    app.open_page(f, window, cx);
                    let pdf = app.session().and_then(|s| {
                        s.library
                            .nodes
                            .iter()
                            .find(|(_, n)| {
                                n.meta.parent == Some(f)
                                    && n.meta.file.as_ref().is_some_and(|i| i.ext == "pdf")
                            })
                            .map(|(id, _)| *id)
                    });
                    if let Some(s) = app.session() {
                        s.library.files.selected = pdf;
                    }
                } else if let Some(sel) = find(app, "Selects")
                    && let Some(s) = app.session()
                {
                    let block = s.library.nodes.values().find_map(|n| {
                        n.blocks
                            .iter()
                            .find(|b| b.kind == cleis_core::library::BlockKind::Folder)
                            .map(|b| b.id.clone())
                    });
                    if let Some(b) = block {
                        s.library.files.browsing.insert(b, sel);
                    }
                }
            }
        }
        // Files (D-157).
        "files" | "viewer" | "viewer-sheet" | "viewer-doc" | "viewer-image" | "protection"
        | "uploading" | "viewer-md" | "viewer-code" | "viewer-edit-md" | "viewer-pdf-text"
        | "viewer-word" | "viewer-deck" | "viewer-deck-edit" | "viewer-present" | "viewer-html"
        | "viewer-html-code" | "viewer-video" | "viewer-video-menu" | "viewer-video-ctx"
        | "viewer-video-bare" | "viewer-audio" | "media-mini" | "viewer-strip-off"
        | "viewer-strip-peek" => {
            let folder = find(
                app,
                if what == "viewer-doc" || what == "viewer-word" {
                    "Contracts"
                } else if what.starts_with("viewer-video")
                    || what == "viewer-audio"
                    || what == "media-mini"
                {
                    "Rushes"
                } else {
                    "Brand assets"
                },
            );
            if let Some(f) = folder {
                app.open_page(f, window, cx);
                let pick = |app: &mut crate::app::CleisApp, ext: &str| {
                    let s = app.session()?;
                    s.library
                        .nodes
                        .iter()
                        .find(|(_, n)| {
                            n.meta.parent == Some(f)
                                && n.meta.file.as_ref().is_some_and(|i| i.ext == ext)
                        })
                        .map(|(id, _)| *id)
                };
                match what {
                    "files" => {
                        if let Some(id) = pick(app, "pdf")
                            && let Some(s) = app.session()
                        {
                            s.library.files.selected = Some(id);
                        }
                    }
                    "viewer" | "viewer-sheet" | "viewer-doc" | "viewer-image" | "viewer-md"
                    | "viewer-code" | "viewer-edit-md" | "viewer-pdf-text" | "viewer-word"
                    | "viewer-deck" | "viewer-deck-edit" | "viewer-present" | "viewer-video"
                    | "viewer-html" | "viewer-html-code" | "viewer-video-menu"
                    | "viewer-video-ctx" | "viewer-video-bare" | "viewer-audio" | "media-mini"
                    | "viewer-strip-off" | "viewer-strip-peek" => {
                        if what.starts_with("viewer-strip")
                            && let Some(s) = app.session()
                        {
                            use crate::screens::lib_files::Glide;
                            s.prefs.library.no_strip = true;
                            let mut st = s.library.files.strip.borrow_mut();
                            st.ready = true;
                            st.shown = Glide::still(0.);
                            st.arrow = Glide::still(1.);
                            if what == "viewer-strip-peek" {
                                st.peek = Glide::still(1.);
                            }
                        }
                        let ext = match what {
                            "viewer-strip-off" | "viewer-strip-peek" => "png",
                            "viewer-audio" | "media-mini" => "m4a",
                            w if w.starts_with("viewer-video") => "mp4",
                            "viewer" | "viewer-pdf-text" => "pdf",
                            "viewer-sheet" => "csv",
                            "viewer-image" => "png",
                            "viewer-md" | "viewer-edit-md" => "md",
                            "viewer-code" => "py",
                            "viewer-html" | "viewer-html-code" => "html",
                            "viewer-deck" | "viewer-deck-edit" | "viewer-present" => "pptx",
                            _ => "docx",
                        };
                        if matches!(ext, "m4a" | "mp4")
                            && let Some(s) = app.session()
                        {
                            s.library.files.media_demo = Some(what.to_owned());
                        }
                        if let Some(id) = pick(app, ext) {
                            app.open_file(id, cx);
                        }
                        if matches!(what, "viewer-deck-edit" | "viewer-present")
                            && let Some(s) = app.session()
                        {
                            s.library.files.edit_when_read = true;
                            s.library.files.present_when_read = what == "viewer-present";
                        }
                        if what == "viewer-html-code"
                            && let Some(v) =
                                app.session().and_then(|s| s.library.files.viewer.as_mut())
                        {
                            v.code_view = true;
                        }
                        if what == "viewer-edit-md" || what == "viewer-word" {
                            crate::screens::lib_files::demo_edit_when_read(app, window, cx);
                        }
                        if what == "viewer-pdf-text"
                            && let Some(v) =
                                app.session().and_then(|s| s.library.files.viewer.as_mut())
                        {
                            v.pdf.demo = true;
                        }
                    }
                    "protection" => {
                        let space = app
                            .session()
                            .and_then(|s| s.library.nodes.get(&f).map(|n| n.space));
                        app.open_ctx(
                            crate::screens::ctx::CtxTarget::Lib(Some(f), space),
                            gpui_kit::point(gpui_kit::px(150.), gpui_kit::px(300.)),
                            window,
                            cx,
                        );
                        if let Some(m) = app.session().and_then(|s| s.ctx.as_mut()) {
                            m.sub = Some(crate::screens::ctx::Sub::Protection);
                        }
                    }
                    _ => {
                        if let Some(s) = app.session() {
                            s.library.files.uploads = vec![
                                crate::screens::lib_files::Upload {
                                    name: "Shoot day 2.mov".into(),
                                    done: 412 << 20,
                                    total: 980 << 20,
                                },
                                crate::screens::lib_files::Upload {
                                    name: "Contact sheet.pdf".into(),
                                    done: 0,
                                    total: 6 << 20,
                                },
                            ];
                        }
                    }
                }
            }
        }
        // 08/12/2026: a table shown in a page, with its whole bar; "view-ctx": a tab's menu.
        "table-in-page" | "view-ctx" | "table-wide" => {
            if what == "table-wide"
                && let Some(p) = find(app, "Camera kit")
            {
                app.lib_change(p, |d| d.set_wide(true), cx);
            }
            let host = if what == "table-wide" {
                "Camera kit"
            } else {
                "Notes"
            };
            if let (Some(p), Some(table)) = (find(app, host), find(app, "Projects")) {
                let mut b =
                    cleis_core::library::Block::new(cleis_core::library::BlockKind::TableView, "");
                b.target = Some(cleis_core::library::Target::Page(table).key());
                app.lib_change(
                    p,
                    |d| {
                        let at = d
                            .blocks()
                            .iter()
                            .find(|x| x.kind == cleis_core::library::BlockKind::Grid)
                            .map(|x| cleis_core::library::Place::After(x.id.clone()))
                            .unwrap_or(cleis_core::library::Place::End);
                        d.insert(at, &b).map(|_| ())
                    },
                    cx,
                );
                app.open_page(p, window, cx);
                if what == "view-ctx"
                    && let Some(s) = app.session()
                    && let Some(v) = s.library.nodes.get(&table).and_then(|n| n.views.get(1))
                {
                    s.library.table.view_ctx = Some((table, v.id.clone()));
                }
            }
        }
        // Mockup 72b: a project's tasks, one's subtasks unfolded; a page that shows the project
        // table lists the tasks of all its projects (10/12/2026).
        "project-tasks" | "tasks-root" => {
            if what == "project-tasks" {
                if let Some(p) = find(app, "Site redesign") {
                    app.open_page(p, window, cx);
                    if let Some(s) = app.session()
                        && let Some(k) = s
                            .agenda
                            .tasks
                            .iter()
                            .find(|k| k.title.starts_with("Homepage wire"))
                    {
                        let id = k.id;
                        s.library.tasks.open.insert(id);
                    }
                }
            } else if let (Some(p), Some(table)) = (find(app, "Notes"), find(app, "Projects")) {
                let mut b =
                    cleis_core::library::Block::new(cleis_core::library::BlockKind::TableView, "");
                b.target = Some(cleis_core::library::Target::Page(table).key());
                let k = cleis_core::library::Block::new(cleis_core::library::BlockKind::Tasks, "");
                app.lib_change(
                    p,
                    |d| {
                        d.insert(cleis_core::library::Place::End, &b)?;
                        d.insert(cleis_core::library::Place::End, &k).map(|_| ())
                    },
                    cx,
                );
                app.open_page(p, window, cx);
            }
        }
        // 10/12/2026: toggle headings, one folded.
        "toggle-headings" => {
            if let Some(p) = find(app, "Notes") {
                use cleis_core::library::{Block, BlockKind, Place};
                let make = |t: &str, kids: &[&str]| {
                    Block::new(BlockKind::Toggle, t).with_children(
                        kids.iter()
                            .map(|k| Block::new(BlockKind::Bullet, k))
                            .collect(),
                    )
                };
                let blocks = [
                    (
                        1u8,
                        make("Shoot day", &["Lobby from 8 am", "Rooftop at noon"]),
                    ),
                    (2, make("Crew", &["Hugo, camera", "Ines, sound"])),
                    (3, make("Gear", &["Camera kit", "Two lights"])),
                ];
                app.lib_change(
                    p,
                    |d| {
                        for (level, b) in &blocks {
                            let id = d.insert(Place::End, b)?;
                            d.set_toggle_heading(&id, *level)?;
                            if *level == 3 {
                                d.set_collapsed(&id, true)?;
                            }
                        }
                        Ok(())
                    },
                    cx,
                );
                app.open_page(p, window, cx);
            }
        }
        "rich" | "textbar" | "grid-menu" => {
            if let Some(p) = find(app, "Camera kit") {
                app.open_page(p, window, cx);
                let first = app.session().and_then(|s| {
                    let n = s.library.nodes.get(&p)?;
                    Some((
                        n.blocks.first()?.id.clone(),
                        n.blocks
                            .iter()
                            .find(|b| b.kind == cleis_core::library::BlockKind::Grid)?
                            .clone(),
                    ))
                });
                if let Some((b, g)) = first {
                    if what == "textbar" {
                        app.edit_block(p, &b, Some(0), window, cx);
                        let e = app
                            .session()
                            .and_then(|s| s.library.editing.as_ref().map(|e| e.input.clone()));
                        if let Some(input) = e {
                            input.update(cx, |i, cx| i.set_selected_range(23..33, cx));
                        }
                    }
                    if what == "grid-menu" {
                        let cell = g.children[1].children[1].id.clone();
                        app.open_block_menu(
                            p,
                            &cell,
                            gpui_kit::point(gpui_kit::px(760.), gpui_kit::px(330.)),
                            window,
                            cx,
                        );
                    }
                }
            }
        }
        "emoji" => {
            if let Some(p) = find(app, "Workflows") {
                app.open_page(p, window, cx);
                app.open_icon_picker(crate::screens::library::IconFor::Page(p), window, cx);
            }
        }
        "insert" => {
            if let Some(g) = general {
                app.open_new_page(g, None, cleis_core::templates::Template::Blank, window, cx);
                app.create_new_page(window, cx);
                let page = app.session().and_then(|s| s.library.open);
                if let Some(p) = page {
                    app.lib_change(
                        p,
                        |d| d.set_title(&crate::i18n::tr_dynamic("Kick-off — agenda")),
                        cx,
                    );
                    app.focus_first_block(p, window, cx);
                    let e = app
                        .session()
                        .and_then(|s| s.library.editing.as_ref().map(|e| e.input.clone()));
                    if let Some(input) = e {
                        input.update(cx, |i, cx| {
                            i.set_value("/", window, cx);
                            cx.emit(gpui_kit::component::input::InputEvent::Change);
                        });
                    }
                }
            }
        }
        other => {
            let (title, v) = match other {
                "person" => ("Projects", Some("By person")),
                "board" => ("Projects", Some("By status")),
                "calendar" => ("Projects", Some("Calendar")),
                "gallery" => ("Projects", Some("Gallery")),
                "list" => ("Projects", Some("List")),
                "timeline" => ("Projects", Some("Timeline")),
                "project" => ("Site redesign", None),
                // D-164: the new fields on a row's page, the relation's picker.
                "fields" | "relation-pick" => ("Brand film", None),
                "workflow" => ("Workflows", None),
                "grading" => ("Étalonnage", None),
                "social" | "social-add" | "social-columns" | "social-label" | "social-cell"
                | "social-void" | "social-filter" | "social-wrap" | "social-month" => {
                    ("Social media planning", None)
                }
                _ => ("Projects", None),
            };
            // Mockups 68c, 68d, 68f2: a label's menu, a value's, the space under the rows; a
            // month's view.
            if matches!(
                other,
                "social-label" | "social-cell" | "social-void" | "social-month"
            ) && let Some(p) = find(app, title)
            {
                app.open_page(p, window, cx);
                let Some(s) = app.session() else { return };
                let rows = super_rows(s, p);
                let first = rows.first().copied();
                let state = first.and_then(|r| match s.library.nodes.get(&r)?.cells.get("state") {
                    Some(cleis_core::library::Cell::Choice(c)) => Some(c.clone()),
                    _ => None,
                });
                let shown = s
                    .library
                    .nodes
                    .get(&p)
                    .and_then(|n| crate::screens::lib_table::current_view(s, p, n))
                    .map(|v| v.id.clone());
                use crate::screens::lib_table::{TableAt, TableCtx};
                let base = TableCtx {
                    table: Some(p),
                    view: shown,
                    ..Default::default()
                };
                let pt = |x: f32, y: f32| gpui_kit::point(gpui_kit::px(x), gpui_kit::px(y));
                match other {
                    "social-label" => {
                        let c = TableCtx {
                            field: Some("state".into()),
                            option: state,
                            row: first,
                            ..base
                        };
                        app.open_table_ctx(c, TableAt::Label, pt(1040., 250.), window, cx);
                    }
                    "social-cell" => {
                        let c = TableCtx {
                            field: Some("format".into()),
                            row: first,
                            ..base
                        };
                        app.open_table_ctx(c, TableAt::Cell, pt(930., 250.), window, cx);
                    }
                    "social-void" => {
                        app.open_table_ctx(base, TableAt::Void, pt(330., 520.), window, cx)
                    }
                    _ => {
                        let today = crate::screens::agenda::today();
                        let (y, m, _) = cleis_core::work::ymd(today);
                        let name = format!(
                            "{} {y}",
                            crate::i18n::tr(cleis_core::work::MONTHS[m as usize - 1])
                        );
                        view(app, p, &name, cx);
                    }
                }
                return;
            }
            if other == "relation-pick"
                && let Some(p) = find(app, title)
            {
                app.open_page(p, window, cx);
                app.open_pick(p, "shoots", window, cx);
                return;
            }
            if let Some(p) = find(app, title) {
                if let Some(v) = v {
                    view(app, p, v, cx);
                }
                app.open_page(p, window, cx);
                let _ = NodeKind::Page;
                if let Some(s) = app.session() {
                    match other {
                        "social-add" | "projects-add" => {
                            s.library.table.add_field = Some(p);
                            // Scrolled to its right end, where the "+" is.
                            s.scrolls.handle("lib-table").set_offset(gpui_kit::point(
                                gpui_kit::px(-10000.),
                                gpui_kit::px(0.),
                            ));
                        }
                        // Mockup 82b: a company and a name typed as clients; the company's
                        // contacts open.
                        "contact-field" | "contact-company" => {
                            let rows = super_rows(s, p);
                            let co = crate::screens::lib_table::companies(s)
                                .into_iter()
                                .max_by_key(|(_, n)| *n)
                                .map(|(c, _)| c);
                            if let (Some(a), Some(b), Some(co)) = (rows.first(), rows.get(1), co) {
                                let (a, b) = (*a, *b);
                                app.set_cell(
                                    a,
                                    "client",
                                    Some(cleis_core::library::Cell::Text(co.clone())),
                                    cx,
                                );
                                app.set_cell(
                                    b,
                                    "client",
                                    Some(cleis_core::library::Cell::Text(
                                        "Pierre Lanier - 1977".into(),
                                    )),
                                    cx,
                                );
                                if other == "contact-company" {
                                    app.open_company(a, "client", &co, cx);
                                }
                            }
                        }
                        // Mockup 82c: a copy of the first row (its number kept), the link open.
                        "same-number" => {
                            let first = super_rows(s, p).first().copied();
                            if let Some(r) = first {
                                s.library.table.ticked =
                                    Some((p, std::collections::BTreeSet::from([r]), Some(r)));
                                app.duplicate_ticked(p, cx);
                                if let Some(s) = app.session() {
                                    s.library.table.same_open = Some(r);
                                }
                            }
                        }
                        "social-columns" => s.library.table.settings = Some(p),
                        // Mockups 68f, 68g: the filter's next days and months; the text's menu.
                        "social-filter" => s.library.table.filter_menu = Some(p),
                        "social-wrap" => s.library.table.field_menu = Some((p, "text".to_owned())),
                        // 08/12/2026: the filter drawn as the Vault's.
                        "table-filter" => s.library.table.filter_menu = Some(p),
                        "rollup-settings" => {
                            s.library.table.settings = Some(p);
                            s.library.table.set_open = Some("shoot_days".into());
                        }
                        // 30/11/2026: three rows ticked by their boxes.
                        "select-rows" => {
                            let rows: std::collections::BTreeSet<_> = s
                                .library
                                .nodes
                                .iter()
                                .filter(|(_, n)| n.meta.parent == Some(p))
                                .map(|(id, n)| (n.meta.order as i64, *id))
                                .collect::<std::collections::BTreeSet<_>>()
                                .into_iter()
                                .skip(1)
                                .take(3)
                                .map(|(_, id)| id)
                                .collect();
                            let last = rows.iter().next_back().copied();
                            s.library.table.ticked = Some((p, rows, last));
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

/// The rows of a table, in their order.
fn super_rows(s: &crate::app::Session, table: cleis_core::PageId) -> Vec<cleis_core::PageId> {
    crate::screens::library::rows_of(&s.library, table)
}

/// A PDF of a few pages made here (title, text, coloured blocks; the standard Helvetica), its
/// cross-reference table computed: the demo's brief (D-157).
pub fn sample_pdf(title: &str, pages: &[(&str, &[&str])]) -> Vec<u8> {
    let esc = |s: &str| {
        s.replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)")
    };
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        String::new(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    let mut kids = vec![];
    for (i, (head, lines)) in pages.iter().enumerate() {
        let mut c = String::new();
        // A band of colour, the title, the lines, two blocks.
        c.push_str("0.16 0.42 0.86 rg 0 772 612 20 re f\n");
        c.push_str(&format!(
            "BT /F1 11 Tf 0.4 0.43 0.5 rg 56 740 Td ({}) Tj ET\n",
            esc(title)
        ));
        c.push_str(&format!(
            "BT /F1 26 Tf 0.1 0.11 0.14 rg 56 690 Td ({}) Tj ET\n",
            esc(head)
        ));
        let mut y = 650;
        for l in *lines {
            c.push_str(&format!(
                "BT /F2 12 Tf 0.22 0.24 0.3 rg 56 {y} Td ({}) Tj ET\n",
                esc(l)
            ));
            y -= 22;
        }
        let tint = [(0.93, 0.95, 1.0), (0.96, 0.93, 1.0), (0.92, 0.98, 0.95)][i % 3];
        c.push_str(&format!(
            "{} {} {} rg 56 {} 240 160 re f\n",
            tint.0,
            tint.1,
            tint.2,
            y - 190
        ));
        c.push_str(&format!("0.9 0.91 0.94 rg 316 {} 240 160 re f\n", y - 190));
        c.push_str(&format!(
            "BT /F2 9 Tf 0.5 0.52 0.58 rg 56 40 Td (Page {} of {}) Tj ET\n",
            i + 1,
            pages.len()
        ));
        let content = objs.len() + 1;
        objs.push(format!("<< /Length {} >>\nstream\n{c}endstream", c.len()));
        kids.push(objs.len() + 1);
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {content} 0 R >>"
        ));
    }
    objs[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.iter()
            .map(|k| format!("{k} 0 R"))
            .collect::<Vec<_>>()
            .join(" "),
        kids.len()
    );
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut at = vec![];
    for (i, o) in objs.iter().enumerate() {
        at.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for a in at {
        out.extend_from_slice(format!("{a:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}

/// A moodboard picture made here: a soft gradient and a few shapes.
fn sample_board() -> Vec<u8> {
    let (w, h) = (1200u32, 760u32);
    let img = image::RgbaImage::from_fn(w, h, |x, y| {
        let fx = x as f32 / w as f32;
        let fy = y as f32 / h as f32;
        let mut c = [30. + 40. * fx + 20. * fy, 60. + 50. * fy, 140. + 90. * fx];
        let circle = |cx: f32, cy: f32, r: f32| {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            dx * dx + dy * dy < r * r
        };
        if circle(380., 360., 210.) {
            c = [245., 196., 92.];
        }
        if circle(760., 300., 150.) {
            c = [236., 112., 99.];
        }
        if (880..1080).contains(&x) && (470..660).contains(&y) {
            c = [240., 242., 247.];
        }
        image::Rgba([c[0] as u8, c[1] as u8, c[2] as u8, 255])
    });
    let mut png = vec![];
    let _ = img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
    png
}

/// A Word document made here: a title, paragraphs, a table.
fn sample_docx() -> Vec<u8> {
    let p = |style: Option<&str>, t: &str| {
        let s = style
            .map(|s| format!("<w:pPr><w:pStyle w:val=\"{s}\"/></w:pPr>"))
            .unwrap_or_default();
        format!("<w:p>{s}<w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r></w:p>")
    };
    let cell = |t: &str| format!("<w:tc><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc>");
    let row = |a: &str, b: &str| format!("<w:tr>{}{}</w:tr>", cell(a), cell(b));
    let body = [
        p(Some("Title"), "Studio lease"),
        p(
            None,
            "Between Example Studio and Example Estates, for the second floor of 12 Example Street.",
        ),
        p(Some("Heading1"), "Terms"),
        p(
            None,
            "The lease runs for three years from 1 March 2027. Either party may end it with six months' notice.",
        ),
        format!(
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblBorders><w:top w:val=\"single\" w:sz=\"4\"/><w:left w:val=\"single\" w:sz=\"4\"/><w:bottom w:val=\"single\" w:sz=\"4\"/><w:right w:val=\"single\" w:sz=\"4\"/><w:insideH w:val=\"single\" w:sz=\"4\"/><w:insideV w:val=\"single\" w:sz=\"4\"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w=\"5600\"/><w:gridCol w:w=\"3400\"/></w:tblGrid>{}{}{}</w:tbl>",
            row("Monthly rent", "2 400 EUR"),
            row("Deposit", "4 800 EUR"),
            row("Service charge", "180 EUR")
        ),
        p(Some("Heading1"), "Signatures"),
        p(None, "Signed in two copies, one for each party."),
    ]
    .concat();
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1417\" w:bottom=\"1417\" w:left=\"1417\"/></w:sectPr></w:body></w:document>"
    );
    // Its styles, as Word writes them (Calibri 11, blue headings).
    let styles = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
        "<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"160\"/></w:pPr></w:pPrDefault></w:docDefaults>",
        "<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"120\"/></w:pPr></w:style>",
        "<w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"80\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"1F3864\"/><w:sz w:val=\"44\"/></w:rPr></w:style>",
        "<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"80\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"2F5496\"/><w:sz w:val=\"30\"/></w:rPr></w:style>",
        "<w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/></w:style>",
        "</w:styles>"
    );
    let mut out = vec![];
    {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut out));
        let o = zip::write::SimpleFileOptions::default();
        let _ = z.start_file("[Content_Types].xml", o);
        let _ = std::io::Write::write_all(
            &mut z,
            br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#,
        );
        let _ = z.start_file("word/document.xml", o);
        let _ = std::io::Write::write_all(&mut z, xml.as_bytes());
        let _ = z.start_file("word/styles.xml", o);
        let _ = std::io::Write::write_all(&mut z, styles.as_bytes());
        let _ = z.start_file("word/_rels/document.xml.rels", o);
        let _ = std::io::Write::write_all(
            &mut z,
            br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
        );
        let _ = z.finish();
    }
    out
}

/// The Library's files of the demo (D-157): Brand assets (readable) in the team's section,
/// Contracts (encrypted) in Private, a file shown in a page.
fn library_files(
    s: &crate::app::Session,
    docs: &mut Vec<(cleis_core::SpaceId, cleis_core::library::PageDoc)>,
    team: cleis_core::SpaceId,
    home: cleis_core::SpaceId,
) -> Option<(cleis_core::PageId, cleis_core::PageId)> {
    use cleis_core::PageId;
    use cleis_core::library::{FileType, NodeKind, PageDoc, Protection};
    let tr = |x: &str| crate::i18n::tr_dynamic(x);
    let folder = |title: &str, p: Protection, order: f64| {
        let d = PageDoc::new(PageId::new(), NodeKind::Folder, title, None);
        let _ = d.set_protection(Some(p));
        let _ = d.set_order(order);
        d
    };
    let brand = folder(&tr("Brand assets"), Protection::Readable, 40.);
    let contracts = folder(&tr("Contracts"), Protection::Encrypted, 41.);
    let (brand_id, contracts_id) = (brand.id, contracts.id);
    docs.push((team, brand));
    docs.push((home, contracts));
    let brief = sample_pdf(
        "Example Studio - Spring launch",
        &[
            (
                "Spring launch brief",
                &[
                    "Launch the new range on 14 March, online and in the two shops.",
                    "Audience: returning customers first, then the newsletter.",
                    "Budget: 18 000 EUR, film and print included.",
                ],
            ),
            (
                "Messages",
                &[
                    "Made to last: the same bottle, refilled for years.",
                    "Three scents, one design.",
                ],
            ),
            (
                "Planning",
                &[
                    "Week 1: film and photos.",
                    "Week 2: site and newsletter.",
                    "Week 3: shops dressed, launch evening.",
                ],
            ),
        ],
    );
    let files: Vec<(PageId, &str, Vec<u8>)> = vec![
        (brand_id, "Spring brief v3.pdf", brief),
        (brand_id, "Moodboard.png", sample_board()),
        (
            brand_id,
            "Launch budget.csv",
            b"Item,Supplier,Cost (EUR),Paid\nFilm,Example Films,7200,yes\nPhotos,Example Light,2400,yes\nPrint,Example Print,3100,no\nLaunch evening,Example Venue,4300,no\nNewsletter,In house,0,yes\n"
                .to_vec(),
        ),
        (brand_id, "Launch teaser.mp4", MEDIA_FILM.to_vec()),
        (
            brand_id,
            "Bottle.obj",
            b"o Bottle\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n".to_vec(),
        ),
        (
            brand_id,
            "Notes from the shoot.txt",
            b"Light from the left window until 3 pm.\nKeep the refill shot for the end.\nAsk for the raw files by Friday.\n"
                .to_vec(),
        ),
        (contracts_id, "Studio lease.docx", sample_docx()),
        // Mockup 64h: a deck edited in Cleis.
        (
            brand_id,
            "Shoot plan.pptx",
            cleis_core::office::pptx::sample(&[
                ("Shoot plan", &[]),
                (
                    "Shoot plan",
                    &["07:30 gear check", "08:00 rooftop", "13:00 lobby, interviews"],
                ),
                ("Crew", &["Producer: Lea Martin", "Camera: Example Crew"]),
                ("Wrap", &["Raw files by Friday"]),
            ]),
        ),
        // 07/12/2026: a page whose table its script fills (the HTML preview's case).
        (brand_id, "Launch kit.html", b"<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Launch kit</title>\n<style>body{font:15px/1.5 system-ui;margin:0;background:#fff;color:#111}.wrap{max-width:900px;margin:0 auto;padding:32px}h1{font-weight:500;margin:0 0 16px}.chip{border:1px solid #ddd;border-radius:8px;padding:4px 12px;background:none}table{border-collapse:collapse;width:100%}th,td{text-align:left;padding:8px;border-bottom:1px solid #eee}.y{color:#15803d;font-weight:600}</style>\n</head><body><div class=\"wrap\">\n<h1>Launch kit</h1>\n<div class=\"bar\"><button class=\"chip\" aria-pressed=\"true\">Film</button> <button class=\"chip\">Print</button></div>\n<table><thead><tr><th>Item</th><th>Supplier</th><th>Ready</th></tr></thead><tbody id=\"rows\"></tbody></table>\n</div>\n<script>\nconst D=[[\"Teaser\",\"Example Films\",\"yes\"],[\"Posters\",\"Example Print\",\"no\"],[\"Newsletter\",\"In house\",\"yes\"]];\ndocument.getElementById(\"rows\").innerHTML=D.map(r=>`<tr><td>${r[0]}</td><td>${r[1]}</td><td class=\"${r[2]==\"yes\"?\"y\":\"\"}\">${r[2]}</td></tr>`).join(\"\");\n</script></body></html>\n".to_vec()),
        // Mockups 64a, 64b: a text with a rendering, and code.
        (
            brand_id,
            "crew-notes.md",
            b"# Shoot day \xe2\x80\x94 crew notes\n\nUpdated before each shoot. Questions to the producer.\n\n## Call times\n\n- **07:30** \xe2\x80\x94 gear check at the lobby\n- **08:00** \xe2\x80\x94 first set-up, rooftop\n- Lunch at [Example Caf\xc3\xa9](https://example-cafe.com)\n\n## Checklist\n\n- [x] Batteries charged\n- [ ] Release forms printed\n\n> Keep the lobby clear before 9:00 \xe2\x80\x94 guests check in.\n\n```sh\nrsync -av ./rushes/ nas:/shoots/2026-12-07/\n```\n"
                .to_vec(),
        ),
        (
            brand_id,
            "render_farm.py",
            b"# Render farm: picks the worker for a job\nfrom dataclasses import dataclass\n\nWORKERS = 8\n\n\ndef pick_worker(jobs, limit=4):\n    # the least busy first\n    for w in sorted(jobs, key=lambda j: j.load):\n        if w.free > 0 and w.load < limit:\n            return w\n    return None\n\n\n@dataclass\nclass Worker:\n    name: str\n    free: int = 0\n"
                .to_vec(),
        ),
    ];
    let mut brief_id = None;
    for (i, (parent, name, bytes)) in files.into_iter().enumerate() {
        let id = PageId::new();
        let space = if parent == contracts_id { home } else { team };
        let Ok(info) = crate::screens::lib_files::store_file(s, space, id, name, &bytes) else {
            continue;
        };
        let d = PageDoc::new_file(id, name, Some(parent), &info);
        let _ = d.set_icon(Some(&format!("cleis:{}", FileType::of(&info.ext).icon())));
        if let Some(m) = crate::screens::library::me(s, space) {
            let _ = d.set_author(m);
            d.touch(Some(m));
        }
        let _ = d.set_order(i as f64 + 1.);
        if name.ends_with(".pdf") {
            brief_id = Some(id);
        }
        docs.push((space, d));
    }
    media_demo(s, docs, team);
    brief_id.map(|b| (brand_id, b))
}

/// A picture made here (D-159): a gradient and two discs, as a JPEG.
fn sample_shot(
    w: u32,
    h: u32,
    sky: [f32; 3],
    ground: [f32; 3],
    discs: [(f32, f32, f32, [u8; 3]); 2],
) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let fy = y as f32 / h as f32;
        let mut c = [0u8; 3];
        for i in 0..3 {
            c[i] = (sky[i] + (ground[i] - sky[i]) * fy) as u8;
        }
        for (cx, cy, r, col) in discs {
            let (dx, dy) = (x as f32 - cx * w as f32, y as f32 - cy * h as f32);
            if dx * dx + dy * dy < (r * h as f32).powi(2) {
                c = col;
            }
        }
        image::Rgb(c)
    });
    let mut jpg = vec![];
    let _ = img.write_to(
        &mut std::io::Cursor::new(&mut jpg),
        image::ImageFormat::Jpeg,
    );
    jpg
}

const MEDIA_FILM: &[u8] =
    include_bytes!("../../../vendor/cleis/crates/cleis-media/tests/data/walkthrough.mp4");
const MEDIA_INTERVIEW: &[u8] =
    include_bytes!("../../../vendor/cleis/crates/cleis-media/tests/data/interview.m4a");
const MEDIA_VOICE: &[u8] =
    include_bytes!("../../../vendor/cleis/crates/cleis-media/tests/data/voice-over.mp3");
const MEDIA_AMBIENCE: &[u8] =
    include_bytes!("../../../vendor/cleis/crates/cleis-media/tests/data/ambience.flac");
const MEDIA_ROOM: &[u8] =
    include_bytes!("../../../vendor/cleis/crates/cleis-media/tests/data/room-tone.wav");

/// The "Shoot day" page (D-159): a media folder shown in it, with a folder of selects.
fn media_demo(
    s: &crate::app::Session,
    docs: &mut Vec<(cleis_core::SpaceId, cleis_core::library::PageDoc)>,
    team: cleis_core::SpaceId,
) {
    use cleis_core::PageId;
    use cleis_core::library::{Block, BlockKind, FileType, NodeKind, PageDoc, Place, Target};
    let tr = |x: &str| crate::i18n::tr_dynamic(x);
    let me = crate::screens::library::me(s, team);
    let page = PageDoc::new(PageId::new(), NodeKind::Page, &tr("Shoot day"), None);
    let _ = page.set_icon(Some("emoji:🎬"));
    let _ = page.set_order(39.);
    let rushes = PageDoc::new(
        PageId::new(),
        NodeKind::Folder,
        &tr("Rushes"),
        Some(page.id),
    );
    let _ = rushes.set_media(true);
    let _ = rushes.set_icon(Some("cleis:image"));
    let selects = PageDoc::new(
        PageId::new(),
        NodeKind::Folder,
        &tr("Selects"),
        Some(rushes.id),
    );
    let _ = selects.set_media(true);
    let _ = selects.set_icon(Some("cleis:image"));
    let _ = selects.set_order(0.);
    for d in [&page, &rushes, &selects] {
        if let Some(m) = me {
            let _ = d.set_author(m);
            d.touch(Some(m));
        }
    }
    let _ = page.insert(
        Place::End,
        &Block::new(
            BlockKind::Text,
            &tr("Lobby and rooftop, from 8 am. Rushes below, sorted by the team at the end of the day."),
        ),
    );
    let mut fb = Block::new(BlockKind::Folder, "");
    fb.target = Some(Target::Page(rushes.id).key());
    let _ = page.insert(Place::End, &fb);
    let _ = page.insert(
        Place::End,
        &Block::new(BlockKind::Text, &tr("Selects go to the client on Friday.")),
    );
    let warm = |a: f32| [40. + a, 52. + a, 96. + a];
    let mut noise = Vec::with_capacity(1 << 20);
    let mut x: u32 = 0x2545_f491;
    for _ in 0..(1u32 << 20) {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        noise.push(x as u8);
    }
    let shot_list = sample_pdf(
        "Example Hotels - Shoot day",
        &[(
            "Shot list",
            &[
                "08:00 Lobby wide, morning light.",
                "10:30 Rooms 301 and 302.",
                "14:00 Rooftop, drone if the wind allows.",
            ],
        )],
    );
    let files: Vec<(PageId, &str, Vec<u8>)> = vec![
        (
            rushes.id,
            "Lobby wide.jpg",
            sample_shot(
                960,
                640,
                warm(0.),
                [24., 30., 58.],
                [
                    (0.3, 0.42, 0.22, [201, 172, 110]),
                    (0.68, 0.58, 0.16, [229, 138, 122]),
                ],
            ),
        ),
        (
            rushes.id,
            "Lobby close.jpg",
            sample_shot(
                960,
                640,
                [92., 70., 48.],
                [30., 26., 24.],
                [
                    (0.55, 0.5, 0.28, [176, 132, 86]),
                    (0.2, 0.75, 0.1, [236, 214, 170]),
                ],
            ),
        ),
        // Mockups 64d, 64e: a film with its subtitles, and sounds (made for the tests of
        // cleis-media).
        (rushes.id, "Walkthrough.mp4", MEDIA_FILM.to_vec()),
        (
            rushes.id,
            "Walkthrough.srt",
            "1\n00:00:00,300 --> 00:00:02,000\nThe lobby at eight.\n\n2\n00:00:02,200 --> 00:00:03,900\nLight from the left window.\n"
                .as_bytes()
                .to_vec(),
        ),
        (rushes.id, "Interview \u{2014} Lea.m4a", MEDIA_INTERVIEW.to_vec()),
        (rushes.id, "Voice-over.mp3", MEDIA_VOICE.to_vec()),
        (rushes.id, "Ambience.flac", MEDIA_AMBIENCE.to_vec()),
        (rushes.id, "Room tone.wav", MEDIA_ROOM.to_vec()),
        (rushes.id, "Shot list.pdf", shot_list),
        (rushes.id, "Lobby scan.glb", noise[..(64 << 10)].to_vec()),
        (
            rushes.id,
            "Gear.csv",
            b"Item,Qty\nCamera body,2\nLens 24-70,1\nDrone,1\nLights,4\n".to_vec(),
        ),
        (
            selects.id,
            "Rooftop.jpg",
            sample_shot(
                960,
                640,
                [120., 160., 210.],
                [60., 70., 90.],
                [
                    (0.75, 0.3, 0.12, [250, 226, 160]),
                    (0.3, 0.9, 0.3, [70, 80, 100]),
                ],
            ),
        ),
        (
            selects.id,
            "Room 301.jpg",
            sample_shot(
                960,
                640,
                [210., 196., 176.],
                [120., 100., 86.],
                [
                    (0.4, 0.62, 0.2, [96, 120, 150]),
                    (0.8, 0.4, 0.08, [250, 240, 220]),
                ],
            ),
        ),
    ];
    for (i, (parent, name, bytes)) in files.into_iter().enumerate() {
        let id = PageId::new();
        let Ok(info) = crate::screens::lib_files::store_file(s, team, id, name, &bytes) else {
            continue;
        };
        let d = PageDoc::new_file(id, name, Some(parent), &info);
        let _ = d.set_icon(Some(&format!("cleis:{}", FileType::of(&info.ext).icon())));
        if let Some(m) = me {
            let _ = d.set_author(m);
            d.touch(Some(m));
        }
        let _ = d.set_order(i as f64 + 1.);
        docs.push((team, d));
    }
    docs.push((team, page));
    docs.push((team, rushes));
    docs.push((team, selects));
}

/// Mockup 71e: a calendar file to import (fictitious, dates of 2027); the demo has "Company
/// holidays" already, which the dialog leaves out.
pub const ICS_SAMPLE: &str = "BEGIN:VCALENDAR\r
VERSION:2.0\r
PRODID:-//Example Studio//Holidays//EN\r
BEGIN:VEVENT\r
UID:holiday-1@example-studio.com\r
DTSTART;VALUE=DATE:20270101\r
DTEND;VALUE=DATE:20270102\r
SUMMARY:New Year's Day\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:holiday-2@example-studio.com\r
DTSTART;VALUE=DATE:20270329\r
DTEND;VALUE=DATE:20270330\r
SUMMARY:Easter Monday\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:holiday-3@example-studio.com\r
DTSTART;VALUE=DATE:20270501\r
DTEND;VALUE=DATE:20270502\r
SUMMARY:Labour Day\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:holiday-4@example-studio.com\r
DTSTART;VALUE=DATE:20270714\r
DTEND;VALUE=DATE:20270715\r
SUMMARY:Bastille Day\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:retreat-1@example-studio.com\r
DTSTART:20270115T093000Z\r
DTEND:20270115T120000Z\r
SUMMARY:Studio retreat — planning\r
LOCATION:Example Studio, room 2\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:holiday-5@example-studio.com\r
DTSTART;VALUE=DATE:20271225\r
DTEND;VALUE=DATE:20271226\r
SUMMARY:Christmas Day\r
END:VEVENT\r
END:VCALENDAR\r
";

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
    // The demo's Library, read for now (its projects are Billing's), let go at the end: it is
    // read again when a tab needs it.
    for (id, space, bytes) in s.vault.pages().unwrap_or_default() {
        if let Ok(doc) = cleis_core::library::PageDoc::from_bytes(id, &bytes) {
            s.library
                .nodes
                .insert(id, crate::screens::library::Node::new(space, doc));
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
    let pc = |member: Option<cleis_core::MemberId>,
              contact: Option<cleis_core::ContactId>,
              name: &str,
              kind: CostKind,
              day: Option<i64>,
              hour: Option<i64>,
              acts: &[&str]| PersonCost {
        id: uid(),
        member: member.r(),
        contact: contact.r(),
        name: name.into(),
        kind,
        per_day: day,
        per_hour: hour,
        activities: acts.iter().map(|x| x.to_string()).collect(),
    };
    let mut costs = Costs {
        space: admins.r(),
        people: vec![
            pc(
                lea,
                None,
                "Lea Martin",
                CostKind::Staff,
                Some(38_000),
                None,
                &["pm"],
            ),
            pc(
                hugo,
                None,
                "Hugo Bernard",
                CostKind::Staff,
                Some(32_000),
                None,
                &["edit", "grade"],
            ),
            pc(
                ines,
                None,
                "Ines Petit",
                CostKind::Staff,
                Some(35_000),
                None,
                &["motion"],
            ),
            pc(
                None,
                Some(nadia),
                "Nadia Petit",
                CostKind::Freelancer,
                Some(40_000),
                None,
                &["cam"],
            ),
            pc(
                None,
                Some(theo),
                "Theo Roux",
                CostKind::Freelancer,
                None,
                Some(9_000),
                &["sound"],
            ),
        ],
        updated: 0,
    };
    let _ = crate::billing::write(s, settings.clone());
    // Reelin (D-43) : un catalogue fictif en français, rangé en dossiers.
    let (rates, catalogue) = crate::catalogue::demo(rates, cleis_core::now());
    let _ = crate::billing::write(s, rates);
    let _ = crate::billing::write(s, catalogue);
    // Reelin (D-50) : statuts, bases et coefficients ; les coûts par jour en découlent.
    let couts = crate::couts::demo(&mut costs);
    let _ = crate::billing::write(s, costs);
    let _ = crate::billing::write(s, couts);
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
        if let Some(n) = page.and_then(|p| s.library.nodes.get_mut(&p)) {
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
    let mut inv_n = 6;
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
    // Employer brand: late by three days.
    let mut late = invoice(
        s,
        &q_employer,
        InvoiceKind::Full,
        q_employer.lines.clone(),
        33,
        vec![(InvoiceState::Sent, 33, "accounts@example-hosting.com")],
        false,
    );
    late.due = today - 3;
    let _ = crate::billing::write(s, late);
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
            "Train, 2 people",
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
                updated: 0,
            },
        );
    }
    // The time in the Calendar: this week and the one before.
    let cal = s
        .agenda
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
        s.agenda.tasks.push(t);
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
    s.library = Default::default();
}

/// Billing's screens for the captures (`--bill …`): the view, a menu or a dialog open.
pub fn billing_shot(
    app: &mut crate::app::CleisApp,
    what: &str,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<crate::app::CleisApp>,
) {
    use crate::app::Tab;
    use crate::screens::billing::{Dialog, Field, Menu, ProjTab, View};
    app.load_library();
    let Some(s) = app.session() else { return };
    let tr = |x: &str| crate::i18n::tr_dynamic(x);
    let film = crate::billing::projects(s)
        .into_iter()
        .find(|p| p.name == tr("Brand film"))
        .map(|p| p.page);
    let quote = crate::billing::quotes(s)
        .into_iter()
        .find(|q| {
            q.project == film.r() && q.status == reelin_core::facturation::QuoteStatus::Signed
        })
        .map(|q| q.id);
    let draft = crate::billing::quotes(s)
        .into_iter()
        .find(|q| q.status == reelin_core::facturation::QuoteStatus::Draft)
        .map(|q| q.id);
    let rejected = crate::billing::invoices(s)
        .into_iter()
        .find(|i| i.state() == reelin_core::facturation::InvoiceState::Rejected)
        .map(|i| i.id);
    let cashed = crate::billing::invoices(s)
        .into_iter()
        .filter(|i| i.state() == reelin_core::facturation::InvoiceState::Cashed)
        .max_by_key(|i| i.date)
        .map(|i| i.id);
    s.tab = Tab::Billing;
    let ui = &mut s.billing.ui;
    match what {
        "projects" => ui.view = View::Projects(Default::default()),
        "project" => ui.view = View::Project(film.unwrap_or_default()),
        "project-quote" => {
            ui.view = View::Project(film.unwrap_or_default());
            ui.proj_tab = ProjTab::Quote;
        }
        "project-time" => {
            ui.view = View::Project(film.unwrap_or_default());
            ui.proj_tab = ProjTab::Time;
        }
        "new-invoice" => {
            ui.view = View::Project(film.unwrap_or_default());
            ui.menu = Some(Menu::Pick(Field::NewInvoice(film.unwrap_or_default())));
        }
        "quotes" => ui.view = View::Quotes,
        "quote" => ui.view = View::Quote(draft.or(quote).unwrap_or_default()),
        "quote-signed" => ui.view = View::Quote(quote.unwrap_or_default()),
        "quote-add" => {
            let id = draft.unwrap_or_default();
            ui.view = View::Quote(id);
            ui.menu = Some(Menu::AddLine(id));
        }
        "quote-preview" => {
            ui.view = View::Quote(draft.unwrap_or_default());
            ui.preview = true;
        }
        "send" => {
            ui.view = View::Quote(draft.unwrap_or_default());
            ui.dialog = Some(Dialog::Send(draft.unwrap_or_default()));
        }
        "invoices" => {
            ui.view = View::Invoices;
            ui.invoice = cashed;
        }
        "invoice-rejected" => {
            ui.view = View::Invoices;
            ui.invoice = rejected;
        }
        "payment" => {
            ui.view = View::Invoices;
            let late = crate::billing::invoices(s)
                .into_iter()
                .find(|i| {
                    i.to_collect() > 0 && i.state() == reelin_core::facturation::InvoiceState::Sent
                })
                .map(|i| i.id);
            let ui = &mut s.billing.ui;
            ui.invoice = late;
            ui.dialog = late.map(Dialog::Payment);
        }
        "purchases" => ui.view = View::Purchases,
        "rates" => ui.view = View::Rates,
        "clients" => ui.view = View::Clients,
        "freelancers" => ui.view = View::Freelancers,
        "settings" => {
            s.tab = Tab::Settings;
            s.settings_page = "Billing";
        }
        "contact" => {
            s.tab = Tab::Contacts;
            let bank = s
                .contacts
                .iter()
                .find(|c| {
                    c.company == "Example Bank"
                        && c.kind == cleis_core::contact::ContactKind::Organization
                })
                .map(|c| c.id);
            s.selected_contact = bank;
            s.contacts_ui.tab = 3;
        }
        "cal-detail" => {
            s.tab = Tab::Calendar;
            let k = s
                .agenda
                .tasks
                .iter()
                .find(|k| {
                    k.activity.as_deref() == Some("edit") && k.page == film && k.end_day.is_some()
                })
                .map(|k| (k.id, k.day));
            if let Some((id, day)) = k {
                s.agenda.detail = Some(crate::screens::agenda::Detail::Task(id));
                if let Some(d) = day {
                    s.agenda.day = d;
                }
            }
        }
        "cal-time" => {
            s.tab = Tab::Calendar;
            s.prefs.calendar.view = "time".into();
        }
        _ => ui.view = View::Overview,
    }
    if what == "contact" {
        app.ensure_contact_editor(window, cx);
    }
    cx.notify();
}

/// Mockup 77c: what Have I Been Pwned would say of the demo's passwords (never asked: the demo
/// stays off the network).
pub fn leaks(s: &mut crate::app::Session) {
    s.prefs.leak_check = Some(true);
    for e in &s.entries {
        if !e.uses_password() || e.password.is_empty() {
            continue;
        }
        let n = match e.password.as_str() {
            "Studio2024" => 3842,
            "admin1234" => 268_493,
            _ => 0,
        };
        s.leaks
            .seen
            .insert(e.id, (seamline_crypto::sha256(e.password.as_bytes()), n));
    }
    s.leaks.at = Some(cleis_core::now() - 120);
}
