use std::convert::Infallible;
use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures_util::Stream;
use oxlab_core::analyse::{self, Champ, PieceJointe};
use oxlab_core::boite::normaliser;
use oxlab_core::stockage::Resume;
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast::error::RecvError;

use crate::Etat;
use crate::auth::Appelant;
use crate::erreur::ErreurApi;

const ATTENTE_MAX_SECONDES: u64 = 30;

pub fn boite(nom: &str) -> Result<String, ErreurApi> {
    normaliser(nom).ok_or_else(ErreurApi::boite_invalide)
}

pub fn identifiant(id: &str) -> Result<String, ErreurApi> {
    uuid::Uuid::parse_str(id)
        .map(|u| u.hyphenated().to_string())
        .map_err(|_| ErreurApi::mail_introuvable())
}

pub async fn lister(
    State(etat): State<Etat>,
    _appelant: Appelant,
    Path(nom): Path<String>,
) -> Result<Json<Vec<Resume>>, ErreurApi> {
    Ok(Json(etat.stockage.lister(&boite(&nom)?).await?))
}

#[derive(Serialize)]
pub struct MailDetaille {
    #[serde(flatten)]
    resume: Resume,
    en_tetes: Vec<Champ>,
    texte: Option<String>,
    html: Option<String>,
    pieces_jointes: Vec<PieceJointe>,
}

pub async fn lire(
    State(etat): State<Etat>,
    _appelant: Appelant,
    Path((nom, id)): Path<(String, String)>,
) -> Result<Json<MailDetaille>, ErreurApi> {
    let mail = etat
        .stockage
        .lire(&boite(&nom)?, &identifiant(&id)?)
        .await?
        .ok_or_else(ErreurApi::mail_introuvable)?;
    let contenu = analyse::contenu(&mail.eml);
    let (en_tetes, texte, html, pieces_jointes) = match contenu {
        Some(c) => (c.en_tetes, c.texte, c.html, c.pieces_jointes),
        None => (Vec::new(), None, None, Vec::new()),
    };
    Ok(Json(MailDetaille {
        resume: mail.resume,
        en_tetes,
        texte,
        html,
        pieces_jointes,
    }))
}

fn nom_de_fichier(nom: &str) -> String {
    let propre: String = nom
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(128)
        .collect();
    if propre.trim_matches(['.', '_']).is_empty() {
        "fichier".into()
    } else {
        propre
    }
}

fn telechargement(octets: Vec<u8>, type_mime: &str, nom: &str) -> Response {
    let mut reponse = Response::new(Body::from(octets));
    let entetes = reponse.headers_mut();
    entetes.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(type_mime)
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    if let Ok(valeur) =
        HeaderValue::from_str(&format!("attachment; filename=\"{}\"", nom_de_fichier(nom)))
    {
        entetes.insert(header::CONTENT_DISPOSITION, valeur);
    }
    entetes.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    entetes.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox; default-src 'none'"),
    );
    reponse
}

pub async fn brut(
    State(etat): State<Etat>,
    _appelant: Appelant,
    Path((nom, id)): Path<(String, String)>,
) -> Result<Response, ErreurApi> {
    let id = identifiant(&id)?;
    let mail = etat
        .stockage
        .lire(&boite(&nom)?, &id)
        .await?
        .ok_or_else(ErreurApi::mail_introuvable)?;
    Ok(telechargement(
        mail.eml,
        "message/rfc822",
        &format!("{id}.eml"),
    ))
}

pub async fn piece_jointe(
    State(etat): State<Etat>,
    _appelant: Appelant,
    Path((nom, id, index)): Path<(String, String, String)>,
) -> Result<Response, ErreurApi> {
    let introuvable = || {
        ErreurApi::nouvelle(
            StatusCode::NOT_FOUND,
            "piece_jointe_introuvable",
            "Pièce jointe introuvable.",
        )
    };
    let index: usize = index.parse().map_err(|_| introuvable())?;
    let mail = etat
        .stockage
        .lire(&boite(&nom)?, &identifiant(&id)?)
        .await?
        .ok_or_else(ErreurApi::mail_introuvable)?;
    let fichier = analyse::piece_jointe(&mail.eml, index).ok_or_else(introuvable)?;
    Ok(telechargement(
        fichier.octets,
        &fichier.type_mime,
        &fichier.nom,
    ))
}

pub async fn supprimer(
    State(etat): State<Etat>,
    _appelant: Appelant,
    Path((nom, id)): Path<(String, String)>,
) -> Result<StatusCode, ErreurApi> {
    if etat
        .stockage
        .supprimer(&boite(&nom)?, &identifiant(&id)?)
        .await?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ErreurApi::mail_introuvable())
    }
}

