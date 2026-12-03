use crate::limites::LONGUEUR_MAX_BOITE;

pub fn normaliser(locale: &str) -> Option<String> {
    let sans_tag = locale.split('+').next().unwrap_or_default();
    let nom = sans_tag.to_ascii_lowercase();
    if nom.is_empty() || nom.len() > LONGUEUR_MAX_BOITE {
        return None;
    }
    if !nom
        .bytes()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-'))
    {
        return None;
    }
    Some(nom)
}

#[derive(Debug, PartialEq, Eq)]
pub enum RefusAdresse {
    DomaineEtranger,
    BoiteInvalide,
}

pub fn boite_depuis_adresse(adresse: &str, domaine: &str) -> Result<String, RefusAdresse> {
    let (locale, dom) = adresse
        .rsplit_once('@')
        .ok_or(RefusAdresse::BoiteInvalide)?;
    if !dom.eq_ignore_ascii_case(domaine) {
        return Err(RefusAdresse::DomaineEtranger);
    }
    let locale = locale
        .strip_prefix('"')
        .and_then(|l| l.strip_suffix('"'))
        .unwrap_or(locale);
    normaliser(locale).ok_or(RefusAdresse::BoiteInvalide)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalise_minuscules_et_tag() {
        assert_eq!(normaliser("Toto+abc").as_deref(), Some("toto"));
        assert_eq!(normaliser("a.b_c-d9").as_deref(), Some("a.b_c-d9"));
    }

    #[test]
    fn refuse_caracteres_et_longueur() {
        assert_eq!(normaliser(""), None);
        assert_eq!(normaliser("+abc"), None);
        assert_eq!(normaliser("é"), None);
        assert_eq!(normaliser("a b"), None);
        assert_eq!(normaliser(&"a".repeat(65)), None);
        assert!(normaliser(&"a".repeat(64)).is_some());
    }

    #[test]
    fn adresse_sur_le_domaine() {
        assert_eq!(
            boite_depuis_adresse("Toto+abc@IN.exemple.fr", "in.exemple.fr"),
            Ok("toto".into())
        );
        assert_eq!(
            boite_depuis_adresse("toto@exemple.fr", "in.exemple.fr"),
            Err(RefusAdresse::DomaineEtranger)
        );
        assert_eq!(
            boite_depuis_adresse("to to@in.exemple.fr", "in.exemple.fr"),
            Err(RefusAdresse::BoiteInvalide)
        );
        assert_eq!(
            boite_depuis_adresse("sansarobase", "in.exemple.fr"),
            Err(RefusAdresse::BoiteInvalide)
        );
    }
}
