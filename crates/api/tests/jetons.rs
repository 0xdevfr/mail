use axum::Json;
use axum::routing::get;
use jsonwebtoken::jwk::{Jwk, JwkSet};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use oxlab_api::auth::{Jetons, JetonsKeycloak, ReglagesKeycloak};
use serde_json::json;

const CLE: &[u8] = include_bytes!("cle_rsa_de_test.pem");

async fn serveur_jwks() -> String {
    let cle = EncodingKey::from_rsa_pem(CLE).unwrap();
    let mut jwk = Jwk::from_encoding_key(&cle, Algorithm::RS256).unwrap();
    jwk.common.key_id = Some("k1".into());
    let jeu = JwkSet { keys: vec![jwk] };
    let app = axum::Router::new().route(
        "/realms/jetable/protocol/openid-connect/certs",
        get(move || {
            let jeu = jeu.clone();
            async move { Json(jeu) }
        }),
    );
    let ecouteur = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let adresse = ecouteur.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(ecouteur, app).await.unwrap() });
    format!("http://{adresse}")
}

fn signer(kid: &str, revendications: serde_json::Value) -> String {
    let mut entete = Header::new(Algorithm::RS256);
    entete.kid = Some(kid.into());
    jsonwebtoken::encode(
        &entete,
        &revendications,
        &EncodingKey::from_rsa_pem(CLE).unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn verifie_les_jetons_keycloak() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let url = serveur_jwks().await;
    let emetteur = format!("{url}/realms/jetable");
    let jetons = JetonsKeycloak::nouveaux(
        ReglagesKeycloak {
            url,
            url_interne: None,
            realm: "jetable".into(),
            client_web: "oxlab-web".into(),
            client_api: "oxlab-api".into(),
            secret_api: String::new(),
        },
        reqwest::Client::new(),
    );
    let futur = time::OffsetDateTime::now_utc().unix_timestamp() + 300;

    let valide = signer(
        "k1",
        json!({ "sub": "u1", "azp": "oxlab-web", "iss": emetteur, "exp": futur }),
    );
    assert_eq!(jetons.verifier(&valide).await.as_deref(), Some("u1"));

    let autre_client = signer(
        "k1",
        json!({ "sub": "u1", "azp": "autre", "iss": emetteur, "exp": futur }),
    );
    assert_eq!(jetons.verifier(&autre_client).await, None);

    let autre_realm = signer(
        "k1",
        json!({ "sub": "u1", "azp": "oxlab-web", "iss": "https://x/realms/plbls", "exp": futur }),
    );
    assert_eq!(jetons.verifier(&autre_realm).await, None);

    let expire = signer(
        "k1",
        json!({ "sub": "u1", "azp": "oxlab-web", "iss": emetteur, "exp": 1000 }),
    );
    assert_eq!(jetons.verifier(&expire).await, None);

    let kid_inconnu = signer(
        "k2",
        json!({ "sub": "u1", "azp": "oxlab-web", "iss": emetteur, "exp": futur }),
    );
    assert_eq!(jetons.verifier(&kid_inconnu).await, None);

    let hmac = jsonwebtoken::encode(
        &Header::new(Algorithm::HS256),
        &json!({ "sub": "u1", "azp": "oxlab-web", "iss": emetteur, "exp": futur }),
        &EncodingKey::from_secret(b"secret").unwrap(),
    )
    .unwrap();
    assert_eq!(jetons.verifier(&hmac).await, None);
    assert_eq!(jetons.verifier("pas-un-jeton").await, None);
}

#[tokio::test]
async fn lit_les_cles_par_l_adresse_interne() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let interne = serveur_jwks().await;
    let publique = "https://auth.exemple.invalid".to_string();
    let emetteur = format!("{publique}/realms/jetable");
    let jetons = JetonsKeycloak::nouveaux(
        ReglagesKeycloak {
            url: publique,
            url_interne: Some(format!("{interne}/")),
            realm: "jetable".into(),
            client_web: "oxlab-web".into(),
            client_api: "oxlab-api".into(),
            secret_api: String::new(),
        },
        reqwest::Client::new(),
    );
    let futur = time::OffsetDateTime::now_utc().unix_timestamp() + 300;

    let valide = signer(
        "k1",
        json!({ "sub": "u1", "azp": "oxlab-web", "iss": emetteur, "exp": futur }),
    );
    assert_eq!(jetons.verifier(&valide).await.as_deref(), Some("u1"));

    let emetteur_interne = signer(
        "k1",
        json!({ "sub": "u1", "azp": "oxlab-web", "iss": format!("{interne}/realms/jetable"), "exp": futur }),
    );
    assert_eq!(jetons.verifier(&emetteur_interne).await, None);
}
