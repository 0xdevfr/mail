use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::header;
use axum::http::request::Parts;
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::Etat;
use crate::erreur::ErreurApi;

pub type Avenir<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait Jetons: Send + Sync {
    fn verifier<'a>(&'a self, jeton: &'a str) -> Avenir<'a, Option<String>>;
}

pub trait Comptes: Send + Sync {
    fn actif<'a>(&'a self, sub: &'a str) -> Avenir<'a, anyhow::Result<bool>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origine {
    Session,
    Cle(Uuid),
}

#[derive(Debug, Clone)]
pub struct Appelant {
    pub sub: String,
    pub origine: Origine,
}

impl Appelant {
    pub fn cle_limite(&self) -> String {
        match &self.origine {
            Origine::Session => format!("sub:{}", self.sub),
            Origine::Cle(id) => format!("cle:{id}"),
        }
    }
}

pub fn hacher(cle: &str) -> Vec<u8> {
    Sha256::digest(cle.as_bytes()).to_vec()
}

pub fn ip_client(parts: &Parts, proxy_de_confiance: bool) -> String {
    if proxy_de_confiance
        && let Some(ip) = parts
            .headers
            .get("x-real-ip")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|v| !v.is_empty())
    {
        return ip.to_string();
    }
    parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip().to_string())
        .unwrap_or_else(|| "inconnue".into())
}

impl FromRequestParts<Etat> for Appelant {
    type Rejection = ErreurApi;

    async fn from_request_parts(parts: &mut Parts, etat: &Etat) -> Result<Self, Self::Rejection> {
        etat.limites
            .par_ip(&ip_client(parts, etat.proxy_de_confiance))
            .await?;
        let jeton = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .ok_or_else(|| {
                ErreurApi::non_authentifie(
                    "non_authentifie",
                    "En-tête « Authorization: Bearer » manquant.",
                )
            })?;
        let appelant = if jeton.starts_with(crate::cles::PREFIXE) {
            authentifier_cle(etat, jeton).await?
        } else {
            let sub = etat.jetons.verifier(jeton).await.ok_or_else(|| {
                ErreurApi::non_authentifie("jeton_invalide", "Jeton de session invalide ou expiré.")
            })?;
            Appelant {
                sub,
                origine: Origine::Session,
            }
        };
        etat.limites.par_appelant(&appelant.cle_limite()).await?;
        Ok(appelant)
    }
}

async fn authentifier_cle(etat: &Etat, cle: &str) -> Result<Appelant, ErreurApi> {
    let ligne: Option<(Uuid, String)> =
        sqlx::query_as("SELECT id, sub FROM api_keys WHERE hash = $1 AND revoked_at IS NULL")
            .bind(hacher(cle))
            .fetch_optional(&etat.base)
            .await?;
    let Some((id, sub)) = ligne else {
        return Err(ErreurApi::non_authentifie(
            "cle_invalide",
            "Clé API invalide ou révoquée.",
        ));
    };
    match etat.comptes.actif(&sub).await {
        Ok(true) => {}
        Ok(false) => {
            return Err(ErreurApi::non_authentifie(
                "compte_desactive",
                "Le compte propriétaire de cette clé est désactivé.",
            ));
        }
        Err(erreur) => {
            tracing::error!(%erreur, "vérification du compte dans Keycloak");
            return Err(ErreurApi::nouvelle(
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "service_indisponible",
                "Vérification du compte impossible, réessayez plus tard.",
            ));
        }
    }
    let base = etat.base.clone();
    tokio::spawn(async move {
        let _ = sqlx::query(
            "UPDATE api_keys SET last_used_at = now() WHERE id = $1 AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')",
        )
        .bind(id)
        .execute(&base)
        .await;
    });
    Ok(Appelant {
        sub,
        origine: Origine::Cle(id),
    })
}

#[derive(Clone)]
pub struct ReglagesKeycloak {
    pub url: String,
    pub url_interne: Option<String>,
    pub realm: String,
    pub client_web: String,
    pub client_api: String,
    pub secret_api: String,
}

impl ReglagesKeycloak {
    pub fn emetteur(&self) -> String {
        format!("{}/realms/{}", self.url.trim_end_matches('/'), self.realm)
    }

    fn base_interne(&self) -> &str {
        self.url_interne
            .as_deref()
            .unwrap_or(&self.url)
            .trim_end_matches('/')
    }

    pub fn realm_interne(&self) -> String {
        format!("{}/realms/{}", self.base_interne(), self.realm)
    }

    pub fn admin_interne(&self) -> String {
        format!("{}/admin/realms/{}", self.base_interne(), self.realm)
    }
}

pub struct JetonsKeycloak {
    reglages: ReglagesKeycloak,
    http: reqwest::Client,
    cles: RwLock<(Option<Instant>, HashMap<String, DecodingKey>)>,
}

