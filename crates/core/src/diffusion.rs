use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::broadcast;

#[derive(Debug, Clone)]
pub struct Arrivee {
    pub boite: String,
    pub id: String,
}

pub fn demarrer(url: String) -> broadcast::Sender<Arrivee> {
    let (emetteur, _) = broadcast::channel(1024);
    let copie = emetteur.clone();
    tokio::spawn(async move {
        loop {
            if let Err(erreur) = ecouter(&url, &copie).await {
                tracing::warn!(%erreur, "abonnement redis interrompu");
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    emetteur
}

async fn ecouter(url: &str, emetteur: &broadcast::Sender<Arrivee>) -> redis::RedisResult<()> {
    let client = redis::Client::open(url)?;
    let mut abonnement = client.get_async_pubsub().await?;
    abonnement.psubscribe("box:*").await?;
    let mut flux = abonnement.on_message();
    while let Some(message) = flux.next().await {
        let Some(boite) = message.get_channel_name().strip_prefix("box:") else {
            continue;
        };
        let id: String = message.get_payload()?;
        let _ = emetteur.send(Arrivee {
            boite: boite.to_string(),
            id,
        });
    }
    Ok(())
}
