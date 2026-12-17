//! `AuthUser` extractor: validates the bearer access token.

use axum::{extract::FromRequestParts, http::request::Parts};
use uuid::Uuid;

use super::jwt::Role;
use crate::{error::ApiError, state::AppState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub org_id: Option<Uuid>,
    pub role: Role,
}

impl AuthUser {
    /// Org administrators only; returns their organization.
    pub fn require_org_admin(&self) -> Result<Uuid, ApiError> {
        match (self.role, self.org_id) {
            (Role::OrgAdmin, Some(org)) => Ok(org),
            _ => Err(ApiError::Forbidden),
        }
    }

    pub fn require_platform_admin(&self) -> Result<(), ApiError> {
        if self.role == Role::PlatformAdmin {
            Ok(())
        } else {
            Err(ApiError::Forbidden)
        }
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or(ApiError::Unauthorized)?;
        let token = header
            .strip_prefix("Bearer ")
            .or_else(|| header.strip_prefix("bearer "))
            .ok_or(ApiError::Unauthorized)?;
        let claims = state.jwt.verify(token.trim())?;
        Ok(Self {
            user_id: claims.sub,
            org_id: claims.oid,
            role: claims.role,
        })
    }
}
