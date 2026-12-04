use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use oxlab_api::auth::{Comptes, ComptesKeycloak, DureesComptes, ReglagesKeycloak};
use serde_json::json;

const SUB: &str = "754dae56-24e8-423e-83aa-584c31209797";

struct Faux {
    url: String,
    emis: Arc<AtomicUsize>,
    lectures: Arc<AtomicUsize>,
    en_panne: Arc<AtomicBool>,
}

async fn serveur(jetons_refuses: usize) -> Faux {
    let emis = Arc::new(AtomicUsize::new(0));
    let lectures = Arc::new(AtomicUsize::new(0));
    let en_panne = Arc::new(AtomicBool::new(false));
    let compteur = emis.clone();
    let lus = lectures.clone();
    let panne = en_panne.clone();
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
                lus.fetch_add(1, Ordering::SeqCst);
                if panne.load(Ordering::SeqCst) {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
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
    Faux {
        url: format!("http://{adresse}"),
        emis,
        lectures,
        en_panne,
    }
}

fn comptes(url_interne: String, fraicheur: Duration) -> ComptesKeycloak {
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
    .avec_durees(DureesComptes {
        fraicheur,
        secours: Duration::from_secs(3600),
        pause_apres_echec: Duration::from_secs(30),
    })
}

#[tokio::test]
async fn redemande_un_jeton_apres_un_401() {
    let faux = serveur(1).await;
    let comptes = comptes(faux.url, Duration::from_secs(300));
    assert!(comptes.actif(SUB).await.unwrap());
    assert_eq!(faux.emis.load(Ordering::SeqCst), 2);
    assert!(comptes.actif(SUB).await.unwrap());
    assert_eq!(faux.lectures.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn suspend_les_appels_apres_un_401_persistant() {
    let faux = serveur(usize::MAX).await;
    let comptes = comptes(faux.url, Duration::from_secs(300));
    let erreur = comptes.actif(SUB).await.unwrap_err().to_string();
    assert!(erreur.contains("401"), "{erreur}");
    assert!(
        erreur.contains("https://auth.exemple/realms/jetable"),
        "{erreur}"
    );
    assert_eq!(faux.lectures.load(Ordering::SeqCst), 2);
    for _ in 0..5 {
        assert!(comptes.actif(SUB).await.is_err());
    }
    assert_eq!(faux.lectures.load(Ordering::SeqCst), 2);
    assert_eq!(faux.emis.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn garde_le_dernier_etat_connu_si_keycloak_tombe() {
    let faux = serveur(0).await;
    let comptes = comptes(faux.url, Duration::ZERO);
    assert!(comptes.actif(SUB).await.unwrap());
    faux.en_panne.store(true, Ordering::SeqCst);
    assert!(comptes.actif(SUB).await.unwrap());
    assert!(comptes.actif(SUB).await.unwrap());
    assert_eq!(faux.lectures.load(Ordering::SeqCst), 2);
}
