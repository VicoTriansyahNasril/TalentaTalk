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
    fn name_is_trimmed_and_bounded() {
        assert_eq!(name("name", "  Budi ").unwrap(), "Budi");
        assert!(name("name", "   ").is_err());
        assert!(name("name", &"x".repeat(101)).is_err());
    }
}
