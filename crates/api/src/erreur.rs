use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

#[derive(Debug)]
pub struct ErreurApi {
    statut: StatusCode,
    code: &'static str,
    message: String,
    reessayer_apres: Option<u64>,
}

#[derive(Serialize)]
struct Corps<'a> {
    code: &'a str,
    message: &'a str,
}

impl ErreurApi {
    pub fn nouvelle(statut: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            statut,
            code,
            message: message.into(),
            reessayer_apres: None,
        }
    }

    pub fn code(&self) -> &'static str {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn non_authentifie(code: &'static str, message: &str) -> Self {
        Self::nouvelle(StatusCode::UNAUTHORIZED, code, message)
    }

    pub fn boite_invalide() -> Self {
        Self::nouvelle(
            StatusCode::BAD_REQUEST,
            "boite_invalide",
            "Nom de boîte invalide : lettres minuscules, chiffres, « . », « _ » ou « - », 64 caractères au plus.",
        )
    }

    pub fn mail_introuvable() -> Self {
        Self::nouvelle(
            StatusCode::NOT_FOUND,
            "mail_introuvable",
            "Mail introuvable ou expiré.",
        )
    }

    pub fn trop_de_requetes(secondes: u64) -> Self {
        Self {
            reessayer_apres: Some(secondes),
            ..Self::nouvelle(
                StatusCode::TOO_MANY_REQUESTS,
                "trop_de_requetes",
                "Trop de requêtes, réessayez plus tard.",
            )
        }
    }

    pub fn interne(erreur: impl std::fmt::Display) -> Self {
        tracing::error!(%erreur, "erreur interne");
        Self::nouvelle(
            StatusCode::INTERNAL_SERVER_ERROR,
            "erreur_interne",
            "Erreur interne, réessayez plus tard.",
        )
    }
}

impl From<oxlab_core::stockage::ErreurStockage> for ErreurApi {
    fn from(erreur: oxlab_core::stockage::ErreurStockage) -> Self {
        Self::interne(erreur)
    }
}

impl From<sqlx::Error> for ErreurApi {
    fn from(erreur: sqlx::Error) -> Self {
        Self::interne(erreur)
    }
}

impl From<redis::RedisError> for ErreurApi {
    fn from(erreur: redis::RedisError) -> Self {
        Self::interne(erreur)
    }
}

impl IntoResponse for ErreurApi {
    fn into_response(self) -> Response {
        let mut reponse = (
            self.statut,
            Json(Corps {
                code: self.code,
                message: &self.message,
            }),
        )
            .into_response();
        if let Some(secondes) = self.reessayer_apres
            && let Ok(valeur) = HeaderValue::from_str(&secondes.to_string())
        {
            reponse.headers_mut().insert(header::RETRY_AFTER, valeur);
        }
        reponse
    }
}
