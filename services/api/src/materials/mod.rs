//! Learning materials: pronunciation items, exam sets/items, conversation topics and
//! interview questions.
//!
//! Ownership: `organization_id NULL` = global (platform-owned) content, readable by every
//! organization; otherwise the row belongs to one organization. An org admin manages their own
//! organization's rows and sees global rows read-only; a platform admin manages global rows
//! through the audited `db::platform` path. RLS enforces the same split in Postgres.
//!
//! Ordered lists (exam items of a set, interview questions of one owner) keep dense positions
//! 1..n. Every list mutation first takes [`lock_list`], so concurrent appends, deletes and
//! reorders of one list run one after another; reorders permute positions in one statement
//! (the unique constraints are DEFERRABLE) after [`check_permutation`].

pub mod exams;
pub mod import;
pub mod interview;
pub mod pronunciation;
pub mod topics;

use std::collections::HashSet;

use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::{extract::AuthUser, jwt::Role},
    db::{self, AuditEntry, Tx},
    error::ApiError,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(pronunciation::router())
        .merge(exams::router())
        .merge(topics::router())
        .merge(interview::router())
}

/// Declares a `text`-backed enum stored with a CHECK constraint, with import aliases.
macro_rules! text_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $value:literal $(| $alias:literal)*),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, sqlx::Type)]
        #[serde(rename_all = "snake_case")]
        #[sqlx(type_name = "text", rename_all = "snake_case")]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const VALUES: &'static [&'static str] = &[$($value),+];

            /// Parses the stored value or an Indonesian alias (case-insensitive, trimmed).
            pub fn parse(raw: &str) -> Option<Self> {
                let v = raw.trim().to_lowercase();
                $(if v == $value $(|| v == $alias)* { return Some(Self::$variant); })+
                None
            }

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $value),+ }
            }
        }
    };
}

text_enum! {
    /// Whether a row is global (platform-owned, read-only for organizations) or the caller's own.
    Scope { Global = "global", Organization = "organization" }
}

text_enum! {
    PronunciationKind { Phoneme = "phoneme" | "fonem", Word = "word" | "kata", Sentence = "sentence" | "kalimat" }
}

text_enum! {
    Difficulty { Easy = "easy" | "mudah", Medium = "medium" | "sedang", Hard = "hard" | "sulit" }
}

text_enum! {
    TopicLevel {
        Beginner = "beginner" | "pemula",
        Intermediate = "intermediate" | "menengah",
        Advanced = "advanced" | "mahir",
    }
}

/// SQL expression producing the `scope` column.
pub const SCOPE_SQL: &str = "CASE WHEN organization_id IS NULL THEN 'global' ELSE 'organization' END";

/// Owner of the rows a caller manages: `None` = global (platform admin), `Some(org)` = org admin.
pub type Owner = Option<Uuid>;

/// Which rows an admin list shows: own organization's and/or global.
#[derive(Debug, Clone, Copy)]
pub struct Visibility {
    /// Own organization to include (`None` = none).
    pub org: Option<Uuid>,
    pub global: bool,
}

impl Visibility {
    /// Org admins see their own rows plus global ones (narrowed by `scope`); platform admins
    /// manage only global content.
    pub fn for_admin(owner: Owner, scope: Option<Scope>) -> Self {
        match (owner, scope) {
            (None, _) => Self {
                org: None,
                global: true,
            },
            (Some(org), None) => Self {
                org: Some(org),
                global: true,
            },
            (Some(org), Some(Scope::Organization)) => Self {
                org: Some(org),
                global: false,
            },
            (Some(_), Some(Scope::Global)) => Self {
                org: None,
                global: true,
            },
        }
    }

    /// Predicate over `organization_id` using two bind parameters (`$org`, `$global`).
    pub fn sql(org_param: u8, global_param: u8) -> String {
        format!(
            "((organization_id IS NULL AND ${global_param}::bool) OR organization_id = ${org_param}::uuid)"
        )
    }
}

/// An admin's write transaction plus who and what it acts for.
pub struct Ctx {
    pub tx: Tx,
    pub owner: Owner,
    pub actor: Uuid,
}

/// Opens the caller's material-management transaction: org admin → `db::scoped` (own
/// organization), platform admin → `db::platform` (global content, audited). Talents: 403.
pub async fn begin(state: &AppState, auth: &AuthUser) -> Result<Ctx, ApiError> {
    match auth.role {
        Role::OrgAdmin => {
            let org = auth.require_org_admin()?;
            Ok(Ctx {
                tx: db::scoped(&state.db, auth).await?,
                owner: Some(org),
                actor: auth.user_id,
            })
        }
        Role::PlatformAdmin => Ok(Ctx {
            tx: db::platform(&state.db, Some(auth.user_id)).await?,
            owner: None,
            actor: auth.user_id,
        }),
        Role::Talent => Err(ApiError::Forbidden),
    }
}

