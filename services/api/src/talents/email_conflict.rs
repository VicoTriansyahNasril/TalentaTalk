//! Email uniqueness without an oracle. Addresses are unique across organizations, so creating a
//! talent with an address used elsewhere must fail; the response must not tell *which* address
//! or organization, and every such conflict counts against a per-admin limit so enumeration is
//! slow and logged. Addresses of the admin's own organization are reported plainly.

use uuid::Uuid;

use crate::{
    auth::{extract::AuthUser, rate_limit},
    db::Tx,
    error::ApiError,
    state::AppState,
};

pub const OWN_ORG: &str = "Email sudah terdaftar di organisasi ini";
pub const UNUSABLE: &str = "Email tidak dapat dipakai";
pub const IMPORT_UNUSABLE: &str =
    "Sebagian email tidak dapat dipakai. Periksa kembali alamat email di berkas lalu unggah ulang.";
pub const MAX_CONFLICTS: u64 = 10;
pub const WINDOW_SECS: u64 = 60 * 60;
const BUCKET: &str = "email-conflict";

/// Lower-cased addresses among `emails` that belong to members of `org` (other than `except`).
pub async fn own_org_emails(
    tx: &mut Tx,
    org: Uuid,
    emails: &[String],
    except: Option<Uuid>,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT lower(u.email) FROM users u
         JOIN org_memberships m ON m.user_id = u.id AND m.organization_id = $1
         WHERE lower(u.email) = ANY ($2) AND ($3::uuid IS NULL OR u.id <> $3)",
    )
    .bind(org)
    .bind(emails)
    .bind(except)
    .fetch_all(&mut **tx)
    .await
}

/// Refuses (429) once this admin caused `MAX_CONFLICTS` cross-organization conflicts.
pub async fn check(state: &AppState, auth: &AuthUser) -> Result<(), ApiError> {
    rate_limit::blocked(state, BUCKET, &auth.user_id.to_string(), MAX_CONFLICTS).await
}

/// Records a conflict with an address outside the organization and returns the generic error.
pub async fn unusable(state: &AppState, auth: &AuthUser, message: &str) -> ApiError {
    tracing::warn!(user = %auth.user_id, "email conflict with another organization");
    rate_limit::record(state, BUCKET, &auth.user_id.to_string(), WINDOW_SECS).await;
    ApiError::Conflict(message.into())
}
