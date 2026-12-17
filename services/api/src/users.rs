//! Creating users together with their organization membership.

use uuid::Uuid;

use crate::{
    db::Tx,
    error::{ApiError, is_unique_violation},
};

pub struct NewMember<'a> {
    pub organization_id: Uuid,
    pub role: &'a str,
    pub name: &'a str,
    pub email: &'a str,
    pub password_hash: &'a str,
}

/// Inserts the user and membership. The id is generated here, so no `RETURNING` is needed
/// (under RLS a row is only readable once its membership exists).
pub async fn create_member(tx: &mut Tx, member: NewMember<'_>) -> Result<Uuid, ApiError> {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO users (id, email, name, password_hash) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(member.email)
        .bind(member.name)
        .bind(member.password_hash)
        .execute(&mut **tx)
        .await
        .map_err(|e| {
            if is_unique_violation(&e) {
                ApiError::Conflict("Email sudah terdaftar".into())
            } else {
                e.into()
            }
        })?;
    sqlx::query("INSERT INTO org_memberships (organization_id, user_id, role) VALUES ($1, $2, $3::org_role)")
        .bind(member.organization_id)
        .bind(id)
        .bind(member.role)
        .execute(&mut **tx)
        .await?;
    Ok(id)
}
