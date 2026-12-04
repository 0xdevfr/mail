use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Context;
use oxlab_api::auth::{ComptesKeycloak, JetonsKeycloak, ReglagesKeycloak};
use oxlab_api::limites::{Limites, ReglagesLimites};
use oxlab_api::{Etat, MIGRATIONS, routeur};
use oxlab_core::stockage::{Reglages, Stockage};
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;

fn variable(nom: &str) -> Option<String> {
    std::env::var(nom).ok().filter(|v| !v.is_empty())
}

fn requise(nom: &str) -> anyhow::Result<String> {
    variable(nom).with_context(|| format!("{nom} manquant"))
}

fn nombre<T: std::str::FromStr>(nom: &str, defaut: T) -> anyhow::Result<T> {
    match variable(nom) {
        Some(v) => v
            .parse()
            .map_err(|_| anyhow::anyhow!("{nom} invalide : {v}")),
        None => Ok(defaut),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=warn".into()),
        )
        .init();
    let _ = rustls::crypto::ring::default_provider().install_default();

    let ecoute: SocketAddr = nombre("ECOUTE", "0.0.0.0:8080".parse()?)?;
    let redis = variable("REDIS_URL").unwrap_or_else(|| "redis://127.0.0.1:6379".into());
    let keycloak = ReglagesKeycloak {
        url: requise("KEYCLOAK_URL")?,
        url_interne: variable("KEYCLOAK_URL_INTERNE"),
        realm: variable("KEYCLOAK_REALM").unwrap_or_else(|| "jetable".into()),
        client_web: variable("KEYCLOAK_CLIENT_WEB").unwrap_or_else(|| "oxlab-web".into()),
        client_api: variable("KEYCLOAK_CLIENT_API").unwrap_or_else(|| "oxlab-api".into()),
        secret_api: requise("KEYCLOAK_SECRET_API")?,
    };
    let origines: Vec<String> = variable("ORIGINES_AUTORISEES")
        .unwrap_or_default()
        .split(',')
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty())
        .collect();
    let reglages_limites = ReglagesLimites {
        par_cle: nombre("LIMITE_PAR_CLE", 120)?,
        par_ip: nombre("LIMITE_PAR_IP", 300)?,
        fenetre_secondes: nombre("FENETRE_LIMITE_SECONDES", 60)?,
        flux_par_compte: nombre("FLUX_MAX_PAR_COMPTE", 5)?,
    };

    let base = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .connect(&requise("DATABASE_URL")?)
        .await
        .context("connexion à Postgres")?;
    MIGRATIONS.run(&base).await.context("migrations")?;

    let stockage = Stockage::connecter(&redis, Reglages::default())
        .await
        .context("connexion à Redis")?;
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()?;

    let etat = Etat {
        limites: Arc::new(Limites::nouvelles(stockage.connexion(), reglages_limites)),
        stockage,
        base,
        arrivees: oxlab_core::diffusion::demarrer(redis),
        jetons: Arc::new(JetonsKeycloak::nouveaux(keycloak.clone(), http.clone())),
        comptes: Arc::new(ComptesKeycloak::nouveaux(keycloak, http)),
        proxy_de_confiance: nombre("PROXY_DE_CONFIANCE", true)?,
    };

    let application = routeur(etat, &origines).layer(TraceLayer::new_for_http());
    let ecouteur = TcpListener::bind(ecoute).await?;
    tracing::info!(%ecoute, "API en écoute");
    axum::serve(
        ecouteur,
        application.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;
    Ok(())
}
