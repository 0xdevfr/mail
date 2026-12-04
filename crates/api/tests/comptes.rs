use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use oxlab_api::auth::{Comptes, ComptesKeycloak, ReglagesKeycloak};
use serde_json::json;

const SUB: &str = "754dae56-24e8-423e-83aa-584c31209797";

async fn serveur(jetons_refuses: usize) -> (String, Arc<AtomicUsize>) {
    let emis = Arc::new(AtomicUsize::new(0));
    let compteur = emis.clone();
    let app = axum::Router::new()
        .route(
            "/realms/jetable/protocol/openid-connect/token",
            post(move || {
                let n = compteur.fetch_add(1, Ordering::SeqCst);
                async move { Json(json!({ "access_token": format!("j{n}"), "expires_in": 300 })) }
            }),
        )
        .route(
            "/admin/realms/jetable/users/{sub}",
            get(move |entetes: HeaderMap| async move {
                let jeton = entetes
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.strip_prefix("Bearer j"))
                    .and_then(|v| v.parse::<usize>().ok());
                match jeton {
                    Some(n) if n >= jetons_refuses => {
                        Json(json!({ "enabled": true })).into_response()
                    }
                    _ => StatusCode::UNAUTHORIZED.into_response(),
                }
            }),
        );
    let ecouteur = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let adresse = ecouteur.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(ecouteur, app).await.unwrap() });
    (format!("http://{adresse}"), emis)
}

fn comptes(url_interne: String) -> ComptesKeycloak {
    let _ = rustls::crypto::ring::default_provider().install_default();
    ComptesKeycloak::nouveaux(
        ReglagesKeycloak {
            url: "https://auth.exemple".into(),
            url_interne: Some(url_interne),
            realm: "jetable".into(),
            client_web: "oxlab-web".into(),
            client_api: "oxlab-api".into(),
            secret_api: "secret".into(),
        },
        reqwest::Client::new(),
    )
}

#[tokio::test]
async fn redemande_un_jeton_apres_un_401() {
    let (url, emis) = serveur(1).await;
    let comptes = comptes(url);
    assert!(comptes.actif(SUB).await.unwrap());
    assert_eq!(emis.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn signale_un_401_persistant_avec_l_emetteur() {
    let (url, emis) = serveur(usize::MAX).await;
    let comptes = comptes(url);
    let erreur = comptes.actif(SUB).await.unwrap_err().to_string();
    assert!(erreur.contains("401"), "{erreur}");
    assert!(
        erreur.contains("https://auth.exemple/realms/jetable"),
        "{erreur}"
    );
    assert_eq!(emis.load(Ordering::SeqCst), 2);
    let _ = comptes.actif(SUB).await;
    assert_eq!(emis.load(Ordering::SeqCst), 4);
}
