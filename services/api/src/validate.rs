//! Small input validators shared by handlers and the importer (messages in Indonesian).

use crate::{auth::password, error::FieldError};

pub fn email(field: &str, raw: &str) -> Result<String, FieldError> {
    let email = raw.trim().to_lowercase();
    let valid = email.len() <= 254
        && !email.chars().any(char::is_whitespace)
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && !domain.contains('@')
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        });
    if valid {
        Ok(email)
    } else {
        Err(FieldError::new(field, "Email tidak valid"))
    }
}

pub fn name(field: &str, raw: &str) -> Result<String, FieldError> {
    let name = raw.trim();
    match name.chars().count() {
        0 => Err(FieldError::new(field, "Wajib diisi")),
        1..=100 => Ok(name.to_owned()),
        _ => Err(FieldError::new(field, "Maksimal 100 karakter")),
    }
}

/// Required text, trimmed, 1..=`max` characters.
pub fn text(field: &str, raw: &str, max: usize) -> Result<String, FieldError> {
    let value = raw.trim();
    match value.chars().count() {
        0 => Err(FieldError::new(field, "Wajib diisi")),
        n if n > max => Err(FieldError::new(field, format!("Maksimal {max} karakter"))),
        _ => Ok(value.to_owned()),
    }
}

/// Optional text, trimmed; empty becomes `None`.
pub fn optional_text(field: &str, raw: Option<&str>, max: usize) -> Result<Option<String>, FieldError> {
    match raw.map(str::trim).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(v) if v.chars().count() > max => Err(FieldError::new(field, format!("Maksimal {max} karakter"))),
        Some(v) => Ok(Some(v.to_owned())),
    }
}

pub fn password(field: &str, raw: &str) -> Result<(), FieldError> {
    password::validate(field, raw)
}

/// Collects field errors from several validators.
#[derive(Default)]
pub struct Errors(pub Vec<FieldError>);

impl Errors {
    pub fn check<T>(&mut self, result: Result<T, FieldError>) -> Option<T> {
        result.map_err(|e| self.0.push(e)).ok()
    }

    pub fn finish(self) -> Result<(), crate::error::ApiError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(crate::error::ApiError::Validation(self.0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_is_normalized_and_validated() {
        assert_eq!(email("email", "  Budi@ACME.test ").unwrap(), "budi@acme.test");
        for bad in [
            "",
            "budi",
            "budi@",
            "@acme.test",
            "bu di@acme.test",
            "budi@acme",
            "a@b@c.d",
            "budi@.test",
        ] {
            assert!(email("email", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn text_helpers_trim_and_bound() {
        assert_eq!(text("ipa", "  kæt ", 5).unwrap(), "kæt");
        assert_eq!(text("ipa", " ", 5).unwrap_err().message, "Wajib diisi");
        assert_eq!(
            text("ipa", "ææææææ", 5).unwrap_err().message,
            "Maksimal 5 karakter"
        );
        assert_eq!(optional_text("m", Some("  "), 5).unwrap(), None);
        assert_eq!(optional_text("m", Some(" a "), 5).unwrap(), Some("a".into()));
        assert!(optional_text("m", Some("abcdef"), 5).is_err());
    }

    #[test]
    fn name_is_trimmed_and_bounded() {
        assert_eq!(name("name", "  Budi ").unwrap(), "Budi");
        assert!(name("name", "   ").is_err());
        assert!(name("name", &"x".repeat(101)).is_err());
    }
}
