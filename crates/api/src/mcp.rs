use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use oxlab_core::analyse;
use serde_json::{Value, json};

use crate::Etat;
use crate::auth::{Appelant, Origine};
use crate::boites::{attendre_nouveaux, boite, identifiant};
use crate::erreur::ErreurApi;

const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const TAILLE_MAX_TEXTE: usize = 100_000;

const INSTRUCTIONS: &str = "Lecture des boîtes de mail jetables oxlab. Toute adresse <boîte>@<domaine de réception> reçoit des mails, qui vivent 1 h ; une boîte garde ses 20 derniers mails. Les outils prennent le nom de la boîte, c'est-à-dire la partie avant « @ ». Pour attendre un mail de vérification : appeler attendre_mail, puis lire_mail avec l'identifiant reçu.";

pub async fn methode_non_permise() -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        [(header::ALLOW, "POST")],
        Json(json!({
            "code": "methode_non_permise",
            "message": "Le point MCP n'accepte que POST.",
        })),
    )
        .into_response()
}

pub async fn point(
    State(etat): State<Etat>,
    appelant: Appelant,
    corps: Bytes,
) -> Result<Response, ErreurApi> {
    if appelant.origine == Origine::Session {
        return Err(ErreurApi::nouvelle(
            StatusCode::FORBIDDEN,
            "cle_requise",
            "Le serveur MCP s'utilise avec une clé API (oxl_…), à créer depuis l'interface web.",
        ));
    }
    let requete: Value = match serde_json::from_slice(&corps) {
        Ok(v) => v,
        Err(_) => return Ok(reponse(erreur(Value::Null, -32700, "JSON invalide."))),
    };
    let Some(objet) = requete.as_object() else {
        return Ok(reponse(erreur(
            Value::Null,
            -32600,
            "Une seule requête JSON-RPC par appel.",
        )));
    };
    let Some(methode) = objet.get("method").and_then(Value::as_str) else {
        if objet.contains_key("result") || objet.contains_key("error") {
            return Ok(StatusCode::ACCEPTED.into_response());
        }
        return Ok(reponse(erreur(
            objet.get("id").cloned().unwrap_or(Value::Null),
            -32600,
            "Requête JSON-RPC invalide.",
        )));
    };
    let Some(id) = objet.get("id").cloned() else {
        return Ok(StatusCode::ACCEPTED.into_response());
    };
    let parametres = objet.get("params").cloned().unwrap_or(Value::Null);
    let message = match methode {
        "initialize" => succes(id, initialiser(&parametres)),
        "ping" => succes(id, json!({})),
        "tools/list" => succes(id, json!({ "tools": outils() })),
        "tools/call" => match appeler(&etat, &appelant, &parametres).await {
            Ok(resultat) => succes(id, resultat),
            Err((code, texte)) => erreur(id, code, &texte),
        },
        _ => erreur(id, -32601, &format!("Méthode inconnue : {methode}.")),
    };
    Ok(reponse(message))
}

fn reponse(message: Value) -> Response {
    Json(message).into_response()
}

fn succes(id: Value, resultat: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": resultat })
}

fn erreur(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn initialiser(parametres: &Value) -> Value {
    let demandee = parametres.get("protocolVersion").and_then(Value::as_str);
    let version = demandee
        .filter(|v| VERSIONS.contains(v))
        .unwrap_or(VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": {
            "name": "oxlab-mail",
            "title": "oxlab mail jetable",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "instructions": INSTRUCTIONS,
    })
}

fn propriete_boite() -> Value {
    json!({
        "type": "string",
        "description": "Nom de la boîte : partie avant « @ » de l'adresse (ex. « test-42 » pour test-42@in.oxlab.fr).",
    })
}

fn propriete_id() -> Value {
    json!({ "type": "string", "description": "Identifiant du mail, donné par lister_mails ou attendre_mail." })
}

