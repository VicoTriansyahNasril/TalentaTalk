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
        JwtKeys::from_pem(
            include_str!("../../tests/fixtures/jwt-test-key.pem"),
            include_str!("../../tests/fixtures/jwt-test-pub.pem"),
        )
        .unwrap()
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
