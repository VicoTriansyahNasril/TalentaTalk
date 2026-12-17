//! Argon2id password hashing (PHC strings, compatible with other Argon2id implementations).

use anyhow::{Context, Result, anyhow};
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};

use crate::error::FieldError;

pub const MIN_LEN: usize = 8;
pub const MAX_LEN: usize = 128;

/// Hashes on the blocking pool: Argon2 is deliberately CPU and memory heavy.
pub async fn hash(password: String) -> Result<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
            .map_err(|e| anyhow!("argon2 hash failed: {e}"))
    })
    .await
    .context("hash task panicked")?
}

/// Returns `Ok(false)` for a wrong password; `Err` only for malformed hashes.
pub async fn verify(password: String, phc: String) -> Result<bool> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&phc).map_err(|e| anyhow!("invalid password hash: {e}"))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .context("verify task panicked")?
}

/// Length policy (characters, not bytes).
pub fn validate(field: &str, password: &str) -> Result<(), FieldError> {
    let len = password.chars().count();
    if len < MIN_LEN {
        Err(FieldError::new(field, format!("Minimal {MIN_LEN} karakter")))
    } else if len > MAX_LEN {
        Err(FieldError::new(field, format!("Maksimal {MAX_LEN} karakter")))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn hash_then_verify_roundtrip() {
        let phc = hash("rahasia-123".into()).await.unwrap();
        assert!(phc.starts_with("$argon2id$v=19$"));
        assert!(verify("rahasia-123".into(), phc).await.unwrap());
    }

    #[tokio::test]
    async fn wrong_password_fails() {
        let phc = hash("rahasia-123".into()).await.unwrap();
        assert!(!verify("salah-sekali".into(), phc).await.unwrap());
    }

    #[test]
    fn rejects_short_and_long() {
        assert!(validate("password", "1234567").is_err());
        assert!(validate("password", "12345678").is_ok());
        assert!(validate("password", &"x".repeat(129)).is_err());
        assert_eq!(
            validate("new_password", "short").unwrap_err().field,
            "new_password"
        );
    }
}
