//! ES256 access tokens (15 minutes).

use std::time::Duration;

use anyhow::{Context, Result};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::ApiError;

pub const ACCESS_TTL: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    PlatformAdmin,
    OrgAdmin,
    Talent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    /// Active organization; `None` for platform administrators.
    pub oid: Option<Uuid>,
    pub role: Role,
    pub iat: i64,
    pub exp: i64,
}

pub struct JwtKeys {
    encoding: EncodingKey,
    decoding: DecodingKey,
}

/// Generates a fresh ES256 (P-256) key pair as `(PKCS#8 private PEM, SPKI public PEM)`.
/// Used by `talentatalk-api gen-jwt-key` and by tests (no key material lives in the repo).
pub fn generate_pem_pair() -> Result<(String, String)> {
    use aws_lc_rs::{
        encoding::{AsDer, PublicKeyX509Der},
        signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
    };
    let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING)
        .map_err(|_| anyhow::anyhow!("EC key generation failed"))?;
    let private = pair
        .to_pkcs8v1()
        .map_err(|_| anyhow::anyhow!("PKCS#8 encoding failed"))?;
    let public: PublicKeyX509Der<'static> = pair
        .public_key()
        .as_der()
        .map_err(|_| anyhow::anyhow!("SPKI encoding failed"))?;
    Ok((
        pem("PRIVATE KEY", private.as_ref()),
        pem("PUBLIC KEY", public.as_ref()),
    ))
}

fn pem(label: &str, der: &[u8]) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let b64 = STANDARD.encode(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for chunk in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(chunk).unwrap_or_default());
        out.push('\n');
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

impl JwtKeys {
    pub fn from_pem(private_pem: &str, public_pem: &str) -> Result<Self> {
        Ok(Self {
            encoding: EncodingKey::from_ec_pem(private_pem.as_bytes())
                .context("JWT_PRIVATE_KEY is not a valid EC PKCS#8 PEM")?,
            decoding: DecodingKey::from_ec_pem(public_pem.as_bytes())
                .context("JWT_PUBLIC_KEY is not a valid EC public key PEM")?,
        })
    }

    pub fn issue(&self, sub: Uuid, oid: Option<Uuid>, role: Role) -> Result<String> {
        self.issue_with_ttl(sub, oid, role, ACCESS_TTL.as_secs() as i64)
    }

    /// `ttl_secs` may be negative (tests).
    pub fn issue_with_ttl(&self, sub: Uuid, oid: Option<Uuid>, role: Role, ttl_secs: i64) -> Result<String> {
        let now = chrono::Utc::now().timestamp();
        let claims = Claims {
            sub,
            oid,
            role,
            iat: now,
            exp: now + ttl_secs,
        };
        jsonwebtoken::encode(&Header::new(Algorithm::ES256), &claims, &self.encoding)
            .context("failed to sign access token")
    }

    pub fn verify(&self, token: &str) -> Result<Claims, ApiError> {
        let mut validation = Validation::new(Algorithm::ES256);
        validation.leeway = 0;
        validation.set_required_spec_claims(&["exp", "sub"]);
        jsonwebtoken::decode::<Claims>(token, &self.decoding, &validation)
            .map(|data| data.claims)
            .map_err(|_| ApiError::Unauthorized)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn test_keys() -> JwtKeys {
        let (private, public) = generate_pem_pair().unwrap();
        JwtKeys::from_pem(&private, &public).unwrap()
    }

    #[test]
    fn keys_from_another_pair_do_not_verify() {
        let token = test_keys().issue(Uuid::now_v7(), None, Role::Talent).unwrap();
        assert!(matches!(test_keys().verify(&token), Err(ApiError::Unauthorized)));
    }

    #[test]
    fn issue_then_verify() {
        let keys = test_keys();
        let (sub, oid) = (Uuid::now_v7(), Some(Uuid::now_v7()));
        let claims = keys.verify(&keys.issue(sub, oid, Role::Talent).unwrap()).unwrap();
        assert_eq!((claims.sub, claims.oid, claims.role), (sub, oid, Role::Talent));
        assert_eq!(claims.exp - claims.iat, 900);
    }

    #[test]
    fn expired_token_is_unauthorized() {
        let keys = test_keys();
        let token = keys
            .issue_with_ttl(Uuid::now_v7(), None, Role::PlatformAdmin, -5)
            .unwrap();
        assert!(matches!(keys.verify(&token), Err(ApiError::Unauthorized)));
    }

    #[test]
    fn tampered_token_is_unauthorized() {
        let keys = test_keys();
        let token = keys.issue(Uuid::now_v7(), None, Role::OrgAdmin).unwrap();
        let mut parts: Vec<&str> = token.split('.').collect();
        let forged = keys.issue(Uuid::now_v7(), None, Role::PlatformAdmin).unwrap();
        let forged_payload = forged.split('.').nth(1).unwrap().to_owned();
        parts[1] = &forged_payload;
        let tampered = parts.join(".");
        // Signature of the original token over a different payload must not verify.
        let original_sig = token.split('.').nth(2).unwrap();
        let tampered = format!("{}.{}", tampered.rsplit_once('.').unwrap().0, original_sig);
        assert!(matches!(keys.verify(&tampered), Err(ApiError::Unauthorized)));
    }
}
