//! Essais de caractérisation de la facturation (décision D-57, étape 2).
//!
//! Ils figent ce que calcule la facturation reprise de Cleis : numérotation, montants, TVA,
//! acomptes, soldes, avoirs, contrôles des mentions, XML Factur-X, chiffres d'un dossier, formats
//! des fiches `b…`. Le rapport produit est comparé, octet par octet, à `attendus/facturation.txt`.
//!
//! Le rapport a été figé contre `cleis_core::billing` (étape 2), puis le module `sujet` a été
//! tourné vers `reelin_core::facturation` (étape 4) sans changer une ligne du rapport.
//! Régénérer le fichier attendu (seulement à la création, jamais pour faire passer un essai) :
//! `REELIN_FIGER=1 cargo test -p reelin-core --test caracterisation_facturation`.

use std::fmt::Write as _;
use uuid::Uuid;

mod sujet {
    pub use reelin_core::facturation::*;
    pub use reelin_core::ids::{ContactId, MemberId, PageId, SpaceId};
    pub use reelin_core::jours::{days_from_ymd, ymd};
}

use sujet::*;

fn u(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn jour(y: i64, m: u32, d: u32) -> i64 {
    days_from_ymd(y, m, d).expect("date valide")
}

fn ligne(
    id: &str,
    kind: LineKind,
    unit: Unit,
    qty: i64,
    price: i64,
    discount: u32,
    vat: u32,
) -> Line {
    Line {
        id: id.into(),
        kind,
        description: format!("Ligne {id}"),
        unit,
        qty,
        price,
        discount,
        vat,
        ..Default::default()
    }
}

/// Les lignes sans leurs identifiants (tirés au hasard par la facturation).
fn sans_ids(lines: &[Line]) -> Vec<(LineKind, String, Unit, i64, i64, u32, u32)> {
    lines
        .iter()
        .map(|l| {
            (
                l.kind.clone(),
                l.description.clone(),
                l.unit,
                l.qty,
                l.price,
                l.discount,
                l.vat,
            )
        })
        .collect()
}

fn reglages() -> Settings {
    Settings {
        space: SpaceId(u(1)),
        legal_name: "Exemple Studio SAS".into(),
        siren: "900990042".into(),
        siret: "90099004200017".into(),
        vat_number: "FR 34 900990042".into(),
        address: "8 rue de l'Exemple, 69002 Lyon".into(),
        iban: "FR76 9999 9999 9999 9999 9999 999".into(),
        bic: "EXAMFRPP".into(),
        ..Default::default()
    }
}

fn client_societe() -> Party {
    Party {
        contact: Some(ContactId(u(20))),
        name: "Banque Exemple".into(),
        legal_name: "Banque Exemple SA".into(),
        siren: "900 990 001".into(),
        vat_number: "FR 12 900990001".into(),
        address: "4 rue de l'Exemple\n75002 Paris".into(),
        delivery: String::new(),
        email: "factures@example-banque.com".into(),
        person: "Claire Exemple · Responsable".into(),
        person_email: "claire@example-banque.com".into(),
        purchase_order: "BC-778 & <urgent>".into(),
    }
}

fn devis_type() -> Quote {
    Quote {
        id: u(100),
        space: SpaceId(u(1)),
        number: "D-2027-041".into(),
        title: "Film de marque".into(),
        project: Some(PageId(u(500))),
        client: client_societe(),
        date: jour(2027, 1, 4),
        valid_days: 30,
        lines: vec![
            ligne("s1", LineKind::Section, Unit::Flat, 0, 0, 0, 2000),
            ligne(
                "a1",
                LineKind::Activity("cam".into()),
                Unit::Day,
                3000,
                65_000,
                0,
                2000,
            ),
            ligne(
                "a2",
                LineKind::Activity("edit".into()),
                Unit::Day,
                2500,
                55_000,
                1000,
                2000,
            ),
            ligne(
                "a3",
                LineKind::Activity("pm".into()),
                Unit::Hour,
                7500,
                9_000,
                0,
                2000,
            ),
            ligne("n1", LineKind::Note, Unit::Flat, 1000, 5_000, 0, 2000),
            ligne("t1", LineKind::Text, Unit::Flat, 1000, 33_333, 333, 550),
            ligne(
                "p1",
                LineKind::Purchase(Some(u(300))),
                Unit::Flat,
                1000,
                120_000,
                0,
                2000,
            ),
            ligne("t0", LineKind::Text, Unit::Flat, 1000, 0, 0, 1000),
        ],
        status: QuoteStatus::Signed,
        sent: Some(1_800_000_000),
        signed: Some(jour(2027, 1, 10)),
        deposit: 30,
        operation: Operation::Services,
        vat_on_debits: false,
        payment: "30 jours".into(),
        notes: "Notes".into(),
        objet: String::new(),
        introduction: String::new(),
        remise: 0,
        invoices: vec![u(200)],
        created: 1_799_000_000,
        updated: 1_800_000_100,
    }
}

fn facture(id: u128, kind: InvoiceKind, lines: Vec<Line>) -> Invoice {
    Invoice {
        id: u(id),
        space: SpaceId(u(1)),
        number: format!("F-2027-{id:04}"),
        kind,
        title: "Film de marque".into(),
        quote: Some(u(100)),
        project: Some(PageId(u(500))),
        client: client_societe(),
        date: jour(2027, 1, 8),
        due: jour(2027, 2, 7),
        lines,
        operation: Operation::Services,
        vat_on_debits: false,
        steps: vec![Step {
            state: InvoiceState::Issued,
            at: 1_800_000_000,
            note: String::new(),
        }],
        payments: vec![],
        sent_to: String::new(),
        notes: String::new(),
        rebilled: vec![],
        created: 1_800_000_000,
        updated: 1_800_000_000,
    }
}

fn numerotation(r: &mut String) {
    writeln!(r, "## Numérotation").unwrap();
    for (pattern, year, n) in [
        ("D-{YYYY}-{###}", 2027, 41),
        ("F-{YY}{####}", 2027, 7),
        ("F-{YYYY}-{####}", 2026, 12_345),
        ("A-{YYYY}-{###}", 2099, 0),
        ("BC-{YYYY}-{MM}-{####}", 2027, 9),
        ("X{inconnu}-{##}", 2027, 3),
        ("sans compteur", 2027, 5),
        ("F-{YYYY", 2027, 1),
        ("{YY}", 2000, 1),
        ("{YY}", -1, 1),
    ] {
        writeln!(
            r,
            "number({pattern:?}, {year}, {n}) = {:?}",
            number(pattern, year, n)
        )
        .unwrap();
    }
    for (pattern, year, s) in [
        ("D-{YY}{###}", 2027, "D-27041"),
        ("F-{YYYY}-{####}", 2027, "F-2027-0013"),
        ("F-{YYYY}-{####}", 2027, "F-2026-0013"),
        ("F-{YYYY}-{####}", 2027, "F-2027-12345"),
        ("F-{YYYY}-{####}", 2027, "F-2027-"),
        ("F-{YYYY}-{####}", 2027, "F-2027-00a1"),
        ("sans compteur", 2027, "sans compteur"),
    ] {
        writeln!(
            r,
            "counter_of({pattern:?}, {year}, {s:?}) = {:?}",
            counter_of(pattern, year, s)
        )
        .unwrap();
    }
    for (pattern, year, taken) in [
        ("F-{YYYY}-{####}", 2027, vec!["F-2027-0001", "F-2027-0002"]),
        ("F-{YYYY}-{####}", 2027, vec!["F-2027-0012", "F-2026-0040"]),
        ("F-{YYYY}-{####}", 2027, vec![]),
        (
            "D-{YYYY}-{###}",
            2027,
            vec!["D-2027-999", "D-2027-1000", "n'importe quoi"],
        ),
    ] {
        writeln!(
            r,
            "next_number({pattern:?}, {year}, {taken:?}) = {:?}",
            next_number(pattern, year, taken.iter().copied())
        )
        .unwrap();
    }
}

fn montants(r: &mut String) {
    writeln!(r, "## Montants des lignes").unwrap();
    for kind in [
        LineKind::Activity("cam".into()),
        LineKind::Text,
        LineKind::Purchase(None),
        LineKind::Section,
        LineKind::Note,
    ] {
        for (qty, price) in [
            (1000, 10_000),
            (2500, 33_333),
            (333, 1),
            (1, 499),
            (1, 500),
            (1500, -10_001),
            (-1000, 7_777),
            (0, 5),
        ] {
            for discount in [0, 1, 1250, 10_000, 12_000] {
                let l = ligne("x", kind.clone(), Unit::Day, qty, price, discount, 2000);
                write!(r, "{} ", l.amount()).unwrap();
            }
        }
        writeln!(r, "<- {kind:?}").unwrap();
    }
    writeln!(r, "## Minutes vendues").unwrap();
    for (kind, unit) in [
        (LineKind::Activity("a".into()), Unit::Day),
        (LineKind::Activity("a".into()), Unit::Hour),
        (LineKind::Activity("a".into()), Unit::Flat),
        (LineKind::Text, Unit::Day),
    ] {
        for qty in [1000, 2500, 333, -1000] {
            let l = ligne("x", kind.clone(), unit, qty, 1, 0, 0);
            write!(r, "{}/{} ", l.minutes(420), l.minutes(480)).unwrap();
        }
        writeln!(r, "<- {kind:?} {unit:?}").unwrap();
    }
    writeln!(r, "## Totaux").unwrap();
    let jeux: Vec<(&str, Vec<Line>)> = vec![
        ("vide", vec![]),
        ("devis type", devis_type().lines),
        (
            "taux mêlés et arrondis",
            vec![
                ligne("a", LineKind::Text, Unit::Flat, 1000, 1_005, 0, 2000),
                ligne("b", LineKind::Text, Unit::Flat, 1000, 1_005, 0, 2000),
                ligne("c", LineKind::Text, Unit::Flat, 1000, 1_015, 0, 550),
                ligne("d", LineKind::Text, Unit::Flat, 1000, 999, 0, 210),
                ligne("e", LineKind::Text, Unit::Flat, 1000, 12_345, 0, 0),
                ligne("f", LineKind::Text, Unit::Flat, 1000, 25, 0, 1000),
            ],
        ),
        (
            "avoir",
            vec![
                ligne("a", LineKind::Text, Unit::Flat, 1000, -144_000, 0, 2000),
                ligne("b", LineKind::Text, Unit::Flat, 1000, -5, 0, 2000),
            ],
        ),
        (
            "base nulle sur un taux",
            vec![
                ligne("a", LineKind::Text, Unit::Flat, 1000, 10_000, 0, 2000),
                ligne("b", LineKind::Text, Unit::Flat, 1000, -10_000, 0, 2000),
                ligne("c", LineKind::Text, Unit::Flat, 1000, 500, 0, 1000),
            ],
        ),
        (
            "lignes à zéro",
            vec![
                ligne(
                    "a",
                    LineKind::Activity("x".into()),
                    Unit::Day,
                    0,
                    50_000,
                    0,
                    2000,
                ),
                ligne("b", LineKind::Purchase(None), Unit::Flat, 1000, 0, 0, 550),
            ],
        ),
    ];
    for (nom, lines) in jeux {
        let t = totals(&lines);
        writeln!(
            r,
            "{nom}: HT {} TVA {:?} (total {}) TTC {}",
            t.excl,
            t.vat,
            t.vat_total(),
            t.incl
        )
        .unwrap();
    }
}

fn catalogue_et_couts(r: &mut String) {
    writeln!(r, "## Catalogue et coûts").unwrap();
    let base = Activity {
        id: "cam".into(),
        name: "Cadreur".into(),
        icon: None,
        unit: Unit::Day,
        day: None,
        hour: None,
        flat: None,
        section: "Tournage".into(),
    };
    for unit in Unit::ALL {
        for (day, hour, flat) in [
            (Some(65_000), Some(9_000), Some(120_000)),
            (None, Some(9_000), None),
            (Some(65_000), None, None),
            (None, None, Some(120_000)),
            (None, None, None),
        ] {
            let a = Activity {
                unit,
                day,
                hour,
                flat,
                ..base.clone()
            };
            writeln!(
                r,
                "{unit:?} {day:?} {hour:?} {flat:?}: prix {} dépassement 90 min {} / 0 j {}",
                a.price(),
                a.value_of_minutes(90, 420),
                a.value_of_minutes(90, 0)
            )
            .unwrap();
        }
    }
    for (per_day, per_hour) in [
        (Some(32_000), Some(5_000)),
        (None, Some(5_000)),
        (None, None),
    ] {
        let p = PersonCost {
            per_day,
            per_hour,
            ..Default::default()
        };
        writeln!(
            r,
            "coût {per_day:?} {per_hour:?}: 630 min {} / 7 min {}",
            p.cost_of(630, 420),
            p.cost_of(7, 420)
        )
        .unwrap();
    }
    let mut s = reglages();
    writeln!(
        r,
        "minutes par jour {} ; taux appliqué {}",
        s.minutes_a_day(),
        s.charged_rate()
    )
    .unwrap();
    s.hours_a_day = 0;
    s.regime = Regime::Franchise;
    writeln!(
        r,
        "0 h -> minutes par jour {} ; franchise -> taux {}",
        s.minutes_a_day(),
        s.charged_rate()
    )
    .unwrap();
    writeln!(r, "vendu par activité {:?}", devis_type().sold(420)).unwrap();
    let rates = Rates {
        activities: vec![
            base.clone(),
            Activity {
                id: "edit".into(),
                ..base.clone()
            },
        ],
        ..Default::default()
    };
    writeln!(
        r,
        "activité edit trouvée {} ; inconnue {}",
        rates.activity("edit").is_some(),
        rates.activity("zz").is_some()
    )
    .unwrap();
    let m = MemberId(u(7));
    let costs = Costs {
        people: vec![PersonCost {
            id: "p".into(),
            member: Some(m),
            ..Default::default()
        }],
        ..Default::default()
    };
    writeln!(
        r,
        "coût du membre 7 {} ; du membre 8 {}",
        costs.of_member(m).is_some(),
        costs.of_member(MemberId(u(8))).is_some()
    )
    .unwrap();
}

fn factures(r: &mut String) {
    writeln!(r, "## États des factures").unwrap();
    let lines = vec![ligne(
        "a",
        LineKind::Text,
        Unit::Flat,
        1000,
        100_000,
        0,
        2000,
    )];
    let etats = [
        InvoiceState::Draft,
        InvoiceState::Issued,
        InvoiceState::Sent,
        InvoiceState::Approved,
        InvoiceState::Disputed,
        InvoiceState::Rejected,
        InvoiceState::Cashed,
    ];
    for etat in etats {
        for paye in [0, 50_000, 130_000] {
            for credit in [false, true] {
                let mut f = facture(
                    1,
                    if credit {
                        InvoiceKind::Credit(u(9))
                    } else {
                        InvoiceKind::Full
                    },
                    lines.clone(),
                );
                f.steps = if etat == InvoiceState::Draft {
                    vec![]
                } else {
                    vec![Step {
                        state: etat,
                        at: 1,
                        note: String::new(),
                    }]
                };
                if paye > 0 {
                    f.payments = vec![Payment {
                        day: jour(2027, 1, 20),
                        cents: paye,
                        note: "virement".into(),
                    }];
                }
                writeln!(
                    r,
                    "{etat:?} payé {paye} avoir {credit}: état {:?} émise {} compte {} payé {} à encaisser {} retard(échéance-1) {:?} retard(+10) {:?}",
                    f.state(),
                    f.issued(),
                    f.counts(),
                    f.paid(),
                    f.to_collect(),
                    f.late(f.due - 1),
                    f.late(f.due + 10)
                )
                .unwrap();
            }
        }
    }
}

fn devis_principal(r: &mut String) {
    writeln!(r, "## Devis principal").unwrap();
    let mk = |id: u128, status: QuoteStatus, signed: Option<i64>, created: i64| Quote {
        id: u(id),
        status,
        signed,
        created,
        ..Default::default()
    };
    let cas: Vec<(&str, Vec<Quote>)> = vec![
        ("aucun", vec![]),
        (
            "brouillon et envoyé",
            vec![
                mk(1, QuoteStatus::Draft, None, 10),
                mk(2, QuoteStatus::Sent, None, 20),
            ],
        ),
        ("refusé seul", vec![mk(1, QuoteStatus::Refused, None, 10)]),
        (
            "signé ancien et brouillon récent",
            vec![
                mk(1, QuoteStatus::Signed, Some(5), 10),
                mk(2, QuoteStatus::Draft, None, 99),
            ],
        ),
        (
            "deux signés",
            vec![
                mk(1, QuoteStatus::Signed, Some(5), 10),
                mk(2, QuoteStatus::Signed, Some(4), 99),
                mk(3, QuoteStatus::Signed, Some(5), 11),
            ],
        ),
        (
            "refusé récent",
            vec![
                mk(1, QuoteStatus::Sent, None, 10),
                mk(2, QuoteStatus::Refused, None, 99),
            ],
        ),
    ];
    for (nom, qs) in cas {
        let refs: Vec<&Quote> = qs.iter().collect();
        writeln!(r, "{nom}: {:?}", main_quote(&refs).map(|q| q.id)).unwrap();
    }
}

fn chiffres(r: &mut String) {
    writeln!(r, "## Chiffres d'un dossier").unwrap();
    let settings = reglages();
    let rates = Rates {
        activities: vec![
            Activity {
                id: "edit".into(),
                name: "Montage".into(),
                day: Some(55_000),
                ..Default::default()
            },
            Activity {
                id: "cam".into(),
                name: "Cadreur".into(),
                day: Some(65_000),
                ..Default::default()
            },
            Activity {
                id: "pm".into(),
                name: "Production".into(),
                hour: Some(9_000),
                unit: Unit::Hour,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let salarie = MemberId(u(7));
    let freelance = MemberId(u(8));
    let inconnu = MemberId(u(9));
    let costs = Costs {
        people: vec![
            PersonCost {
                id: "s".into(),
                member: Some(salarie),
                kind: CostKind::Staff,
                per_day: Some(32_000),
                ..Default::default()
            },
            PersonCost {
                id: "f".into(),
                member: Some(freelance),
                kind: CostKind::Freelancer,
                per_day: Some(40_000),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let page = PageId(u(500));
    let q = devis_type();
    let mut brouillon = devis_type();
    brouillon.id = u(101);
    brouillon.status = QuoteStatus::Draft;
    brouillon.created = 1_900_000_000;
    let mut acompte = facture(
        201,
        InvoiceKind::Deposit(30),
        deposit_lines(&q, 30, "Acompte 30 %"),
    );
    acompte.steps.push(Step {
        state: InvoiceState::Cashed,
        at: 2,
        note: String::new(),
    });
    let mut en_retard = facture(
        202,
        InvoiceKind::Step(40),
        vec![ligne(
            "x",
            LineKind::Text,
            Unit::Flat,
            1000,
            50_000,
            0,
            2000,
        )],
    );
    en_retard.payments = vec![Payment {
        day: 0,
        cents: 10_000,
        note: String::new(),
    }];
    let mut rejetee = facture(
        203,
        InvoiceKind::Full,
        vec![ligne(
            "x",
            LineKind::Text,
            Unit::Flat,
            1000,
            999_999,
            0,
            2000,
        )],
    );
    rejetee.steps.push(Step {
        state: InvoiceState::Rejected,
        at: 3,
        note: String::new(),
    });
    let brouillon_f = Invoice {
        steps: vec![],
        ..facture(
            204,
            InvoiceKind::Full,
            vec![ligne("x", LineKind::Text, Unit::Flat, 1000, 7, 0, 2000)],
        )
    };
    let achats = [
        Purchase {
            id: u(300),
            excl: 120_000,
            vat: 24_000,
            activity: Some("cam".into()),
            supplier_name: "Prestataire Exemple".into(),
            ..Default::default()
        },
        Purchase {
            id: u(301),
            excl: 30_000,
            activity: None,
            description: String::new(),
            category: "Travel".into(),
            supplier_name: "Train Exemple".into(),
            ..Default::default()
        },
        Purchase {
            id: u(302),
            excl: 15_000,
            activity: None,
            description: "Location".into(),
            supplier_name: String::new(),
            ..Default::default()
        },
        Purchase {
            id: u(303),
            excl: 99_000,
            status: PurchaseStatus::Disputed,
            activity: Some("edit".into()),
            ..Default::default()
        },
        Purchase {
            id: u(304),
            excl: 5_000,
            activity: Some("son".into()),
            supplier_name: "Son Exemple".into(),
            status: PurchaseStatus::Paid,
            ..Default::default()
        },
    ];
    let travail = vec![
        Work {
            project: page,
            activity: Some("edit".into()),
            member: Some(salarie),
            name: String::new(),
            minutes: 4 * 420 + 210,
            day: 1,
            task: None,
            event: None,
        },
        Work {
            project: page,
            activity: Some("edit".into()),
            member: Some(salarie),
            name: String::new(),
            minutes: 60,
            day: 2,
            task: None,
            event: None,
        },
        Work {
            project: page,
            activity: Some("cam".into()),
            member: Some(freelance),
            name: String::new(),
            minutes: 420,
            day: 2,
            task: None,
            event: None,
        },
        Work {
            project: page,
            activity: None,
            member: Some(inconnu),
            name: String::new(),
            minutes: 120,
            day: 3,
            task: None,
            event: None,
        },
        Work {
            project: page,
            activity: Some("cam".into()),
            member: None,
            name: "Renfort Exemple".into(),
            minutes: 300,
            day: 3,
            task: None,
            event: None,
        },
        Work {
            project: page,
            activity: Some("cam".into()),
            member: None,
            name: String::new(),
            minutes: 30,
            day: 3,
            task: None,
            event: None,
        },
    ];
    let partage = SharedProject {
        internal_cost: 77_700,
        by_activity: [("edit".to_string(), 50_000), ("absente".to_string(), 1)]
            .into_iter()
            .collect(),
    };
    type Scenario<'a> = (&'a str, Vec<&'a Quote>, Vec<&'a Invoice>, bool, bool);
    let scenarios: Vec<Scenario> = vec![
        (
            "complet, coûts connus",
            vec![&q, &brouillon],
            vec![&acompte, &en_retard, &rejetee, &brouillon_f],
            true,
            false,
        ),
        (
            "complet, coûts partagés",
            vec![&q, &brouillon],
            vec![&acompte, &en_retard],
            false,
            true,
        ),
        (
            "sans coûts ni partage",
            vec![&brouillon],
            vec![&acompte],
            false,
            false,
        ),
        ("sans devis", vec![], vec![&acompte], true, false),
        ("vide", vec![], vec![], false, false),
    ];
    for (nom, quotes, invoices, avec_couts, avec_partage) in scenarios {
        for today in [jour(2027, 2, 1), jour(2027, 3, 1)] {
            let f = figures(&Inputs {
                quotes: quotes.clone(),
                invoices: invoices.clone(),
                purchases: achats.iter().collect(),
                work: travail.clone(),
                rates: &rates,
                settings: &settings,
                costs: avec_couts.then_some(&costs),
                shared: avec_partage.then_some(&partage),
                today,
            });
            writeln!(r, "### {nom}, jour {today}").unwrap();
            writeln!(
                r,
                "devis {:?} {:?} devisé {} facturé {} à facturer {} achats {} interne {} coût interne {:?} vendu {} passé {} retard {} encaissé {}",
                f.quote, f.quote_status, f.quoted, f.invoiced, f.to_invoice, f.purchases, f.internal, f.internal_cost, f.sold, f.spent, f.overdue, f.cashed
            )
            .unwrap();
            writeln!(
                r,
                "marge brute {:?} nette {:?} dépassement {} pct(achats) {:?} pct(0) {:?}",
                f.gross(),
                f.net(),
                f.over(),
                f.pct(f.purchases),
                f.pct(0)
            )
            .unwrap();
            for l in &f.lines {
                writeln!(
                    r,
                    "  {:?} vendu {} passé {} vente {} coût {} dépasse {} membres {:?} noms {:?}",
                    l.activity,
                    l.sold,
                    l.spent,
                    l.sale,
                    l.cost,
                    l.over(),
                    l.members,
                    l.names
                )
                .unwrap();
            }
            writeln!(r, "  autres achats {:?}", f.other_purchases).unwrap();
            writeln!(
                r,
                "  statut {:?} / terminé {:?}",
                status(&f, false),
                status(&f, true)
            )
            .unwrap();
        }
    }
    writeln!(r, "## Statuts").unwrap();
    for qs in [
        None,
        Some(QuoteStatus::Draft),
        Some(QuoteStatus::Sent),
        Some(QuoteStatus::Signed),
        Some(QuoteStatus::Refused),
    ] {
        for (quoted, invoiced, cashed, overdue) in [
            (0, 0, 0, false),
            (100, 0, 0, false),
            (100, 100, 0, false),
            (100, 100, 100, false),
            (100, 150, 150, false),
            (0, 50, 50, false),
            (100, 50, 0, true),
        ] {
            let f = Figures {
                quote_status: qs,
                quoted,
                invoiced,
                cashed,
                overdue,
                ..Default::default()
            };
            write!(r, "{:?}/{:?} ", status(&f, false), status(&f, true)).unwrap();
        }
        writeln!(r, "<- {qs:?}").unwrap();
    }
}

fn pieces_derivees(r: &mut String) {
    writeln!(r, "## Acompte, solde, avoir").unwrap();
    let q = devis_type();
    for pct in [0, 30, 33, 100] {
        let d = deposit_lines(&q, pct, "Acompte");
        writeln!(r, "acompte {pct} %: {:?} -> {:?}", sans_ids(&d), totals(&d)).unwrap();
    }
    let acompte = facture(
        201,
        InvoiceKind::Deposit(30),
        deposit_lines(&q, 30, "Acompte 30 %"),
    );
    let etape = facture(
        202,
        InvoiceKind::Step(40),
        deposit_lines(&q, 40, "Étape 40 %"),
    );
    let avoir = facture(203, InvoiceKind::Credit(u(201)), credit_lines(&acompte));
    let brouillon = Invoice {
        steps: vec![],
        ..facture(
            204,
            InvoiceKind::Full,
            vec![ligne("x", LineKind::Text, Unit::Flat, 1000, 1, 0, 2000)],
        )
    };
    let solde = balance_lines(&q, &[&acompte, &etape, &avoir, &brouillon], "Déjà facturé");
    writeln!(r, "solde: {:?}", sans_ids(&solde)).unwrap();
    writeln!(r, "solde totaux: {:?}", totals(&solde)).unwrap();
    writeln!(
        r,
        "avoir: {:?} -> {:?}",
        sans_ids(&avoir.lines),
        avoir.totals()
    )
    .unwrap();
    let ids: Vec<&str> = solde
        .iter()
        .chain(&avoir.lines)
        .map(|l| l.id.as_str())
        .collect();
    writeln!(
        r,
        "identifiants neufs, 12 caractères: {}",
        ids.iter()
            .all(|i| i.len() == 12 && !["s1", "a1", "a2"].contains(i))
    )
    .unwrap();
}

fn controles(r: &mut String) {
    writeln!(r, "## Contrôles des mentions").unwrap();
    let s = reglages();
    let base = facture(
        1,
        InvoiceKind::Full,
        vec![ligne(
            "x",
            LineKind::Text,
            Unit::Flat,
            1000,
            144_000,
            0,
            2000,
        )],
    );
    let mut particulier = base.clone();
    particulier.client = Party {
        name: "Particulier Exemple".into(),
        ..Default::default()
    };
    let mut sans_siren = base.clone();
    sans_siren.client.siren.clear();
    let mut tva_seule = base.clone();
    tva_seule.client.legal_name.clear();
    tva_seule.client.siren.clear();
    let mut biens = base.clone();
    biens.operation = Operation::Goods;
    biens.client.address.clear();
    let mut mixte = base.clone();
    mixte.operation = Operation::Both;
    mixte.client.delivery = "Entrepôt Exemple, 13002 Marseille".into();
    mixte.vat_on_debits = true;
    let mut sans_societe = s.clone();
    sans_societe.siren = "123".into();
    for (nom, inv, reg, suite) in [
        ("société", &base, &s, true),
        ("particulier", &particulier, &s, true),
        ("sans SIREN", &sans_siren, &s, true),
        ("TVA seule", &tva_seule, &s, true),
        ("biens sans adresse", &biens, &s, false),
        ("mixte livré", &mixte, &s, true),
        ("entreprise incomplète", &base, &sans_societe, true),
    ] {
        writeln!(r, "{nom}:").unwrap();
        for c in checks(inv, reg, suite) {
            writeln!(r, "  {} = {:?} ok {} ({})", c.label, c.value, c.ok, c.fix).unwrap();
        }
    }
}

fn factur_x(r: &mut String) {
    writeln!(r, "## Factur-X").unwrap();
    let s = reglages();
    let q = devis_type();
    let mut franchise = reglages();
    franchise.regime = Regime::Franchise;
    franchise.iban.clear();
    franchise.penalties.clear();
    let mut complete = facture(12, InvoiceKind::Full, q.lines.clone());
    complete.payments = vec![Payment {
        day: 0,
        cents: 100_000,
        note: String::new(),
    }];
    complete.vat_on_debits = true;
    complete.client.email = "a&b@example-banque.com".into();
    let mut acompte = facture(
        13,
        InvoiceKind::Deposit(30),
        deposit_lines(&q, 30, "Acompte 30 % <devis>"),
    );
    acompte.operation = Operation::Goods;
    acompte.client.purchase_order.clear();
    let mut solde = facture(
        14,
        InvoiceKind::Balance,
        vec![ligne(
            "a",
            LineKind::Activity("cam".into()),
            Unit::Hour,
            -1500,
            9_000,
            500,
            0,
        )],
    );
    solde.operation = Operation::Both;
    solde.client = Party {
        name: "Particulier Exemple".into(),
        address: "sans code postal".into(),
        ..Default::default()
    };
    let avoir = facture(15, InvoiceKind::Credit(u(13)), credit_lines(&acompte));
    let cas: Vec<(&str, &Invoice, &Settings, bool)> = vec![
        ("complète", &complete, &s, false),
        ("acompte", &acompte, &s, false),
        ("solde particulier", &solde, &franchise, false),
        ("avoir", &avoir, &s, false),
        ("avoir d'acompte", &avoir, &s, true),
    ];
    for (nom, inv, reg, depot) in cas {
        writeln!(
            r,
            "### {nom}: type {} cadre {}",
            type_code(inv, depot),
            business_process(inv)
        )
        .unwrap();
        let mut sans_ids_inv = inv.clone();
        for (i, l) in sans_ids_inv.lines.iter_mut().enumerate() {
            l.id = format!("l{i}");
        }
        let x = cii_xml_of(&sans_ids_inv, reg, depot);
        writeln!(r, "{x}").unwrap();
        match purchase_from_cii(&x) {
            Some(p) => writeln!(
                r,
                "relu: numéro {:?} fournisseur {:?} date {} HT {} TVA {} mention {:?} description {:?}",
                p.number, p.supplier_name, p.date, p.excl, p.vat, p.mention, p.description
            )
            .unwrap(),
            None => writeln!(r, "relu: rien").unwrap(),
        }
    }
    assert_eq!(cii_xml(&complete, &s), cii_xml_of(&complete, &s, false));
    writeln!(r, "## Lecture de XML reçus").unwrap();
    for (nom, xml) in [
        ("vide", ""),
        (
            "sans numéro",
            "<rsm:ExchangedDocument></rsm:ExchangedDocument>",
        ),
        (
            "virgule décimale",
            "<rsm:ExchangedDocument><ram:ID>FX&amp;1</ram:ID><ram:IssueDateTime><udt:DateTimeString format=\"102\">20270229</udt:DateTimeString></ram:IssueDateTime></rsm:ExchangedDocument><ram:SellerTradeParty><ram:Name>Fournisseur &lt;Exemple&gt;</ram:Name></ram:SellerTradeParty><ram:SpecifiedTradeSettlementHeaderMonetarySummation><ram:TaxBasisTotalAmount>-12,5</ram:TaxBasisTotalAmount><ram:TaxTotalAmount currencyID=\"EUR\">2.505</ram:TaxTotalAmount></ram:SpecifiedTradeSettlementHeaderMonetarySummation> 293 B",
        ),
    ] {
        writeln!(
            r,
            "{nom}: {:?}",
            purchase_from_cii(xml).map(|p| (
                p.number,
                p.supplier_name,
                p.date,
                p.excl,
                p.vat,
                p.mention
            ))
        )
        .unwrap();
    }
    writeln!(r, "## Adresses et dates").unwrap();
    for a in [
        "8 rue de l'Exemple, 69002 Lyon",
        "Bâtiment B\n12 avenue Exemple\n75011 Paris Cedex 11",
        "1 place, 13001, Marseille",
        "sans code",
        "",
        "Rue, 1234 Ville, 98765",
    ] {
        writeln!(r, "{a:?} -> {:?}", split_address(a)).unwrap();
    }
    for d in [
        0,
        -1,
        jour(2027, 1, 8),
        jour(2028, 2, 29),
        jour(1999, 12, 31),
    ] {
        writeln!(r, "jour {d} -> {} {:?}", ymd_compact(d), ymd(d)).unwrap();
    }
    for (y, m, d) in [
        (2027, 2, 29),
        (2028, 2, 29),
        (2027, 13, 1),
        (2027, 4, 31),
        (2027, 1, 0),
    ] {
        writeln!(
            r,
            "days_from_ymd({y}, {m}, {d}) = {:?}",
            days_from_ymd(y, m, d)
        )
        .unwrap();
    }
}

fn formats(r: &mut String) {
    writeln!(r, "## Formats des fiches b…").unwrap();
    let q = devis_type();
    let mut inv = facture(12, InvoiceKind::Deposit(30), q.lines.clone());
    inv.payments = vec![Payment {
        day: 3,
        cents: 4,
        note: "n".into(),
    }];
    inv.rebilled = vec![u(300)];
    let purchase = Purchase {
        id: u(300),
        space: SpaceId(u(1)),
        supplier: Some(ContactId(u(21))),
        supplier_name: "Prestataire Exemple".into(),
        number: "FA-1".into(),
        date: 5,
        excl: 120_000,
        vat: 24_000,
        description: "Cadreur".into(),
        mention: String::new(),
        project: Some(PageId(u(500))),
        activity: Some("cam".into()),
        person: Some(ContactId(u(22))),
        category: "Freelance".into(),
        status: PurchaseStatus::Approved,
        rebill: true,
        rebilled_on: Some(u(12)),
        file: Some(("blob-1".into(), "facture.pdf".into())),
        created: 1,
        updated: 2,
    };
    let rates = Rates {
        space: SpaceId(u(1)),
        activities: vec![Activity {
            id: "cam".into(),
            name: "Cadreur".into(),
            icon: Some("camera".into()),
            unit: Unit::Day,
            day: Some(65_000),
            hour: None,
            flat: Some(1),
            section: "Tournage".into(),
        }],
        visibility: Visibility::default(),
        updated: 3,
    };
    let costs = Costs {
        space: SpaceId(u(2)),
        people: vec![PersonCost {
            id: "p".into(),
            member: Some(MemberId(u(7))),
            contact: None,
            name: "Personne".into(),
            kind: CostKind::Freelancer,
            per_day: Some(1),
            per_hour: Some(2),
            activities: vec!["cam".into()],
        }],
        updated: 4,
    };
    let proj = ProjectBill {
        page: PageId(u(500)),
        space: SpaceId(u(1)),
        carried: Carried::Client,
        lead: Some(MemberId(u(7))),
        updated: 5,
    };
    let shared = Shared {
        space: SpaceId(u(1)),
        projects: [(
            "p".to_string(),
            SharedProject {
                internal_cost: 1,
                by_activity: [("cam".to_string(), 2)].into_iter().collect(),
            },
        )]
        .into_iter()
        .collect(),
        costs: Some(costs.clone()),
        updated: 6,
    };
    let marker = Marker {
        space: SpaceId(u(3)),
        billing: SpaceId(u(1)),
        updated: 7,
    };
    let cb = ContactBilling {
        legal_name: "Banque Exemple SA".into(),
        siren: "900990001".into(),
        vat_rate: Some(550),
        operation: Operation::Both,
        purchase_order: true,
        rate_day: Some(1),
        ..Default::default()
    };
    let valeurs: Vec<(&str, serde_json::Value)> = vec![
        ("bquote", serde_json::to_value(&q).unwrap()),
        ("binvoice", serde_json::to_value(&inv).unwrap()),
        ("bpurchase", serde_json::to_value(&purchase).unwrap()),
        ("brates", serde_json::to_value(&rates).unwrap()),
        ("bcosts", serde_json::to_value(&costs).unwrap()),
        ("bset", serde_json::to_value(reglages()).unwrap()),
        ("bproj", serde_json::to_value(&proj).unwrap()),
        ("bshared", serde_json::to_value(&shared).unwrap()),
        ("bspace", serde_json::to_value(&marker).unwrap()),
        ("contact.billing", serde_json::to_value(&cb).unwrap()),
    ];
    for (sorte, v) in &valeurs {
        writeln!(r, "{sorte}: {}", canon(v)).unwrap();
    }
    // Relu puis réécrit : identique.
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Quote>(valeurs[0].1.clone()).unwrap())
            .unwrap(),
        valeurs[0].1
    );
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Invoice>(valeurs[1].1.clone()).unwrap())
            .unwrap(),
        valeurs[1].1
    );
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Purchase>(valeurs[2].1.clone()).unwrap())
            .unwrap(),
        valeurs[2].1
    );
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Shared>(valeurs[7].1.clone()).unwrap())
            .unwrap(),
        valeurs[7].1
    );
    // Fiches anciennes ou incomplètes : les valeurs par défaut.
    writeln!(r, "## Fiches incomplètes").unwrap();
    writeln!(
        r,
        "bquote {{}} -> {:?}",
        serde_json::from_str::<Quote>("{}").map(|q| (
            q.number,
            q.valid_days,
            q.deposit,
            q.status,
            q.operation
        ))
    )
    .unwrap();
    writeln!(
        r,
        "binvoice {{kind}} -> {:?}",
        serde_json::from_str::<Invoice>(
            r#"{"kind":{"t":"step","v":25},"steps":[{"state":"cashed"}]}"#
        )
        .map(|i| (i.state(), i.kind))
    )
    .unwrap();
    // L'espace par défaut est un identifiant neuf (UUIDv7) : fixé ici pour comparer.
    let mut vide = serde_json::from_str::<Settings>("{}").unwrap();
    vide.space = SpaceId(u(0));
    writeln!(
        r,
        "bset {{}} -> {}",
        canon(&serde_json::to_value(vide).unwrap())
    )
    .unwrap();
    writeln!(
        r,
        "line {{t:activity}} -> {:?}",
        serde_json::from_str::<Line>(r#"{"kind":{"t":"activity","v":"cam"},"qty":1000}"#)
            .map(|l| (l.kind, l.unit, l.qty))
    )
    .unwrap();
    writeln!(
        r,
        "line inconnue -> {}",
        serde_json::from_str::<Line>(r#"{"kind":{"t":"autre"}}"#).is_err()
    )
    .unwrap();
}

/// JSON aux clés triées, quel que soit l'ordre que garde `serde_json` (l'option
/// `preserve_order`, tirée par une autre crate de l'espace de travail, change l'ordre).
fn canon(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Object(m) => {
            let mut cles: Vec<&String> = m.keys().collect();
            cles.sort();
            let champs: Vec<String> = cles
                .into_iter()
                .map(|k| format!("{}:{}", serde_json::Value::String(k.clone()), canon(&m[k])))
                .collect();
            format!("{{{}}}", champs.join(","))
        }
        serde_json::Value::Array(a) => {
            format!("[{}]", a.iter().map(canon).collect::<Vec<_>>().join(","))
        }
        autre => autre.to_string(),
    }
}

fn rapport() -> String {
    let mut r = String::new();
    numerotation(&mut r);
    montants(&mut r);
    catalogue_et_couts(&mut r);
    factures(&mut r);
    devis_principal(&mut r);
    chiffres(&mut r);
    pieces_derivees(&mut r);
    controles(&mut r);
    factur_x(&mut r);
    formats(&mut r);
    r
}

#[test]
fn la_facturation_calcule_comme_avant() {
    let chemin =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/attendus/facturation.txt");
    let obtenu = rapport();
    if std::env::var_os("REELIN_FIGER").is_some() {
        std::fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        std::fs::write(&chemin, &obtenu).unwrap();
        return;
    }
    let attendu = std::fs::read_to_string(&chemin).expect("fichier attendu présent");
    if obtenu != attendu {
        let premiere = obtenu
            .lines()
            .zip(attendu.lines())
            .enumerate()
            .find(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| format!("ligne {} :\n  obtenu  {a}\n  attendu {b}", i + 1))
            .unwrap_or_else(|| format!("longueurs {} et {}", obtenu.len(), attendu.len()));
        panic!("la facturation ne calcule plus comme avant, {premiere}");
    }
}
