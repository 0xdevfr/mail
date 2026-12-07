pub mod auth;
pub mod boites;
pub mod cles;
pub mod erreur;
pub mod limites;
pub mod mcp;

use std::sync::Arc;

use axum::Router;
use axum::http::{HeaderValue, Method, header};
use axum::routing::{get, post};
use oxlab_core::diffusion::Arrivee;
use oxlab_core::stockage::Stockage;
use sqlx::PgPool;
use tokio::sync::broadcast;
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::auth::{Comptes, Jetons};
use crate::limites::Limites;

pub static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

const OPENAPI: &str = include_str!("../openapi.json");

#[derive(Clone)]
pub struct Etat {
    pub stockage: Stockage,
    pub base: PgPool,
    pub arrivees: broadcast::Sender<Arrivee>,
    pub jetons: Arc<dyn Jetons>,
    pub comptes: Arc<dyn Comptes>,
    pub limites: Arc<Limites>,
    pub proxy_de_confiance: bool,
}

pub fn routeur(etat: Etat, origines: &[String]) -> Router {
    let origines: Vec<HeaderValue> = origines
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origines))
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::HeaderName::from_static("mcp-protocol-version"),
        ])
        .expose_headers([header::RETRY_AFTER, header::CONTENT_DISPOSITION]);

    Router::new()
        .route("/v1/boxes/{nom}/messages", get(boites::lister))
        .route(
            "/v1/boxes/{nom}/messages/{id}",
            get(boites::lire).delete(boites::supprimer),
        )
        .route("/v1/boxes/{nom}/messages/{id}/raw", get(boites::brut))
        .route(
            "/v1/boxes/{nom}/messages/{id}/attachments/{n}",
            get(boites::piece_jointe),
        )
        .route("/v1/boxes/{nom}/wait", get(boites::attendre))
        .route("/v1/boxes/{nom}/stream", get(boites::flux))
        .route("/v1/keys", get(cles::lister).post(cles::creer))
        .route("/v1/keys/{id}", axum::routing::delete(cles::revoquer))
        .route(
            "/mcp",
            post(mcp::point)
                .get(mcp::methode_non_permise)
                .delete(mcp::methode_non_permise),
        )
        .route(
            "/v1/openapi.json",
            get(|| async { ([(header::CONTENT_TYPE, "application/json")], OPENAPI) }),
        )
        .route("/sante", get(|| async { "ok" }))
        .fallback(|| async {
            erreur::ErreurApi::nouvelle(
                axum::http::StatusCode::NOT_FOUND,
                "route_inconnue",
                "Route inconnue.",
            )
        })
        .layer(tower_http::limit::RequestBodyLimitLayer::new(16 * 1024))
        .layer(cors)
        .with_state(etat)
}
