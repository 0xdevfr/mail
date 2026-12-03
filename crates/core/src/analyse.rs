use mail_parser::{MessageParser, MimeHeaders};
use serde::Serialize;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnTete {
    pub expediteur: String,
    pub sujet: String,
}

#[derive(Debug, Serialize)]
pub struct Champ {
    pub nom: String,
    pub valeur: String,
}

#[derive(Debug, Serialize)]
pub struct PieceJointe {
    pub index: usize,
    pub nom: String,
    pub type_mime: String,
    pub taille: usize,
}

#[derive(Debug, Serialize)]
pub struct Contenu {
    pub en_tetes: Vec<Champ>,
    pub texte: Option<String>,
    pub html: Option<String>,
    pub pieces_jointes: Vec<PieceJointe>,
}

pub struct Fichier {
    pub nom: String,
    pub type_mime: String,
    pub octets: Vec<u8>,
}

fn tronquer(valeur: &str, max: usize) -> String {
    valeur.chars().take(max).collect()
}

pub fn en_tete(eml: &[u8]) -> EnTete {
    let Some(message) = MessageParser::default().parse_headers(eml) else {
        return EnTete::default();
    };
    let expediteur = message
        .from()
        .and_then(|a| a.first())
        .map(|a| match (a.name(), a.address()) {
            (Some(nom), Some(adresse)) => format!("{nom} <{adresse}>"),
            (None, Some(adresse)) => adresse.to_string(),
            (Some(nom), None) => nom.to_string(),
            (None, None) => String::new(),
        })
        .unwrap_or_default();
    EnTete {
        expediteur: tronquer(&expediteur, 256),
        sujet: tronquer(message.subject().unwrap_or_default(), 512),
    }
}

fn type_mime(partie: &mail_parser::MessagePart<'_>) -> String {
    partie
        .content_type()
        .map(|t| match t.subtype() {
            Some(sous) => format!("{}/{}", t.ctype(), sous),
            None => t.ctype().to_string(),
        })
        .unwrap_or_else(|| "application/octet-stream".into())
}

pub fn contenu(eml: &[u8]) -> Option<Contenu> {
    let message = MessageParser::default().parse(eml)?;
    let en_tetes = message
        .headers_raw()
        .map(|(nom, valeur)| Champ {
            nom: nom.to_string(),
            valeur: valeur.trim().to_string(),
        })
        .collect();
    let pieces_jointes = message
        .attachments()
        .enumerate()
        .map(|(index, partie)| PieceJointe {
            index,
            nom: partie
                .attachment_name()
                .map(str::to_string)
                .unwrap_or_else(|| format!("piece-jointe-{index}")),
            type_mime: type_mime(partie),
            taille: partie.contents().len(),
        })
        .collect();
    Some(Contenu {
        en_tetes,
        texte: message.body_text(0).map(|t| t.into_owned()),
        html: message
            .html_part(0)
            .filter(|partie| partie.is_text_html())
            .and_then(|_| message.body_html(0))
            .map(|t| t.into_owned()),
        pieces_jointes,
    })
}

pub fn piece_jointe(eml: &[u8], index: usize) -> Option<Fichier> {
    let message = MessageParser::default().parse(eml)?;
    let partie = message.attachments().nth(index)?;
    Some(Fichier {
        nom: partie
            .attachment_name()
            .map(str::to_string)
            .unwrap_or_else(|| format!("piece-jointe-{index}")),
        type_mime: type_mime(partie),
        octets: partie.contents().to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIL: &[u8] = b"From: Alice <alice@exemple.fr>\r\nTo: toto@in.exemple.fr\r\nSubject: =?utf-8?q?Caf=C3=A9?=\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nBonjour\r\n--b\r\nContent-Type: text/csv\r\nContent-Disposition: attachment; filename=\"a.csv\"\r\n\r\nx,y\r\n--b--\r\n";

    #[test]
    fn lit_l_en_tete() {
        let e = en_tete(MAIL);
        assert_eq!(e.expediteur, "Alice <alice@exemple.fr>");
        assert_eq!(e.sujet, "Café");
    }

    #[test]
    fn lit_le_contenu_et_les_pieces_jointes() {
        let c = contenu(MAIL).expect("mail lisible");
        assert_eq!(c.texte.as_deref().map(str::trim), Some("Bonjour"));
        assert!(c.html.is_none());
        assert_eq!(c.pieces_jointes.len(), 1);
        assert_eq!(c.pieces_jointes[0].nom, "a.csv");
        assert_eq!(c.pieces_jointes[0].type_mime, "text/csv");
        assert!(c.en_tetes.iter().any(|h| h.nom == "Subject"));
        let f = piece_jointe(MAIL, 0).expect("pièce jointe");
        assert_eq!(f.octets, b"x,y");
        assert!(piece_jointe(MAIL, 1).is_none());
    }

    #[test]
    fn garde_la_partie_html() {
        let mail = b"Subject: x\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nCode 42\r\n--b\r\nContent-Type: text/html\r\n\r\n<p>Code <b>42</b></p>\r\n--b--\r\n";
        let c = contenu(mail).expect("mail lisible");
        assert!(c.html.as_deref().is_some_and(|h| h.contains("<b>42</b>")));
        assert_eq!(c.texte.as_deref().map(str::trim), Some("Code 42"));
    }

    #[test]
    fn tolere_un_mail_vide() {
        assert_eq!(en_tete(b""), EnTete::default());
    }
}
