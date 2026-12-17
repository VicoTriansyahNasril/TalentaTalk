//! `/v1/pronunciation/attempts*` — upload a recording, poll its score, list history, download
//! the recording.

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json as SqlJson;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::audio_store;
use crate::{
    audio::{self, MAX_AUDIO_BYTES, WAV_MIME, WavInfo},
    auth::{extract::AuthUser, jwt::Role, rate_limit},
    db::{self, Tx},
    error::{ApiError, FieldError},
    materials::PronunciationKind,
    pagination::{Page, clamp_limit},
    scoring::PhonemeScore,
    state::AppState,
};

/// Job kind handled by [`super::score_job`].
pub const SCORE_JOB: &str = "pronunciation.score";
/// Submissions per user per minute.
pub const SUBMIT_LIMIT: u64 = 20;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/pronunciation/attempts",
            get(list)
                .post(submit)
                .layer(DefaultBodyLimit::max(MAX_AUDIO_BYTES + 64 * 1024)),
        )
        .route("/pronunciation/attempts/{id}", get(detail))
        .route("/pronunciation/attempts/{id}/audio", get(download_audio))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum AttemptStatus {
    Queued,
    Processing,
    Done,
    Failed,
}

/// Why an attempt failed: unreadable audio, AI service down for too long, or repeated errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum AttemptError {
    AudioInvalid,
    AiUnavailable,
    ScoringFailed,
}

impl AttemptError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AudioInvalid => "audio_invalid",
            Self::AiUnavailable => "ai_unavailable",
            Self::ScoringFailed => "scoring_failed",
        }
    }
}

/// One practice attempt. Score fields are set once `status` is `done`.
#[derive(Debug, Serialize, ToSchema)]
pub struct Attempt {
    pub id: Uuid,
    /// `null` when the item was deleted later (the target snapshot stays).
    pub item_id: Option<Uuid>,
    pub kind: PronunciationKind,
    pub target_text: String,
    pub target_ipa: String,
    pub status: AttemptStatus,
    /// 0–100, one decimal.
    pub score: Option<f32>,
    pub spoken_ipa: Option<String>,
    pub phonemes: Option<Vec<PhonemeScore>>,
    pub model_version: Option<String>,
    pub error_code: Option<AttemptError>,
    pub duration_ms: i32,
    pub created_at: DateTime<Utc>,
    pub scored_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct AttemptRow {
    id: Uuid,
    item_id: Option<Uuid>,
    kind: PronunciationKind,
    target_text: String,
    target_ipa: String,
    status: AttemptStatus,
    score: Option<f32>,
    spoken_ipa: Option<String>,
    phonemes: Option<SqlJson<Vec<PhonemeScore>>>,
    model_version: Option<String>,
    error_code: Option<AttemptError>,
    duration_ms: i32,
    created_at: DateTime<Utc>,
    scored_at: Option<DateTime<Utc>>,
}

impl From<AttemptRow> for Attempt {
    fn from(r: AttemptRow) -> Self {
        Self {
            id: r.id,
            item_id: r.item_id,
            kind: r.kind,
            target_text: r.target_text,
            target_ipa: r.target_ipa,
            status: r.status,
            score: r.score,
            spoken_ipa: r.spoken_ipa,
            phonemes: r.phonemes.map(|p| p.0),
            model_version: r.model_version,
            error_code: r.error_code,
            duration_ms: r.duration_ms,
            created_at: r.created_at,
            scored_at: r.scored_at,
        }
    }
}

const COLUMNS: &str = "id, item_id, kind, target_text, target_ipa, status, score, spoken_ipa, phonemes,
     model_version, error_code, duration_ms, created_at, scored_at";

/// The caller's own attempt.
pub async fn find(tx: &mut Tx, id: Uuid, user: Uuid) -> Result<Option<Attempt>, sqlx::Error> {
    let row: Option<AttemptRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM pronunciation_attempts WHERE id = $1 AND user_id = $2"
    )))
    .bind(id)
    .bind(user)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(Attempt::from))
}

/// The caller's own attempts with these ids (any order).
pub(crate) async fn find_many(tx: &mut Tx, ids: &[Uuid], user: Uuid) -> Result<Vec<Attempt>, sqlx::Error> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<AttemptRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM pronunciation_attempts WHERE id = ANY($1) AND user_id = $2"
    )))
    .bind(ids)
    .bind(user)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows.into_iter().map(Attempt::from).collect())
}

/// Practising needs an organization (talents and org admins); platform admins have none.
pub(crate) fn practising_org(auth: &AuthUser) -> Result<Uuid, ApiError> {
    match (auth.role, auth.org_id) {
        (Role::Talent | Role::OrgAdmin, Some(org)) => Ok(org),
        _ => Err(ApiError::Forbidden),
    }
}

