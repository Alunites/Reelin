//! Numérotation des factures contre un vrai serveur Seamline (décision D-57, A6), sur
//! 127.0.0.1 et des données fictives : le moteur (`reelin_core::numerotation`) et le compteur du
//! serveur (`/v1/counter`) tels que l'app les enchaîne, sans l'interface.
//!
//! Scénarios : émissions à la suite, plancher repris des numéros déjà donnés, émissions
//! concurrentes depuis plusieurs postes, serveur arrêté puis relancé (reprise de l'émission en
//! attente), réponse perdue et même facture émise depuis deux postes (clé de reprise de Seamline
//! 0.6.0 : même numéro, aucun trou), devis et commandes sur leurs propres compteurs.

use cleis_core::org::*;
use reelin_core::facturation::{
    Invoice, InvoiceKind, InvoiceState, Line, LineKind, Settings, Unit,
};
use reelin_core::numerotation::{self, Emission};
use seamline_crypto::{KeyPair, SigningKeyPair};
use seamline_net::{Client, NetError, Trust};
use seamline_server::App;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

struct Serveur {
    addr: String,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Serveur {
    fn lancer(dir: &std::path::Path, addr: Option<&str>) -> Serveur {
        let app: Arc<App> = App::open(dir).unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let (atx, arx) = std::sync::mpsc::channel();
        let addr = addr.unwrap_or("127.0.0.1:0").to_owned();
        let thread = std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async move {
                let l = tokio::net::TcpListener::bind(&addr).await.unwrap();
                atx.send(l.local_addr().unwrap().to_string()).unwrap();
                seamline_server::serve(app, l, async {
                    let _ = rx.await;
                })
                .await
                .unwrap();
            });
        });
        Serveur {
            addr: arx.recv().unwrap(),
            stop: Some(tx),
            thread: Some(thread),
        }
    }

    fn arreter(mut self) {
        let _ = self.stop.take().unwrap().send(());
        self.thread.take().unwrap().join().unwrap();
    }
}

struct Poste {
    addr: String,
    cert: [u8; 32],
    signing: SigningKeyPair,
    account: KeyPair,
    member: cleis_core::MemberId,
    client: Client,
}

fn rejoindre(addr: &str, code: &str, nom: &str) -> Poste {
    let inv = Invitation::parse(code).unwrap();
    let account = KeyPair::generate().unwrap();
    let signing = SigningKeyPair::generate().unwrap();
    let mut req = JoinRequest {
        token: inv.token.to_vec(),
        name: nom.into(),
        email: format!("{}@example-studio.com", nom.to_lowercase()),
        device: format!("PC-{nom}"),
        account_public: account.public().0,
        verify_key: signing.verifying_key().0,
        signature: [0; 64],
        proof: vec![],
    };
    req.signature = signing.sign(JOIN_DOMAIN, &req.signed_bytes());
    let first = Client::new(addr, Trust::Prefix(inv.pin));
    let reply: JoinReply = first.call("/v1/join", &req).unwrap();
    let mut p = Poste {
        addr: addr.to_owned(),
        cert: reply.org.cert,
        signing,
        account,
        member: reply.member,
        client: Client::new(addr, Trust::Pinned(vec![reply.org.cert])),
    };
    p.connecter();
    p
}

impl Poste {
    /// Un autre poste de la même personne (même session), pour des demandes simultanées. Le
    /// code d'invitation ne sert qu'une fois : les « postes » concurrents partagent ce membre.
    fn autre(&self) -> Poste {
        let mut client = Client::new(&self.addr, Trust::Pinned(vec![self.cert]));
        client.token = self.client.token.clone();
        Poste {
            addr: self.addr.clone(),
            cert: self.cert,
            signing: SigningKeyPair::generate().unwrap(),
            account: KeyPair::generate().unwrap(),
            member: self.member,
            client,
        }
    }

    fn connecter(&mut self) {
        let c: Challenge = self.client.call("/v1/challenge", &()).unwrap();
        let cert = match self.client.send("POST", "/v1/hello", None) {
            Ok(r) => r.cert,
            Err(_) => [0; 32],
        };
        let sig = self
            .signing
            .sign(SIGN_IN_DOMAIN, &sign_in_message(&c.nonce, &cert));
        let reply: SessionReply = self
            .client
            .call(
                "/v1/session",
                &SessionRequest {
                    member: self.member,
                    nonce: c.nonce,
                    signature: sig,
                    device: "PC".into(),
                    code: None,
                    remembered: None,
                    id_token: None,
                    pin: None,
                    key: Some(self.account.public().0.to_vec()),
                },
            )
            .unwrap();
        self.client.token = Some(reply.token);
    }