#[derive(Deserialize)]
pub struct ParametresAttente {
    timeout: Option<u64>,
    after: Option<String>,
}

pub async fn attendre(
    State(etat): State<Etat>,
    appelant: Appelant,
    Path(nom): Path<String>,
    Query(parametres): Query<ParametresAttente>,
) -> Result<Response, ErreurApi> {
    let nouveaux = attendre_nouveaux(
        &etat,
        &appelant,
        &nom,
        parametres.after.as_deref(),
        parametres.timeout,
    )
    .await?;
    if nouveaux.is_empty() {
        Ok(StatusCode::NO_CONTENT.into_response())
    } else {
        Ok(Json(nouveaux).into_response())
    }
}

pub async fn attendre_nouveaux(
    etat: &Etat,
    appelant: &Appelant,
    nom: &str,
    apres: Option<&str>,
    delai: Option<u64>,
) -> Result<Vec<Resume>, ErreurApi> {
    let nom = boite(nom)?;
    let apres = apres.map(identifiant).transpose().map_err(|_| {
        ErreurApi::nouvelle(
            StatusCode::BAD_REQUEST,
            "parametre_invalide",
            "« after » doit être un identifiant de mail.",
        )
    })?;
    let delai = Duration::from_secs(
        delai
            .unwrap_or(ATTENTE_MAX_SECONDES)
            .clamp(1, ATTENTE_MAX_SECONDES),
    );
    let _jeton = etat.limites.ouvrir_flux(&appelant.cle_limite())?;
    let mut arrivees = etat.arrivees.subscribe();

    if let Some(apres) = apres.as_deref() {
        let nouveaux = etat.stockage.lister_apres(&nom, Some(apres)).await?;
        if !nouveaux.is_empty() {
            return Ok(nouveaux);
        }
    }

    let echeance = tokio::time::Instant::now() + delai;
    loop {
        let premier = match tokio::time::timeout_at(echeance, arrivees.recv()).await {
            Err(_) => return Ok(Vec::new()),
            Ok(Ok(arrivee)) if arrivee.boite == nom => Some(arrivee.id),
            Ok(Ok(_)) => continue,
            Ok(Err(RecvError::Lagged(_))) => None,
            Ok(Err(RecvError::Closed)) => {
                return Err(ErreurApi::interne("diffusion des arrivées fermée"));
            }
        };
        let seuil = match (apres.as_deref(), premier.as_deref()) {
            (Some(apres), _) => Some(apres.to_string()),
            (None, Some(premier)) => Some(premier.to_string()),
            (None, None) => continue,
        };
        let tous = etat.stockage.lister(&nom).await?;
        let nouveaux: Vec<Resume> = tous
            .into_iter()
            .filter(|r| match (&apres, &seuil) {
                (Some(a), _) => r.id.as_str() > a.as_str(),
                (None, Some(s)) => r.id.as_str() >= s.as_str(),
                (None, None) => false,
            })
            .collect();
        if !nouveaux.is_empty() {
            return Ok(nouveaux);
        }
    }
}

pub async fn flux(
    State(etat): State<Etat>,
    appelant: Appelant,
    Path(nom): Path<String>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, ErreurApi> {
    let nom = boite(&nom)?;
    let jeton = etat.limites.ouvrir_flux(&appelant.cle_limite())?;
    let mut arrivees = etat.arrivees.subscribe();
    let stockage = etat.stockage.clone();
    let evenements = async_stream::stream! {
        let _jeton = jeton;
        loop {
            match arrivees.recv().await {
                Ok(arrivee) if arrivee.boite == nom => {
                    let Ok(liste) = stockage.lister(&nom).await else { continue };
                    if let Some(resume) = liste.into_iter().find(|r| r.id == arrivee.id)
                        && let Ok(evenement) = Event::default().event("message").id(resume.id.clone()).json_data(&resume)
                    {
                        yield Ok(evenement);
                    }
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    };
    Ok(Sse::new(evenements).keep_alive(KeepAlive::new().interval(Duration::from_secs(15))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nettoie_les_noms_de_fichier() {
        assert_eq!(nom_de_fichier("rapport final.pdf"), "rapport_final.pdf");
        assert_eq!(nom_de_fichier("../../etc/passwd"), ".._.._etc_passwd");
        assert_eq!(nom_de_fichier("\"\r\n"), "fichier");
    }
}
