use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use tokio_rustls::TlsAcceptor;

pub struct Resolveur {
    certificat: PathBuf,
    cle: PathBuf,
    actuel: RwLock<(Option<SystemTime>, Option<Arc<CertifiedKey>>)>,
}

impl fmt::Debug for Resolveur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resolveur")
            .field("certificat", &self.certificat)
            .finish()
    }
}

fn charger(certificat: &PathBuf, cle: &PathBuf) -> anyhow::Result<CertifiedKey> {
    let chaine = CertificateDer::pem_file_iter(certificat)?.collect::<Result<Vec<_>, _>>()?;
    let privee = PrivateKeyDer::from_pem_file(cle)?;
    let signataire = rustls::crypto::ring::sign::any_supported_type(&privee)?;
    Ok(CertifiedKey::new(chaine, signataire))
}

impl Resolveur {
    pub fn nouveau(certificat: PathBuf, cle: PathBuf) -> anyhow::Result<Arc<Self>> {
        let resolveur = Arc::new(Self {
            certificat,
            cle,
            actuel: RwLock::new((None, None)),
        });
        resolveur.recharger()?;
        Ok(resolveur)
    }

    fn recharger(&self) -> anyhow::Result<bool> {
        let date = std::fs::metadata(&self.certificat)?.modified()?;
        if self
            .actuel
            .read()
            .map(|a| a.0 == Some(date))
            .unwrap_or(false)
        {
            return Ok(false);
        }
        let cle = charger(&self.certificat, &self.cle)?;
        if let Ok(mut actuel) = self.actuel.write() {
            *actuel = (Some(date), Some(Arc::new(cle)));
        }
        Ok(true)
    }

    pub fn surveiller(self: &Arc<Self>) {
        let resolveur = Arc::clone(self);
        tokio::spawn(async move {
            let mut intervalle = tokio::time::interval(Duration::from_secs(60));
            loop {
                intervalle.tick().await;
                match resolveur.recharger() {
                    Ok(true) => tracing::info!("certificat TLS rechargé"),
                    Ok(false) => {}
                    Err(erreur) => tracing::warn!(%erreur, "rechargement du certificat TLS"),
                }
            }
        });
    }
}

impl ResolvesServerCert for Resolveur {
    fn resolve(&self, _client: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.actuel.read().ok().and_then(|a| a.1.clone())
    }
}

pub fn accepteur(resolveur: Arc<Resolveur>) -> TlsAcceptor {
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("versions TLS")
    .with_no_client_auth()
    .with_cert_resolver(resolveur);
    TlsAcceptor::from(Arc::new(config))
}