/// Where an attempt comes from: free practice or an exam answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    Practice,
    Exam,
}

impl Origin {
    fn as_str(self) -> &'static str {
        match self {
            Self::Practice => "practice",
            Self::Exam => "exam",
        }
    }
}

/// What is being pronounced (snapshotted into the attempt).
pub(crate) struct Target<'a> {
    pub item_id: Option<Uuid>,
    pub kind: PronunciationKind,
    pub text: &'a str,
    pub ipa: &'a str,
    pub origin: Origin,
}

/// Checks the uploaded WAV; pushes a field error for `audio` when missing or invalid.
pub(crate) fn validate_audio(
    audio: Option<Vec<u8>>,
    errors: &mut Vec<FieldError>,
) -> Option<(WavInfo, Vec<u8>)> {
    match audio {
        None => {
            errors.push(FieldError::new("audio", "Rekaman wajib diunggah"));
            None
        }
        Some(bytes) => match audio::inspect_wav(&bytes) {
            Ok(info) => Some((info, bytes)),
            Err(err) => {
                errors.push(FieldError::new("audio", err.message()));
                None
            }
        },
    }
}

/// Inserts a queued attempt, its audio and its scoring job in the caller's transaction.
/// The caller commits and then wakes the runner (`state.jobs_wake`).
pub(crate) async fn enqueue(
    tx: &mut Tx,
    org: Uuid,
    user: Uuid,
    target: &Target<'_>,
    info: &WavInfo,
    audio: &[u8],
    store: &std::sync::Arc<dyn crate::storage::ObjectStore>,
) -> Result<(Attempt, crate::storage::Upload), audio_store::AudioError> {
    let row: AttemptRow = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO pronunciation_attempts
           (organization_id, user_id, item_id, kind, target_text, target_ipa, duration_ms, origin)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING {COLUMNS}"
    )))
    .bind(org)
    .bind(user)
    .bind(target.item_id)
    .bind(target.kind)
    .bind(target.text)
    .bind(target.ipa)
    .bind(i32::try_from(info.duration_ms).unwrap_or(i32::MAX))
    .bind(target.origin.as_str())
    .fetch_one(&mut **tx)
    .await?;
    let upload = audio_store::put(tx, store, row.id, org, user, WAV_MIME, audio).await?;
    sqlx::query("INSERT INTO jobs (organization_id, kind, payload) VALUES ($1, $2, $3)")
        .bind(org)
        .bind(SCORE_JOB)
        .bind(json!({ "attempt_id": row.id, "user_id": user }))
        .execute(&mut **tx)
        .await?;
    Ok((row.into(), upload))
}

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct SubmitAttemptForm {
    /// Pronunciation item from the catalog.
    item_id: Uuid,
    /// WAV, PCM 16-bit mono, 8–48 kHz, 0.3–15 s, at most 1.5 MB.
    #[schema(value_type = String, format = Binary)]
    audio: Vec<u8>,
}

/// Upload a recording for a catalog item; scoring runs in the background (poll the attempt).
#[utoipa::path(
    operation_id = "submit_pronunciation_attempt",
    post, path = "/v1/pronunciation/attempts", tag = "practice", security(("bearer" = [])),
    request_body(content_type = "multipart/form-data", content = SubmitAttemptForm),
    responses(
        (status = 202, body = Attempt),
        (status = 403, body = crate::error::Problem),
        (status = 404, body = crate::error::Problem, description = "Item tidak ada atau tidak terlihat"),
        (status = 413, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
        (status = 429, body = crate::error::Problem),
    )
)]
pub async fn submit(
    State(state): State<AppState>,
    auth: AuthUser,
    multipart: Multipart,
) -> Result<(StatusCode, Json<Attempt>), ApiError> {
    let org = practising_org(&auth)?;
    rate_limit::hit(
        &state,
        "pronunciation",
        &auth.user_id.to_string(),
        SUBMIT_LIMIT,
        60,
    )
    .await?;

    let (item_id, audio) = read_form(multipart).await?;
    let mut errors = Vec::new();
    let item_id = match item_id.as_deref().map(str::trim).map(Uuid::parse_str) {
        Some(Ok(id)) => Some(id),
        Some(Err(_)) => {
            errors.push(FieldError::new("item_id", "Item tidak valid"));
            None
        }
        None => {
            errors.push(FieldError::new("item_id", "Wajib diisi"));
            None
        }
    };
    let audio = validate_audio(audio, &mut errors);
    let (Some(item_id), Some((info, audio)), true) = (item_id, audio, errors.is_empty()) else {
        return Err(ApiError::Validation(errors));
    };

    let mut tx = db::scoped(&state.db, &auth).await?;
    let item: (PronunciationKind, String, String) = sqlx::query_as(
        "SELECT kind, text, ipa FROM pronunciation_items
         WHERE id = $1 AND (organization_id IS NULL OR organization_id = $2)",
    )
    .bind(item_id)
    .bind(org)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;

    let (attempt, upload) = enqueue(
        &mut tx,
        org,
        auth.user_id,
        &Target {
            item_id: Some(item_id),
            kind: item.0,
            text: &item.1,
            ipa: &item.2,
            origin: Origin::Practice,
        },
        &info,
        &audio,
        &state.store,
    )
    .await?;
    tx.commit().await?;
    upload.keep();
    state.jobs_wake.notify_one();
    Ok((StatusCode::ACCEPTED, Json(attempt)))
}