impl Ctx {
    pub async fn audit(
        &mut self,
        action: &str,
        target_type: &str,
        target_id: Option<Uuid>,
        metadata: Value,
    ) -> Result<(), ApiError> {
        db::audit(
            &mut self.tx,
            AuditEntry {
                org: self.owner,
                actor: Some(self.actor),
                action,
                target_type,
                target_id,
                metadata,
            },
        )
        .await
        .map_err(Into::into)
    }

    pub async fn commit(self) -> Result<(), ApiError> {
        self.tx.commit().await.map_err(Into::into)
    }
}

/// Serializes every mutation of one ordered list for the rest of the transaction.
pub async fn lock_list(tx: &mut Tx, list: &str, key: Option<Uuid>) -> Result<(), ApiError> {
    let key = format!(
        "{list}:{}",
        key.map_or_else(|| "global".to_owned(), |k| k.to_string())
    );
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(key)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub const STALE_ORDER: &str = "Urutan sudah berubah, muat ulang";

/// A reorder must name every current member exactly once; anything else means the client's
/// view is stale (409).
pub fn check_permutation(current: &[Uuid], ids: &[Uuid]) -> Result<(), ApiError> {
    let wanted: HashSet<&Uuid> = ids.iter().collect();
    let have: HashSet<&Uuid> = current.iter().collect();
    if wanted.len() != ids.len() || ids.len() != current.len() || wanted != have {
        return Err(ApiError::Conflict(STALE_ORDER.into()));
    }
    Ok(())
}

/// One ordered list: `table` rows matching `filter` (an SQL predicate over `$1`, the list key).
/// Both are compile-time constants, never user input.
#[derive(Debug, Clone, Copy)]
pub struct List {
    pub table: &'static str,
    pub filter: &'static str,
    pub key: Option<Uuid>,
}

impl List {
    /// Takes the list lock; every other method assumes it is held.
    pub async fn lock(&self, tx: &mut Tx) -> Result<(), ApiError> {
        lock_list(tx, self.table, self.key).await
    }

    /// Position for an appended row (`max + 1`).
    pub async fn next_position(&self, tx: &mut Tx) -> Result<i32, ApiError> {
        let next: i32 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT (coalesce(max(position), 0) + 1)::int FROM {} WHERE {}",
            self.table, self.filter
        )))
        .bind(self.key)
        .fetch_one(&mut **tx)
        .await?;
        Ok(next)
    }

    /// Closes the gap left by a deleted row at `removed`.
    pub async fn compact(&self, tx: &mut Tx, removed: i32) -> Result<(), ApiError> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {} SET position = position - 1 WHERE {} AND position > $2",
            self.table, self.filter
        )))
        .bind(self.key)
        .bind(removed)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    /// Validates `ids` against the current members (409 when stale) and permutes positions in
    /// one statement (the unique constraint is checked at the end of the statement).
    pub async fn reorder(&self, tx: &mut Tx, ids: &[Uuid]) -> Result<(), ApiError> {
        let current: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT id FROM {} WHERE {} ORDER BY position",
            self.table, self.filter
        )))
        .bind(self.key)
        .fetch_all(&mut **tx)
        .await?;
        check_permutation(&current, ids)?;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} t SET position = o.ord::int, updated_at = now()
             FROM unnest($2::uuid[]) WITH ORDINALITY AS o(id, ord)
             WHERE t.id = o.id AND {filter} AND t.position <> o.ord::int",
            table = self.table,
            filter = self.filter
        )))
        .bind(self.key)
        .bind(ids)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }
}

/// Body of `PUT …/order`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ReorderRequest {
    /// Every id of the list, in the new order.
    pub ids: Vec<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_parse_values_and_aliases() {
        assert_eq!(PronunciationKind::parse(" Kata "), Some(PronunciationKind::Word));
        assert_eq!(Difficulty::parse("HARD"), Some(Difficulty::Hard));
        assert_eq!(TopicLevel::parse("menengah"), Some(TopicLevel::Intermediate));
        assert_eq!(PronunciationKind::parse("paragraph"), None);
        assert_eq!(Difficulty::Easy.as_str(), "easy");
    }

    #[test]
    fn permutation_must_match_exactly() {
        let (a, b, c) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        assert!(check_permutation(&[a, b], &[b, a]).is_ok());
        assert!(check_permutation(&[a, b], &[a]).is_err());
        assert!(check_permutation(&[a, b], &[a, b, c]).is_err());
        assert!(check_permutation(&[a, b], &[a, a]).is_err());
        assert!(check_permutation(&[a, b], &[a, c]).is_err());
    }

    #[test]
    fn visibility_for_admins() {
        let org = Uuid::now_v7();
        let v = Visibility::for_admin(None, Some(Scope::Organization));
        assert!(v.global && v.org.is_none());
        let v = Visibility::for_admin(Some(org), None);
        assert!(v.global && v.org == Some(org));
        let v = Visibility::for_admin(Some(org), Some(Scope::Organization));
        assert!(!v.global && v.org == Some(org));
    }
}