    /// La demande que fait l'app pour un devis ou une commande (`reelin_tirer_numero`).
    fn tirer(&self, t: &numerotation::Tirage) -> String {
        let r = self
            .client
            .call::<_, NumberReply>(
                "/v1/counter",
                &NextNumber {
                    name: t.compteur.clone(),
                    floor: t.plancher,
                    key: None,
                },
            )
            .unwrap();
        t.numero(r.value).unwrap()
    }

    /// La demande que fait l'app (`bill_demander_numero`) : compteur, plancher, clé.
    fn numero(&self, e: &Emission) -> Result<u32, NetError> {
        self.numero_vu(e).map(|r| r.value as u32)
    }

    /// La demande que fait l'app (`bill_demander_numero`) : compteur, plancher, clé (S-06).
    fn numero_vu(&self, e: &Emission) -> Result<NumberReply, NetError> {
        self.client.call::<_, NumberReply>(
            "/v1/counter",
            &NextNumber {
                name: e.compteur.clone(),
                floor: e.plancher,
                key: Some(e.cle.clone()),
            },
        )
    }
}

fn dossier_temporaire() -> PathBuf {
    let d = std::env::temp_dir().join(format!("reelin-numerotation-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn brouillon(n: u128) -> Invoice {
    Invoice {
        id: Uuid::from_u128(n),
        kind: InvoiceKind::Full,
        lines: vec![Line {
            kind: LineKind::Text,
            unit: Unit::Flat,
            qty: 1000,
            price: 10_000 + n as i64,
            vat: 2000,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn jour() -> i64 {
    reelin_core::jours::days_from_ymd(2027, 3, 31).unwrap()
}

/// Émet une facture de bout en bout comme l'app : émission préparée, numéro demandé, facture
/// numérotée.
fn emettre(p: &Poste, s: &Settings, inv: &Invoice, emises: &[Invoice]) -> (Invoice, Emission) {
    let e = numerotation::preparer(inv, s, jour(), 1, emises.iter(), None).unwrap();
    let n = p.numero(&e).unwrap();
    let e = e.tentative(2).avec_numero(n, 2);
    let f = numerotation::numeroter(inv, s, &e, n, 3).unwrap();
    (f, e)
}

fn numeros(fs: &[Invoice]) -> Vec<&str> {
    fs.iter().map(|f| f.number.as_str()).collect()
}

#[test]
fn factures_numerotees_par_le_serveur() {
    let dir = dossier_temporaire().join("data");
    let code = App::init(&dir, "Exemple Studio", &[]).unwrap();
    let srv = Serveur::lancer(&dir, None);
    let lea = rejoindre(&srv.addr, &code, "Lea");
    let s = Settings::default();

    // 1. À la suite : 1, 2, 3, sans trou.
    let mut emises: Vec<Invoice> = vec![];
    for i in 1..=3 {
        let (f, _) = emettre(&lea, &s, &brouillon(i), &emises);
        assert_eq!(f.state(), InvoiceState::Issued);
        assert_eq!(f.date, jour());
        emises.push(f);
    }
    assert_eq!(
        numeros(&emises),
        ["F-2027-0001", "F-2027-0002", "F-2027-0003"]
    );

    // 2. Les avoirs ont leur série.
    let avoir = Invoice {
        kind: InvoiceKind::Credit(Uuid::from_u128(1)),
        ..brouillon(50)
    };
    let (a, e) = emettre(&lea, &s, &avoir, &emises);
    assert_eq!(
        (a.number.as_str(), e.compteur.as_str()),
        ("A-2027-001", "avoir-2027")
    );

    // 3. Plancher : numéros donnés avant le compteur (série 2028 commencée ailleurs à 12).
    let ailleurs = Invoice {
        number: "F-2028-0012".into(),
        date: reelin_core::jours::days_from_ymd(2028, 1, 5).unwrap(),
        steps: vec![reelin_core::facturation::Step {
            state: InvoiceState::Issued,
            ..Default::default()
        }],
        ..brouillon(60)
    };
    let e = numerotation::preparer(
        &brouillon(61),
        &s,
        reelin_core::jours::days_from_ymd(2028, 1, 6).unwrap(),
        1,
        [ailleurs].iter(),
        None,
    )
    .unwrap();
    assert_eq!((e.compteur.as_str(), e.plancher), ("facture-2028", 13));
    assert_eq!(lea.numero(&e).unwrap(), 13);

    // 4. Émissions concurrentes : trois postes, vingt factures, au même moment.
    let postes: Vec<Poste> = (0..3).map(|_| lea.autre()).collect();
    let base = emises.clone();
    let mut toutes: Vec<Invoice> = std::thread::scope(|sc| {
        let fils: Vec<_> = (0..20u128)
            .map(|i| {
                let p = &postes[(i % 3) as usize];
                let s = &s;
                let base = &base;
                sc.spawn(move || emettre(p, s, &brouillon(100 + i), base).0)
            })
            .collect();
        fils.into_iter().map(|f| f.join().unwrap()).collect()
    });
    toutes.extend(emises.iter().cloned());
    let mut vus: Vec<&str> = numeros(&toutes);
    vus.sort();
    let attendus: Vec<String> = (1..=23).map(|n| format!("F-2027-{n:04}")).collect();
    assert_eq!(
        vus,
        attendus.iter().map(String::as_str).collect::<Vec<_>>(),
        "ni trou ni doublon"
    );
    assert!(numerotation::manquants("F-{YYYY}-{####}", 2027, numeros(&toutes), &[]).is_empty());

    // 5. Serveur arrêté : l'émission reste en attente, puis reprend au même jour.
    let addr = srv.addr.clone();
    srv.arreter();
    let inv = brouillon(200);
    let e = numerotation::preparer(&inv, &s, jour(), 1, toutes.iter(), None).unwrap();
    assert!(lea.numero(&e).is_err());
    let e = e.tentative(2);
    assert!(e.en_attente());
    let srv = Serveur::lancer(&dir, Some(&addr));
    let mut lea = lea;
    lea.connecter();
    let reprise = numerotation::preparer(&inv, &s, jour() + 1, 5, toutes.iter(), Some(&e)).unwrap();
    assert_eq!(reprise, e, "même émission, même jour");
    let n = lea.numero(&reprise).unwrap();
    let f = numerotation::numeroter(&inv, &s, &reprise.avec_numero(n, 6), n, 7).unwrap();
    assert_eq!((f.number.as_str(), f.date), ("F-2027-0024", jour()));
    toutes.push(f);

    // 6. Réponse perdue : la seconde demande, même clé, rend le même numéro (S-06 de
    //    Seamline) ; pas de trou. Deux postes qui émettent la même facture reçoivent aussi le
    //    même numéro.
    let inv = brouillon(300);
    let e = numerotation::preparer(&inv, &s, jour(), 1, toutes.iter(), None).unwrap();
    let perdu = lea.numero_vu(&e).unwrap();
    let recu = lea.numero_vu(&e).unwrap();
    assert_eq!((perdu.value, perdu.again), (recu.value, false));
    assert!(recu.again, "redonné, pas tiré de nouveau");
    let autre_poste = lea.autre();
    assert_eq!(autre_poste.numero(&e).unwrap() as i64, recu.value);
    let n = recu.value as u32;
    let e = e.avec_numero(n, 2);
    assert!(e.orphelins.is_empty());
    let f = numerotation::numeroter(&inv, &s, &e, n, 3).unwrap();
    assert_eq!(f.number, "F-2027-0025");
    toutes.push(f);
    assert!(numerotation::manquants("F-{YYYY}-{####}", 2027, numeros(&toutes), &[]).is_empty());

    // 7. Devis et commandes : leurs propres compteurs, au-dessus des numéros déjà pris, jamais
    //    deux fois le même depuis plusieurs postes ; les factures ne sont pas touchées.
    let pris = ["D-2027-007", "D-2026-040"];
    let t = numerotation::Tirage::de(numerotation::Piece::Devis, &s.quote_pattern, jour(), pris);
    assert_eq!(lea.tirer(&t), "D-2027-008");
    let postes: Vec<Poste> = (0..3).map(|_| lea.autre()).collect();
    let mut devis: Vec<String> = std::thread::scope(|sc| {
        let h: Vec<_> = postes
            .iter()
            .map(|p| sc.spawn(|| (0..4).map(|_| p.tirer(&t)).collect::<Vec<_>>()))
            .collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    devis.sort();
    let attendus: Vec<String> = (9..=20).map(|n| format!("D-2027-{n:03}")).collect();
    assert_eq!(devis, attendus);
    let c = numerotation::Tirage::de(
        numerotation::Piece::Commande,
        numerotation::MOTIF_COMMANDE,
        jour(),
        ["BC-2027-0002"],
    );
    assert_eq!(
        (lea.tirer(&c), lea.tirer(&c)),
        ("BC-2027-0003".into(), "BC-2027-0004".into())
    );
    let inv = brouillon(400);
    let e = numerotation::preparer(&inv, &s, jour(), 1, toutes.iter(), None).unwrap();
    let n = lea.numero(&e).unwrap();
    let derniere = numerotation::plancher(&s.invoice_pattern, 2027, numeros(&toutes)) as u32;
    assert_eq!(
        n, derniere,
        "la série des factures continue sans trou dû aux devis"
    );
    srv.arreter();
}
