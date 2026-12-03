mod connexions;
mod metriques;
mod session;
mod tls;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use axum::Router;
use axum::extract::State;
use axum::routing::get;
use buvard_core::analyse::EnTete;
use buvard_core::stockage::{Ecriture, NouveauMail, Reglages as ReglagesStockage, Stockage};
use tokio::net::TcpListener;

use crate::connexions::Connexions;
use crate::metriques::Metriques;
use crate::session::{Depot, Depots, Reglages};

struct DepotRedis(Stockage);

impl Depots for DepotRedis {
    async fn plein(&self) -> anyhow::Result<bool> {
        Ok(self.0.plein().await?)
    }

    async fn deposer(&self, boite: &str, eml: &[u8], en_tete: &EnTete) -> anyhow::Result<Depot> {
        let ecriture = self
            .0
            .ecrire(NouveauMail {
                boite,
                eml,
                expediteur: &en_tete.expediteur,
                sujet: &en_tete.sujet,
            })
            .await?;
        Ok(match ecriture {
            Ecriture::Ecrit(_) => Depot::Accepte,
            Ecriture::Plein => Depot::Plein,
        })
    }
}

fn variable(nom: &str) -> Option<String> {
    std::env::var(nom).ok().filter(|v| !v.is_empty())
}

fn nombre<T: std::str::FromStr>(nom: &str, defaut: T) -> anyhow::Result<T> {
    match variable(nom) {
        Some(v) => v
            .parse()
            .map_err(|_| anyhow::anyhow!("{nom} invalide : {v}")),
        None => Ok(defaut),
    }
}

#[derive(Clone)]
struct EtatMetriques {
    metriques: Arc<Metriques>,
    stockage: Stockage,
}

async fn rendre_metriques(State(etat): State<EtatMetriques>) -> String {
    etat.metriques
        .rendre(etat.stockage.octets_en_memoire().await.ok())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let domaine = variable("SMTP_DOMAINE").context("SMTP_DOMAINE manquant")?;
    let nom_hote = variable("SMTP_NOM_HOTE").unwrap_or_else(|| format!("mx.{domaine}"));
    let ecoute: SocketAddr = nombre("SMTP_ECOUTE", "0.0.0.0:2525".parse()?)?;
    let ecoute_metriques: SocketAddr = nombre("METRIQUES_ECOUTE", "0.0.0.0:9025".parse()?)?;
    let redis = variable("REDIS_URL").unwrap_or_else(|| "redis://127.0.0.1:6379".into());
    let reglages_stockage = ReglagesStockage {
        plafond_octets: nombre(
            "PLAFOND_MEMOIRE_OCTETS",
            ReglagesStockage::default().plafond_octets,
        )?,
        ..ReglagesStockage::default()
    };
    let connexions = Connexions::nouvelles(
        nombre("MAX_CONNEXIONS", 200)?,
        nombre("MAX_CONNEXIONS_PAR_IP", 10)?,
    );
    let duree_session = Duration::from_secs(nombre("DUREE_MAX_SESSION_SECONDES", 120)?);
    let delai_commande = Duration::from_secs(nombre("DELAI_COMMANDE_SECONDES", 30)?);

    let tls = match (variable("TLS_CERTIFICAT"), variable("TLS_CLE")) {
        (Some(certificat), Some(cle)) => {
            let resolveur = tls::Resolveur::nouveau(certificat.into(), cle.into())
                .context("chargement du certificat TLS")?;
            resolveur.surveiller();
            Some(tls::accepteur(resolveur))
        }
        _ => {
            tracing::warn!("TLS_CERTIFICAT ou TLS_CLE absent : STARTTLS désactivé");
            None
        }
    };

    let stockage = Stockage::connecter(&redis, reglages_stockage)
        .await
        .context("connexion à Redis")?;
    let metriques = Arc::new(Metriques::default());

    let purge = stockage.clone();
    tokio::spawn(async move {
        let mut intervalle = tokio::time::interval(Duration::from_secs(60));
        loop {
            intervalle.tick().await;
            match purge.purger().await {
                Ok(bilan) if bilan.mails > 0 => {
                    tracing::info!(mails = bilan.mails, octets = bilan.octets, "purge")
                }
                Ok(_) => {}
                Err(erreur) => tracing::error!(%erreur, "purge"),
            }
        }
    });

    let routeur = Router::new()
        .route("/metrics", get(rendre_metriques))
        .route("/sante", get(|| async { "ok" }))
        .with_state(EtatMetriques {
            metriques: Arc::clone(&metriques),
            stockage: stockage.clone(),
        });
    let ecouteur_metriques = TcpListener::bind(ecoute_metriques).await?;
    tokio::spawn(async move {
        if let Err(erreur) = axum::serve(ecouteur_metriques, routeur).await {
            tracing::error!(%erreur, "serveur de métriques");
        }
    });

    let reglages = Arc::new(Reglages {
        domaine: domaine.to_ascii_lowercase(),
        nom_hote,
        delai_commande,
        tls,
    });
    let depots = Arc::new(DepotRedis(stockage));
    let ecouteur = TcpListener::bind(ecoute).await?;
    tracing::info!(%ecoute, domaine = %reglages.domaine, "SMTP en écoute");

    loop {
        let (flux, pair) = match ecouteur.accept().await {
            Ok(c) => c,
            Err(erreur) => {
                tracing::warn!(%erreur, "accept");
                continue;
            }
        };
        let ip = pair.ip();
        let Some(jeton) = connexions.prendre(ip) else {
            metriques.connexion_refusee();
            tokio::spawn(async move {
                use tokio::io::AsyncWriteExt;
                let mut flux = flux;
                let _ = flux.write_all(b"421 4.7.0 Trop de connexions\r\n").await;
                let _ = flux.shutdown().await;
            });
            continue;
        };
        let reglages = Arc::clone(&reglages);
        let depots = Arc::clone(&depots);
        let metriques = Arc::clone(&metriques);
        tokio::spawn(async move {
            let _jeton = jeton;
            metriques.session();
            let bilan = session::servir(
                Box::new(flux),
                ip,
                reglages,
                depots,
                Arc::clone(&metriques),
                duree_session,
            )
            .await;
            tracing::info!(
                ip = %ip,
                helo = %bilan.helo,
                destinataires = ?bilan.destinataires,
                octets = bilan.octets,
                mails = bilan.mails,
                code = bilan.dernier_code,
                tls = bilan.tls,
                "session SMTP"
            );
        });
    }
}