#[derive(Deserialize)]
struct Revendications {
    sub: String,
    azp: Option<String>,
}

impl JetonsKeycloak {
    pub fn nouveaux(reglages: ReglagesKeycloak, http: reqwest::Client) -> Self {
        Self {
            reglages,
            http,
            cles: RwLock::new((None, HashMap::new())),
        }
    }

    async fn cle(&self, kid: &str) -> Option<DecodingKey> {
        {
            let cles = self.cles.read().await;
            if let Some(cle) = cles.1.get(kid) {
                return Some(cle.clone());
            }
            if cles
                .0
                .is_some_and(|d| d.elapsed() < Duration::from_secs(30))
            {
                return None;
            }
        }
        let mut cles = self.cles.write().await;
        cles.0 = Some(Instant::now());
        let url = format!(
            "{}/protocol/openid-connect/certs",
            self.reglages.realm_interne()
        );
        let reponse = match self.http.get(&url).send().await {
            Ok(r) => r,
            Err(erreur) => {
                tracing::warn!(%erreur, %url, "lecture des clés JWKS impossible");
                return None;
            }
        };
        let statut = reponse.status();
        if !statut.is_success() {
            tracing::warn!(statut = statut.as_u16(), %url, "lecture des clés JWKS refusée");
            return None;
        }
        let jeu: JwkSet = match reponse.json().await {
            Ok(jeu) => jeu,
            Err(erreur) => {
                tracing::warn!(%erreur, %url, "réponse JWKS illisible");
                return None;
            }
        };
        cles.1 = jeu
            .keys
            .iter()
            .filter_map(|jwk| Some((jwk.common.key_id.clone()?, DecodingKey::from_jwk(jwk).ok()?)))
            .collect();
        let cle = cles.1.get(kid).cloned();
        if cle.is_none() {
            tracing::info!(kid, "clé de signature inconnue de Keycloak");
        }
        cle
    }
}

impl Jetons for JetonsKeycloak {
    fn verifier<'a>(&'a self, jeton: &'a str) -> Avenir<'a, Option<String>> {
        Box::pin(async move {
            let entete = jsonwebtoken::decode_header(jeton).ok()?;
            if entete.alg != Algorithm::RS256 {
                tracing::info!(alg = ?entete.alg, "jeton refusé : algorithme");
                return None;
            }
            let Some(kid) = entete.kid else {
                tracing::info!("jeton refusé : kid absent");
                return None;
            };
            let cle = self.cle(&kid).await?;
            let mut validation = Validation::new(Algorithm::RS256);
            validation.set_issuer(&[self.reglages.emetteur()]);
            validation.validate_aud = false;
            let donnees = match jsonwebtoken::decode::<Revendications>(jeton, &cle, &validation) {
                Ok(donnees) => donnees,
                Err(erreur) => {
                    tracing::info!(raison = ?erreur.kind(), attendu = %self.reglages.emetteur(), "jeton refusé");
                    return None;
                }
            };
            if donnees.claims.azp.as_deref() != Some(self.reglages.client_web.as_str()) {
                tracing::info!(azp = ?donnees.claims.azp, "jeton refusé : client");
                return None;
            }
            Some(donnees.claims.sub)
        })
    }
}

pub struct ComptesKeycloak {
    reglages: ReglagesKeycloak,
    http: reqwest::Client,
    jeton: tokio::sync::Mutex<Option<(String, Instant)>>,
    cache: Mutex<HashMap<String, (bool, Instant)>>,
    panne: Mutex<Option<Instant>>,
    durees: DureesComptes,
}

#[derive(Clone, Copy)]
pub struct DureesComptes {
    pub fraicheur: Duration,
    pub secours: Duration,
    pub pause_apres_echec: Duration,
}

impl Default for DureesComptes {
    fn default() -> Self {
        Self {
            fraicheur: Duration::from_secs(300),
            secours: Duration::from_secs(3600),
            pause_apres_echec: Duration::from_secs(30),
        }
    }
}

#[derive(Deserialize)]
struct ReponseJeton {
    access_token: String,
    expires_in: u64,
}

#[derive(Deserialize)]
struct Utilisateur {
    enabled: bool,
}

impl ComptesKeycloak {
    pub fn nouveaux(reglages: ReglagesKeycloak, http: reqwest::Client) -> Self {
        Self {
            reglages,
            http,
            jeton: tokio::sync::Mutex::new(None),
            cache: Mutex::new(HashMap::new()),
            panne: Mutex::new(None),
            durees: DureesComptes::default(),
        }
    }

    pub fn avec_durees(mut self, durees: DureesComptes) -> Self {
        self.durees = durees;
        self
    }