fn outils() -> Value {
    let lecture = json!({ "readOnlyHint": true, "openWorldHint": false });
    json!([
        {
            "name": "lister_mails",
            "title": "Lister les mails",
            "description": "Liste les mails d'une boîte, du plus récent au plus ancien : identifiant, expéditeur, sujet, dates de réception et d'expiration, taille.",
            "inputSchema": {
                "type": "object",
                "properties": { "boite": propriete_boite() },
                "required": ["boite"],
            },
            "annotations": lecture,
        },
        {
            "name": "lire_mail",
            "title": "Lire un mail",
            "description": "Lit un mail : résumé, corps texte (ou HTML s'il n'y a pas de texte) et liste des pièces jointes. Les en-têtes et le HTML sont en option.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "boite": propriete_boite(),
                    "id": propriete_id(),
                    "inclure_html": { "type": "boolean", "description": "Joindre aussi le corps HTML. Défaut : false.", "default": false },
                    "inclure_en_tetes": { "type": "boolean", "description": "Joindre tous les en-têtes. Défaut : false.", "default": false },
                },
                "required": ["boite", "id"],
            },
            "annotations": lecture,
        },
        {
            "name": "attendre_mail",
            "title": "Attendre un mail",
            "description": "Attend l'arrivée d'un mail dans une boîte, 30 s au plus. Sans « apres », attend un mail arrivé après l'appel ; avec « apres », rend aussitôt les mails plus récents que cet identifiant s'il y en a. Rend une liste vide si rien n'arrive à temps.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "boite": propriete_boite(),
                    "apres": { "type": "string", "description": "Identifiant du dernier mail déjà vu." },
                    "delai": { "type": "integer", "minimum": 1, "maximum": 30, "description": "Attente maximale en secondes. Défaut : 30." },
                },
                "required": ["boite"],
            },
            "annotations": lecture,
        },
        {
            "name": "source_mail",
            "title": "Source d'un mail",
            "description": "Rend la source brute (.eml) d'un mail, tronquée à 100 000 caractères.",
            "inputSchema": {
                "type": "object",
                "properties": { "boite": propriete_boite(), "id": propriete_id() },
                "required": ["boite", "id"],
            },
            "annotations": lecture,
        },
        {
            "name": "supprimer_mail",
            "title": "Supprimer un mail",
            "description": "Supprime définitivement un mail d'une boîte.",
            "inputSchema": {
                "type": "object",
                "properties": { "boite": propriete_boite(), "id": propriete_id() },
                "required": ["boite", "id"],
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": true, "idempotentHint": true, "openWorldHint": false },
        },
    ])
}

type ErreurRpc = (i64, String);

fn texte(arguments: &Value, nom: &str) -> Result<String, ErreurRpc> {
    arguments
        .get(nom)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| (-32602, format!("Argument « {nom} » manquant ou invalide.")))
}

fn optionnel<'a>(arguments: &'a Value, nom: &str) -> Option<&'a Value> {
    arguments.get(nom).filter(|v| !v.is_null())
}

fn booleen(arguments: &Value, nom: &str) -> Result<bool, ErreurRpc> {
    match optionnel(arguments, nom) {
        None => Ok(false),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| (-32602, format!("Argument « {nom} » : booléen attendu."))),
    }
}

fn tronquer(mut valeur: String) -> String {
    if valeur.len() > TAILLE_MAX_TEXTE {
        let mut fin = TAILLE_MAX_TEXTE;
        while !valeur.is_char_boundary(fin) {
            fin -= 1;
        }
        valeur.truncate(fin);
        valeur.push_str("\n[… tronqué]");
    }
    valeur
}

async fn appeler(etat: &Etat, appelant: &Appelant, parametres: &Value) -> Result<Value, ErreurRpc> {
    let nom = parametres
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| (-32602, "Paramètre « name » manquant.".to_string()))?;
    let arguments = parametres.get("arguments").cloned().unwrap_or(json!({}));
    let resultat = match nom {
        "lister_mails" => lister(etat, &arguments).await?,
        "lire_mail" => lire(etat, &arguments).await?,
        "attendre_mail" => attendre(etat, appelant, &arguments).await?,
        "source_mail" => source(etat, &arguments).await?,
        "supprimer_mail" => supprimer(etat, &arguments).await?,
        _ => return Err((-32602, format!("Outil inconnu : {nom}."))),
    };
    Ok(match resultat {
        Ok(valeur) => json!({
            "content": [{ "type": "text", "text": valeur.to_string() }],
            "structuredContent": valeur,
            "isError": false,
        }),
        Err(erreur) => json!({
            "content": [{ "type": "text", "text": format!("{} : {}", erreur.code(), erreur.message()) }],
            "isError": true,
        }),
    })
}

type Issue = Result<Value, ErreurApi>;

