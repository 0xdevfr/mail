use buvard_core::stockage::{Ecriture, NouveauMail, Reglages, Stockage};

static VERROU: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn stockage(reglages: Reglages) -> Option<Stockage> {
    let url = std::env::var("TEST_REDIS_URL").ok()?;
    let client = redis::Client::open(url.as_str()).ok()?;
    let mut connexion = client.get_multiplexed_async_connection().await.ok()?;
    let _: () = redis::cmd("FLUSHDB")
        .query_async(&mut connexion)
        .await
        .ok()?;
    Stockage::connecter(&url, reglages).await.ok()
}

fn mail<'a>(boite: &'a str, eml: &'a [u8]) -> NouveauMail<'a> {
    NouveauMail {
        boite,
        eml,
        expediteur: "alice@exemple.fr",
        sujet: "Bonjour",
    }
}

#[tokio::test]
async fn cycle_complet_d_une_boite() {
    let _verrou = VERROU.lock().await;
    let Some(s) = stockage(Reglages {
        mails_par_boite: 3,
        ..Reglages::default()
    })
    .await
    else {
        eprintln!("TEST_REDIS_URL absent, test ignoré");
        return;
    };

    let mut ids = Vec::new();
    for i in 0..4 {
        let eml = format!("Subject: {i}\r\n\r\ncorps");
        match s.ecrire(mail("toto", eml.as_bytes())).await.unwrap() {
            Ecriture::Ecrit(id) => ids.push(id),
            Ecriture::Plein => panic!("plafond atteint"),
        }
    }

    let liste = s.lister("toto").await.unwrap();
    assert_eq!(liste.len(), 3);
    assert_eq!(liste[0].id, ids[3]);
    assert!(s.lire("toto", &ids[0]).await.unwrap().is_none());
    assert_eq!(s.octets_en_memoire().await.unwrap(), 3 * 19);

    let lu = s.lire("toto", &ids[1]).await.unwrap().unwrap();
    assert_eq!(lu.eml, b"Subject: 1\r\n\r\ncorps");
    assert!(s.lire("autre", &ids[1]).await.unwrap().is_none());

    let apres = s.lister_apres("toto", Some(&ids[2])).await.unwrap();
    assert_eq!(apres.len(), 1);

    assert!(s.supprimer("toto", &ids[1]).await.unwrap());
    assert!(!s.supprimer("toto", &ids[1]).await.unwrap());
    assert_eq!(s.octets_en_memoire().await.unwrap(), 2 * 19);

    let futur = time::OffsetDateTime::now_utc() + time::Duration::hours(2);
    let purge = s.purger_jusqua(futur).await.unwrap();
    assert_eq!(purge.mails, 2);
    assert_eq!(s.octets_en_memoire().await.unwrap(), 0);
    assert!(s.lister("toto").await.unwrap().is_empty());
    assert!(s.lister("inconnue").await.unwrap().is_empty());
}

#[tokio::test]
async fn refuse_au_dela_du_plafond() {
    let _verrou = VERROU.lock().await;
    let Some(s) = stockage(Reglages {
        plafond_octets: 30,
        ..Reglages::default()
    })
    .await
    else {
        return;
    };
    let eml = [b'x'; 20];
    assert!(matches!(
        s.ecrire(mail("plafond", &eml)).await.unwrap(),
        Ecriture::Ecrit(_)
    ));
    assert_eq!(
        s.ecrire(mail("plafond", &eml)).await.unwrap(),
        Ecriture::Plein
    );
    assert!(!s.plein().await.unwrap());
}
