use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use buvard_api::auth::{Avenir, Comptes, Jetons};
use buvard_api::limites::{Limites, ReglagesLimites};
use buvard_api::{Etat, MIGRATIONS, routeur};
use buvard_core::stockage::{Ecriture, NouveauMail, Reglages, Stockage};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

struct JetonsFactices;

impl Jetons for JetonsFactices {
    fn verifier<'a>(&'a self, jeton: &'a str) -> Avenir<'a, Option<String>> {
        Box::pin(async move { jeton.strip_prefix("session-").map(str::to_string) })
    }
}

struct ComptesFactices(AtomicBool);

impl Comptes for ComptesFactices {
    fn actif<'a>(&'a self, _sub: &'a str) -> Avenir<'a, anyhow::Result<bool>> {
        Box::pin(async move { Ok(self.0.load(Ordering::Relaxed)) })
    }
}

static VERROU: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Banc {
    app: axum::Router,
    stockage: Stockage,
    comptes: Arc<ComptesFactices>,
}

async fn banc(limite_par_cle: u32) -> Option<Banc> {
    let redis = std::env::var("TEST_REDIS_URL").ok()?;
    let postgres = std::env::var("TEST_DATABASE_URL").ok()?;
    let client = redis::Client::open(redis.as_str()).ok()?;
    let mut connexion = client.get_multiplexed_async_connection().await.ok()?;
    let _: () = redis::cmd("FLUSHDB")
        .query_async(&mut connexion)
        .await
        .ok()?;
    let base = sqlx::PgPool::connect(&postgres).await.ok()?;
    sqlx::query("DROP TABLE IF EXISTS api_keys, _sqlx_migrations")
        .execute(&base)
        .await
        .ok()?;
    MIGRATIONS.run(&base).await.ok()?;
    let stockage = Stockage::connecter(&redis, Reglages::default())
        .await
        .ok()?;
    let comptes = Arc::new(ComptesFactices(AtomicBool::new(true)));
    let etat = Etat {
        limites: Arc::new(Limites::nouvelles(
            stockage.connexion(),
            ReglagesLimites {
                par_cle: limite_par_cle,
                par_ip: 1000,
                fenetre_secondes: 60,
                flux_par_compte: 2,
            },
        )),
        stockage: stockage.clone(),
        base,
        arrivees: buvard_core::diffusion::demarrer(redis),
        jetons: Arc::new(JetonsFactices),
        comptes: Arc::clone(&comptes) as Arc<dyn Comptes>,
        proxy_de_confiance: true,
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    Some(Banc {
        app: routeur(etat, &["https://in.exemple.fr".into()]),
        stockage,
        comptes,
    })
}

async fn appel(
    app: &axum::Router,
    methode: &str,
    chemin: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Value, axum::http::HeaderMap) {
    let mut requete = Request::builder().method(methode).uri(chemin);
    if let Some(jeton) = jeton {
        requete = requete.header(header::AUTHORIZATION, format!("Bearer {jeton}"));
    }
    let requete = match corps {
        Some(c) => requete
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(c.to_string())),
        None => requete.body(Body::empty()),
    }
    .unwrap();
    let reponse = app.clone().oneshot(requete).await.unwrap();
    let statut = reponse.status();
    let entetes = reponse.headers().clone();
    let octets = reponse.into_body().collect().await.unwrap().to_bytes();
    let valeur = serde_json::from_slice(&octets)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&octets).into_owned()));
    (statut, valeur, entetes)
}

async fn deposer(stockage: &Stockage, boite: &str, eml: &str) -> String {
    let en_tete = buvard_core::analyse::en_tete(eml.as_bytes());
    match stockage
        .ecrire(NouveauMail {
            boite,
            eml: eml.as_bytes(),
            expediteur: &en_tete.expediteur,
            sujet: &en_tete.sujet,
        })
        .await
        .unwrap()
    {
        Ecriture::Ecrit(id) => id,
        Ecriture::Plein => panic!("plein"),
    }
}

const MAIL: &str = "From: Alice <alice@exemple.fr>\r\nSubject: Code\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/html\r\n\r\n<p>123456</p><script>alert(1)</script>\r\n--b\r\nContent-Type: text/plain\r\nContent-Disposition: attachment; filename=\"note.txt\"\r\n\r\nnote\r\n--b--\r\n";