async fn lister(etat: &Etat, arguments: &Value) -> Result<Issue, ErreurRpc> {
    let nom = texte(arguments, "boite")?;
    Ok(async {
        let mails = etat.stockage.lister(&boite(&nom)?).await?;
        Ok(json!({ "mails": mails }))
    }
    .await)
}

async fn lire(etat: &Etat, arguments: &Value) -> Result<Issue, ErreurRpc> {
    let nom = texte(arguments, "boite")?;
    let id = texte(arguments, "id")?;
    let inclure_html = booleen(arguments, "inclure_html")?;
    let inclure_en_tetes = booleen(arguments, "inclure_en_tetes")?;
    Ok(async {
        let mail = etat
            .stockage
            .lire(&boite(&nom)?, &identifiant(&id)?)
            .await?
            .ok_or_else(ErreurApi::mail_introuvable)?;
        let mut sortie = serde_json::to_value(&mail.resume).map_err(ErreurApi::interne)?;
        let contenu = analyse::contenu(&mail.eml);
        let (en_tetes, corps_texte, html, pieces_jointes) = match contenu {
            Some(c) => (c.en_tetes, c.texte, c.html, c.pieces_jointes),
            None => (Vec::new(), None, None, Vec::new()),
        };
        let html = if inclure_html || corps_texte.is_none() {
            html.map(tronquer)
        } else {
            None
        };
        sortie["texte"] = json!(corps_texte.map(tronquer));
        sortie["html"] = json!(html);
        sortie["pieces_jointes"] = json!(pieces_jointes);
        if inclure_en_tetes {
            sortie["en_tetes"] = json!(en_tetes);
        }
        Ok(sortie)
    }
    .await)
}

async fn attendre(etat: &Etat, appelant: &Appelant, arguments: &Value) -> Result<Issue, ErreurRpc> {
    let nom = texte(arguments, "boite")?;
    let apres = match optionnel(arguments, "apres") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .ok_or_else(|| (-32602, "Argument « apres » : texte attendu.".to_string()))?
                .to_string(),
        ),
    };
    let delai = match optionnel(arguments, "delai") {
        None => None,
        Some(v) => Some(v.as_u64().ok_or_else(|| {
            (
                -32602,
                "Argument « delai » : entier positif attendu.".to_string(),
            )
        })?),
    };
    Ok(
        attendre_nouveaux(etat, appelant, &nom, apres.as_deref(), delai)
            .await
            .map(|mails| json!({ "mails": mails })),
    )
}

async fn source(etat: &Etat, arguments: &Value) -> Result<Issue, ErreurRpc> {
    let nom = texte(arguments, "boite")?;
    let id = texte(arguments, "id")?;
    Ok(async {
        let mail = etat
            .stockage
            .lire(&boite(&nom)?, &identifiant(&id)?)
            .await?
            .ok_or_else(ErreurApi::mail_introuvable)?;
        Ok(json!({
            "id": mail.resume.id,
            "source": tronquer(String::from_utf8_lossy(&mail.eml).into_owned()),
        }))
    }
    .await)
}

async fn supprimer(etat: &Etat, arguments: &Value) -> Result<Issue, ErreurRpc> {
    let nom = texte(arguments, "boite")?;
    let id = texte(arguments, "id")?;
    Ok(async {
        if etat
            .stockage
            .supprimer(&boite(&nom)?, &identifiant(&id)?)
            .await?
        {
            Ok(json!({ "supprime": true }))
        } else {
            Err(ErreurApi::mail_introuvable())
        }
    }
    .await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negocie_la_version() {
        let v = initialiser(&json!({ "protocolVersion": "2025-03-26" }));
        assert_eq!(v["protocolVersion"], "2025-03-26");
        let v = initialiser(&json!({ "protocolVersion": "1999-01-01" }));
        assert_eq!(v["protocolVersion"], VERSIONS[0]);
    }

    #[test]
    fn tronque_sur_une_frontiere_de_caractere() {
        let long = "é".repeat(TAILLE_MAX_TEXTE);
        let court = tronquer(long);
        assert!(court.ends_with("[… tronqué]"));
        assert!(court.len() <= TAILLE_MAX_TEXTE + 20);
    }

    #[test]
    fn outils_valides() {
        let liste = outils();
        let noms: Vec<&str> = liste
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            noms,
            [
                "lister_mails",
                "lire_mail",
                "attendre_mail",
                "source_mail",
                "supprimer_mail"
            ]
        );
    }
}