/// Reads `item_id` and `audio`; a body over the limit is 413.
pub(crate) async fn read_form(
    mut multipart: Multipart,
) -> Result<(Option<String>, Option<Vec<u8>>), ApiError> {
    let mut item_id = None;
    let mut audio = None;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| ApiError::BadRequest("invalid multipart body".into()))?
    {
        match field.name() {
            Some("item_id") => {
                item_id = Some(
                    field
                        .text()
                        .await
                        .map_err(|_| ApiError::BadRequest("invalid item_id field".into()))?,
                );
            }
            Some("audio") => {
                let mut bytes = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|_| ApiError::PayloadTooLarge)? {
                    bytes.extend_from_slice(&chunk);
                    if bytes.len() > MAX_AUDIO_BYTES {
                        return Err(ApiError::PayloadTooLarge);
                    }
                }
                audio = Some(bytes);
            }
            _ => {}
        }
    }
    Ok((item_id, audio))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AttemptQuery {
    /// Only attempts for this item.
    pub item_id: Option<Uuid>,
    /// Id of the last attempt of the previous page.
    pub cursor: Option<Uuid>,
    /// 1–100, default 20.
    pub limit: Option<i64>,
}

/// The caller's own practice attempts, newest first (exam answers are listed per session).
#[utoipa::path(
    operation_id = "list_pronunciation_attempts",
    get, path = "/v1/pronunciation/attempts", tag = "practice", security(("bearer" = [])),
    params(AttemptQuery),
    responses((status = 200, body = Page<Attempt>), (status = 403, body = crate::error::Problem))
)]
pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<AttemptQuery>,
) -> Result<Json<Page<Attempt>>, ApiError> {
    practising_org(&auth)?;
    let limit = clamp_limit(q.limit);
    let mut tx = db::scoped(&state.db, &auth).await?;
    let rows: Vec<AttemptRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM pronunciation_attempts
         WHERE user_id = $1 AND origin = 'practice'
           AND ($2::uuid IS NULL OR item_id = $2)
           AND ($3::uuid IS NULL OR id < $3)
         ORDER BY id DESC LIMIT $4"
    )))
    .bind(auth.user_id)
    .bind(q.item_id)
    .bind(q.cursor)
    .bind(limit + 1)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let rows: Vec<Attempt> = rows.into_iter().map(Attempt::from).collect();
    Ok(Json(Page::from_rows(rows, limit, |a| a.id)))
}

/// One own attempt (poll until `status` is `done` or `failed`).
#[utoipa::path(
    operation_id = "get_pronunciation_attempt",
    get, path = "/v1/pronunciation/attempts/{id}", tag = "practice", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses((status = 200, body = Attempt), (status = 404, body = crate::error::Problem))
)]
pub async fn detail(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Attempt>, ApiError> {
    practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let attempt = find(&mut tx, id, auth.user_id).await?.ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(Json(attempt))
}

/// The original recording of one own attempt.
#[utoipa::path(
    operation_id = "get_pronunciation_attempt_audio",
    get, path = "/v1/pronunciation/attempts/{id}/audio", tag = "practice", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, content_type = "audio/wav", body = Vec<u8>),
        (status = 404, body = crate::error::Problem)
    )
)]
pub async fn download_audio(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<Response, ApiError> {
    practising_org(&auth)?;
    let mut tx = db::scoped(&state.db, &auth).await?;
    let audio = audio_store::get(&mut tx, state.store.as_ref(), id, auth.user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok((
        [
            (header::CONTENT_TYPE, audio.mime_type),
            (header::CACHE_CONTROL, "private, no-store".to_owned()),
        ],
        audio.data,
    )
        .into_response())
}
