//! Entreprise d'essai sur le serveur du bureau (D-46, D-55 ; S-08 de Seamline 0.6.0) : un
//! serveur Seamline local héberge une seconde organisation sous `/o/<nom>` ; Reelin la rejoint par
//! le parcours de Cleis (`org::lookup`, `org::join`) avec l'adresse saisie telle quelle. Données
//! fictives, serveur sur 127.0.0.1, jamais le NAS.

use reelin_socle::screens::org::JoinAsk;
use seamline_crypto::{KeyPair, SigningKeyPair};
use seamline_net::Trust;
use seamline_server::App;
use std::sync::Arc;

fn demande(adresse: &str, code: &str, nom: &str, email: &str) -> JoinAsk {
    JoinAsk {
        org: String::new(),
        address: adresse.into(),
        code: code.into(),
        name: nom.into(),
        email: email.into(),
    }
}

#[test]
fn rejoindre_une_entreprise_hebergee() {
    let dir = std::env::temp_dir().join(format!("reelin-hebergee-{}", uuid::Uuid::new_v4()));
    let racine = App::init(&dir, "Exemple Studio", &[]).unwrap();
    let essai = App::add_org(&dir, "essai", "Bac à sable").unwrap();
    let app: Arc<App> = App::open(&dir).unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let (atx, arx) = std::sync::mpsc::channel();
    let fil = std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async move {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            atx.send(l.local_addr().unwrap().to_string()).unwrap();
            seamline_server::serve(app, l, async {
                let _ = rx.await;
            })
            .await
            .unwrap();
        });
    });
    let addr: String = arx.recv().unwrap();

    // L'adresse saisie avec le chemin de l'entreprise, comme dans l'accueil de Reelin.
    let saisie = format!("https://{addr}/o/essai/");
    let info = reelin_socle::org::lookup(&saisie, &essai).unwrap();
    assert_eq!(info.org, "Bac à sable");
    let compte = KeyPair::generate().unwrap();
    let signature = SigningKeyPair::generate().unwrap();
    let m = reelin_socle::org::join(
        &demande(&saisie, &essai, "Léa", "lea@example-studio.com"),
        compte.public().0,
        &signature,
    )
    .unwrap();
    assert_eq!(m.name, "Bac à sable");
    assert_eq!(m.address, format!("{addr}/o/essai"));
    let pin: [u8; 32] = data_encoding::HEXLOWER
        .decode(m.pins[0].as_bytes())
        .unwrap()
        .try_into()
        .unwrap();
    assert!(reelin_socle::org::answers_at(
        &m.address,
        &Trust::Pinned(vec![pin])
    ));

    // Le code de l'entreprise d'essai n'ouvre pas la vraie, et inversement.
    let autre = KeyPair::generate().unwrap();
    let signe = SigningKeyPair::generate().unwrap();
    assert!(
        reelin_socle::org::join(
            &demande(&addr, &essai, "Sam", "sam@example-studio.com"),
            autre.public().0,
            &signe,
        )
        .is_err()
    );
    let vraie = reelin_socle::org::join(
        &demande(&addr, &racine, "Sam", "sam@example-studio.com"),
        autre.public().0,
        &signe,
    )
    .unwrap();
    assert_eq!(vraie.name, "Exemple Studio");
    assert_ne!(vraie.org, m.org);

    let _ = tx.send(());
    fil.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
