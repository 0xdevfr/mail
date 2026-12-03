use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::Etat;
use crate::auth::{Appelant, Origine, hacher};
use crate::erreur::ErreurApi;

pub const PREFIXE: &str = "oxl_";
const ALPHABET: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const CLES_MAX_PAR_COMPTE: i64 = 20;
const LONGUEUR_MAX_NOM: usize = 64;

pub fn base62(octets: &[u8]) -> String {
    let mut nombre: Vec<u8> = octets.to_vec();
    let mut chiffres = Vec::new();
    while nombre.iter().any(|&o| o != 0) {
        let mut reste: u32 = 0;
        for octet in nombre.iter_mut() {
            let valeur = (reste << 8) | u32::from(*octet);
            *octet = (valeur / 62) as u8;
            reste = valeur % 62;
        }
        chiffres.push(ALPHABET[reste as usize]);
    }
    if chiffres.is_empty() {
        chiffres.push(ALPHABET[0]);
    }
    chiffres.reverse();
    String::from_utf8(chiffres).unwrap_or_default()
}

pub fn generer() -> Result<String, ErreurApi> {
    let mut octets = [0u8; 32];
    getrandom::fill(&mut octets).map_err(ErreurApi::interne)?;
    Ok(format!("{PREFIXE}{}", base62(&octets)))
}

fn exiger_session(appelant: &Appelant) -> Result<(), ErreurApi> {
    if appelant.origine != Origine::Session {
        return Err(ErreurApi::nouvelle(
            StatusCode::FORBIDDEN,
            "session_requise",
            "La gestion des clés n'est possible que depuis l'interface web.",
        ));
    }
    Ok(())
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Cle {
    pub id: Uuid,
    #[sqlx(rename = "name")]
    pub nom: String,
    #[sqlx(rename = "prefix")]
    pub prefixe: String,
    #[sqlx(rename = "created_at")]
    #[serde(with = "time::serde::rfc3339")]
    pub cree_le: OffsetDateTime,
    #[sqlx(rename = "last_used_at")]
    #[serde(with = "time::serde::rfc3339::option")]
    pub derniere_utilisation: Option<OffsetDateTime>,
}

#[derive(Serialize)]
pub struct CleCreee {
    #[serde(flatten)]
    pub cle: Cle,
    pub secret: String,
}

#[derive(Deserialize)]
pub struct NouvelleCle {
    pub nom: String,
}

pub async fn lister(
    State(etat): State<Etat>,
    appelant: Appelant,
) -> Result<Json<Vec<Cle>>, ErreurApi> {
    exiger_session(&appelant)?;
    let cles = sqlx::query_as(
        "SELECT id, name, prefix, created_at, last_used_at FROM api_keys WHERE sub = $1 AND revoked_at IS NULL ORDER BY created_at DESC",
    )
    .bind(&appelant.sub)
    .fetch_all(&etat.base)
    .await?;
    Ok(Json(cles))
}

pub async fn creer(
    State(etat): State<Etat>,
    appelant: Appelant,
    Json(demande): Json<NouvelleCle>,
) -> Result<(StatusCode, Json<CleCreee>), ErreurApi> {
    exiger_session(&appelant)?;
    let nom = demande.nom.trim();
    if nom.is_empty() || nom.chars().count() > LONGUEUR_MAX_NOM {
        return Err(ErreurApi::nouvelle(
            StatusCode::BAD_REQUEST,
            "nom_invalide",
            "Le nom de la clé doit faire entre 1 et 64 caractères.",
        ));
    }
    let (nombre,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM api_keys WHERE sub = $1 AND revoked_at IS NULL")
            .bind(&appelant.sub)
            .fetch_one(&etat.base)
            .await?;
    if nombre >= CLES_MAX_PAR_COMPTE {
        return Err(ErreurApi::nouvelle(
            StatusCode::CONFLICT,
            "trop_de_cles",
            "20 clés actives au maximum : révoquez-en une avant d'en créer une autre.",
        ));
    }
    let secret = generer()?;
    let prefixe: String = secret.chars().take(8).collect();
    let cle: Cle = sqlx::query_as(
        "INSERT INTO api_keys (id, sub, name, prefix, hash) VALUES ($1, $2, $3, $4, $5) RETURNING id, name, prefix, created_at, last_used_at",
    )
    .bind(Uuid::new_v4())
    .bind(&appelant.sub)
    .bind(nom)
    .bind(&prefixe)
    .bind(hacher(&secret))
    .fetch_one(&etat.base)
    .await?;
    Ok((StatusCode::CREATED, Json(CleCreee { cle, secret })))
}

pub async fn revoquer(
    State(etat): State<Etat>,
    appelant: Appelant,
    Path(id): Path<String>,
) -> Result<StatusCode, ErreurApi> {
    exiger_session(&appelant)?;
    let introuvable =
        || ErreurApi::nouvelle(StatusCode::NOT_FOUND, "cle_introuvable", "Clé introuvable.");
    let id = Uuid::parse_str(&id).map_err(|_| introuvable())?;
    let resultat = sqlx::query(
        "UPDATE api_keys SET revoked_at = now() WHERE id = $1 AND sub = $2 AND revoked_at IS NULL",
    )
    .bind(id)
    .bind(&appelant.sub)
    .execute(&etat.base)
    .await?;
    if resultat.rows_affected() == 0 {
        return Err(introuvable());
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base62_connu() {
        assert_eq!(base62(&[0]), "0");
        assert_eq!(base62(&[61]), "z");
        assert_eq!(base62(&[62]), "10");
        assert_eq!(base62(&[1, 0]), "48");
    }

    #[test]
    fn genere_des_cles_distinctes() {
        let a = generer().unwrap();
        let b = generer().unwrap();
        assert_ne!(a, b);
        assert!(a.starts_with(PREFIXE));
        assert!(a.len() >= PREFIXE.len() + 40);
        assert!(
            a[PREFIXE.len()..]
                .bytes()
                .all(|c| c.is_ascii_alphanumeric())
        );
    }
}