#[tokio::test]
async fn lecture_des_boites() {
    let _verrou = VERROU.lock().await;
    let Some(b) = banc(1000).await else {
        eprintln!("TEST_REDIS_URL ou TEST_DATABASE_URL absent, test ignoré");
        return;
    };
    let s = Some("session-u1");

    let (statut, corps, _) = appel(&b.app, "GET", "/v1/boxes/toto/messages", None, None).await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "non_authentifie");

    let (statut, corps, _) = appel(&b.app, "GET", "/v1/boxes/jamais-vue/messages", s, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(corps, json!([]));

    let (statut, corps, _) = appel(&b.app, "GET", "/v1/boxes/a%20b/messages", s, None).await;
    assert_eq!(statut, StatusCode::BAD_REQUEST);
    assert_eq!(corps["code"], "boite_invalide");

    let id = deposer(&b.stockage, "toto", MAIL).await;
    let (statut, corps, _) = appel(&b.app, "GET", "/v1/boxes/Toto+x/messages", s, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(corps[0]["id"], id.as_str());
    assert_eq!(corps[0]["sujet"], "Code");
    assert_eq!(corps[0]["expediteur"], "Alice <alice@exemple.fr>");

    let chemin = format!("/v1/boxes/toto/messages/{id}");
    let (statut, corps, _) = appel(&b.app, "GET", &chemin, s, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert!(corps["html"].as_str().unwrap().contains("123456"));
    assert_eq!(corps["pieces_jointes"][0]["nom"], "note.txt");

    let (statut, _, _) = appel(
        &b.app,
        "GET",
        &format!("/v1/boxes/autre/messages/{id}"),
        s,
        None,
    )
    .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);

    let (statut, corps, entetes) = appel(&b.app, "GET", &format!("{chemin}/raw"), s, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(entetes[header::CONTENT_TYPE], "message/rfc822");
    assert!(corps.as_str().unwrap().starts_with("From: Alice"));

    let (statut, corps, entetes) =
        appel(&b.app, "GET", &format!("{chemin}/attachments/0"), s, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(corps, Value::String("note".into()));
    assert!(
        entetes[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .contains("note.txt")
    );
    assert_eq!(entetes[header::X_CONTENT_TYPE_OPTIONS], "nosniff");

    let (statut, _, _) = appel(&b.app, "GET", &format!("{chemin}/attachments/1"), s, None).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);

    let (statut, _, _) = appel(&b.app, "DELETE", &chemin, s, None).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);
    let (statut, _, _) = appel(&b.app, "DELETE", &chemin, s, None).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);

    let (statut, _, _) = appel(&b.app, "GET", "/v1/boxes", s, None).await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn attente_et_long_polling() {
    let _verrou = VERROU.lock().await;
    let Some(b) = banc(1000).await else { return };
    let s = Some("session-u1");

    let (statut, _, _) = appel(&b.app, "GET", "/v1/boxes/attente/wait?timeout=1", s, None).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);

    let app = b.app.clone();
    let attente = tokio::spawn(async move {
        appel(&app, "GET", "/v1/boxes/attente/wait?timeout=10", s, None).await
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    deposer(&b.stockage, "autre", MAIL).await;
    let id = deposer(&b.stockage, "attente", MAIL).await;
    let (statut, corps, _) = attente.await.unwrap();
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(corps.as_array().unwrap().len(), 1);
    assert_eq!(corps[0]["id"], id.as_str());

    let id2 = deposer(&b.stockage, "attente", MAIL).await;
    let (statut, corps, _) = appel(
        &b.app,
        "GET",
        &format!("/v1/boxes/attente/wait?timeout=1&after={id}"),
        s,
        None,
    )
    .await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(corps[0]["id"], id2.as_str());
}

#[tokio::test]
async fn cycle_de_vie_des_cles() {
    let _verrou = VERROU.lock().await;
    let Some(b) = banc(1000).await else { return };
    let s = Some("session-u1");

    let (statut, corps, _) = appel(
        &b.app,
        "POST",
        "/v1/keys",
        s,
        Some(json!({ "nom": "  CI  " })),
    )
    .await;
    assert_eq!(statut, StatusCode::CREATED);
    let secret = corps["secret"].as_str().unwrap().to_string();
    let id = corps["id"].as_str().unwrap().to_string();
    assert!(secret.starts_with("bvd_"));
    assert_eq!(corps["nom"], "CI");
    assert_eq!(corps["prefixe"], &secret[..8]);

    let (statut, corps, _) = appel(&b.app, "GET", "/v1/keys", s, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert_eq!(corps.as_array().unwrap().len(), 1);
    assert!(corps[0].get("secret").is_none());

    let (statut, _, _) = appel(&b.app, "GET", "/v1/keys", Some("session-u2"), None).await;
    assert_eq!(statut, StatusCode::OK);

    let (statut, _, _) = appel(
        &b.app,
        "GET",
        "/v1/boxes/toto/messages",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(statut, StatusCode::OK);

    let (statut, corps, _) = appel(
        &b.app,
        "POST",
        "/v1/keys",
        Some(&secret),
        Some(json!({ "nom": "x" })),
    )
    .await;
    assert_eq!(statut, StatusCode::FORBIDDEN);
    assert_eq!(corps["code"], "session_requise");
    let (statut, _, _) = appel(&b.app, "GET", "/v1/keys", Some(&secret), None).await;
    assert_eq!(statut, StatusCode::FORBIDDEN);

    b.comptes.0.store(false, Ordering::Relaxed);
    let (statut, corps, _) = appel(
        &b.app,
        "GET",
        "/v1/boxes/toto/messages",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "compte_desactive");
    b.comptes.0.store(true, Ordering::Relaxed);

    let (statut, _, _) = appel(
        &b.app,
        "DELETE",
        &format!("/v1/keys/{id}"),
        Some("session-u2"),
        None,
    )
    .await;
    assert_eq!(statut, StatusCode::NOT_FOUND);
    let (statut, _, _) = appel(&b.app, "DELETE", &format!("/v1/keys/{id}"), s, None).await;
    assert_eq!(statut, StatusCode::NO_CONTENT);

    let (statut, corps, _) = appel(
        &b.app,
        "GET",
        "/v1/boxes/toto/messages",
        Some(&secret),
        None,
    )
    .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);
    assert_eq!(corps["code"], "cle_invalide");

    let (statut, _, _) = appel(
        &b.app,
        "GET",
        "/v1/boxes/toto/messages",
        Some("bvd_inconnue"),
        None,
    )
    .await;
    assert_eq!(statut, StatusCode::UNAUTHORIZED);

    let (statut, corps, _) = appel(&b.app, "POST", "/v1/keys", s, Some(json!({ "nom": "" }))).await;
    assert_eq!(statut, StatusCode::BAD_REQUEST);
    assert_eq!(corps["code"], "nom_invalide");
}

#[tokio::test]
async fn limite_de_debit() {
    let _verrou = VERROU.lock().await;
    let Some(b) = banc(3).await else { return };
    let s = Some("session-u1");
    for _ in 0..3 {
        let (statut, _, _) = appel(&b.app, "GET", "/v1/boxes/toto/messages", s, None).await;
        assert_eq!(statut, StatusCode::OK);
    }
    let (statut, corps, entetes) = appel(&b.app, "GET", "/v1/boxes/toto/messages", s, None).await;
    assert_eq!(statut, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(corps["code"], "trop_de_requetes");
    assert!(entetes.contains_key(header::RETRY_AFTER));
    let (statut, _, _) = appel(
        &b.app,
        "GET",
        "/v1/boxes/toto/messages",
        Some("session-u2"),
        None,
    )
    .await;
    assert_eq!(statut, StatusCode::OK);
}

#[tokio::test]
async fn openapi_et_sante_publics() {
    let _verrou = VERROU.lock().await;
    let Some(b) = banc(1000).await else { return };
    let (statut, corps, _) = appel(&b.app, "GET", "/v1/openapi.json", None, None).await;
    assert_eq!(statut, StatusCode::OK);
    assert!(corps.is_object());
    let (statut, _, _) = appel(&b.app, "GET", "/sante", None, None).await;
    assert_eq!(statut, StatusCode::OK);
}