    fn en_cache(&self, sub: &str, age_max: Duration) -> Option<bool> {
        let cache = self.cache.lock().ok()?;
        let (actif, date) = cache.get(sub)?;
        (date.elapsed() < age_max).then_some(*actif)
    }

    async fn jeton_service(&self) -> anyhow::Result<String> {
        let mut jeton = self.jeton.lock().await;
        if let Some((valeur, expiration)) = jeton.as_ref()
            && Instant::now() < *expiration
        {
            return Ok(valeur.clone());
        }
        let reponse: ReponseJeton = self
            .http
            .post(format!(
                "{}/protocol/openid-connect/token",
                self.reglages.realm_interne()
            ))
            .form(&[
                ("grant_type", "client_credentials"),
                ("client_id", self.reglages.client_api.as_str()),
                ("client_secret", self.reglages.secret_api.as_str()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let expiration =
            Instant::now() + Duration::from_secs(reponse.expires_in.saturating_sub(30).max(5));
        *jeton = Some((reponse.access_token.clone(), expiration));
        Ok(reponse.access_token)
    }

    async fn oublier_jeton(&self, refuse: &str) {
        let mut jeton = self.jeton.lock().await;
        if jeton.as_ref().is_some_and(|(valeur, _)| valeur == refuse) {
            *jeton = None;
        }
    }
}

fn emetteur_du_jeton(jeton: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Emetteur {
        iss: String,
    }
    jsonwebtoken::dangerous::insecure_decode_claims::<Emetteur>(jeton)
        .ok()
        .map(|e| e.iss)
}

impl ComptesKeycloak {
    async fn interroger(&self, sub: &str) -> anyhow::Result<bool> {
        let url = format!("{}/users/{sub}", self.reglages.admin_interne());
        let mut jeton = self.jeton_service().await?;
        let mut reponse = self.http.get(&url).bearer_auth(&jeton).send().await?;
        if reponse.status() == reqwest::StatusCode::UNAUTHORIZED {
            self.oublier_jeton(&jeton).await;
            jeton = self.jeton_service().await?;
            reponse = self.http.get(&url).bearer_auth(&jeton).send().await?;
        }
        match reponse.status() {
            reqwest::StatusCode::NOT_FOUND => Ok(false),
            reqwest::StatusCode::UNAUTHORIZED => {
                self.oublier_jeton(&jeton).await;
                anyhow::bail!(
                    "Keycloak refuse le jeton du compte de service ({url} : 401, émetteur du jeton {}, émetteur attendu par l'API {}). Vérifier que KEYCLOAK_URL est l'URL publique de Keycloak (KC_HOSTNAME) et que l'appel interne passe par KEYCLOAK_URL_INTERNE.",
                    emetteur_du_jeton(&jeton).unwrap_or_else(|| "illisible".into()),
                    self.reglages.emetteur()
                );
            }
            _ => Ok(reponse
                .error_for_status()?
                .json::<Utilisateur>()
                .await?
                .enabled),
        }
    }
}

impl Comptes for ComptesKeycloak {
    fn actif<'a>(&'a self, sub: &'a str) -> Avenir<'a, anyhow::Result<bool>> {
        Box::pin(async move {
            if let Some(actif) = self.en_cache(sub, self.durees.fraicheur) {
                return Ok(actif);
            }
            if Uuid::parse_str(sub).is_err() {
                return Ok(false);
            }
            let en_pause = self
                .panne
                .lock()
                .ok()
                .and_then(|p| *p)
                .is_some_and(|d| d.elapsed() < self.durees.pause_apres_echec);
            let resultat = if en_pause {
                Err(anyhow::anyhow!("Keycloak en échec récent, appel suspendu"))
            } else {
                self.interroger(sub).await
            };
            match resultat {
                Ok(actif) => {
                    if let Ok(mut panne) = self.panne.lock() {
                        *panne = None;
                    }
                    if let Ok(mut cache) = self.cache.lock() {
                        if cache.len() > 10_000 {
                            cache.retain(|_, (_, date)| date.elapsed() < self.durees.secours);
                        }
                        if cache.len() > 10_000 {
                            cache.clear();
                        }
                        cache.insert(sub.to_string(), (actif, Instant::now()));
                    }
                    Ok(actif)
                }
                Err(erreur) => {
                    if !en_pause && let Ok(mut panne) = self.panne.lock() {
                        *panne = Some(Instant::now());
                    }
                    match self.en_cache(sub, self.durees.secours) {
                        Some(actif) => {
                            if !en_pause {
                                tracing::warn!(%erreur, "Keycloak injoignable, dernier état connu du compte utilisé");
                            }
                            Ok(actif)
                        }
                        None => Err(erreur),
                    }
                }
            }
        })
    }
}
