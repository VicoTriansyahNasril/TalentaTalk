//! `POST /v1/conversations/{id}/turns` — a typed or spoken user turn; the reply is produced by
//! the `conversation.reply` job and pushed over the realtime socket.

use axum::{
    Json,
    extract::{Multipart, Path, State},
    http::StatusCode,
};
use serde_json::json;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    ConversationStatus, MAX_TURN_AUDIO_BYTES, MAX_TURN_AUDIO_MS, MAX_TURN_TEXT, MAX_USER_TURNS, REPLY_JOB,
    TURN_LIMIT, audio as turn_audio,
    turns::{self, ConversationTurn, TurnInput, TurnRole, TurnStatus},
};
use crate::{
    audio::{self, AudioError, WAV_MIME},
    auth::{extract::AuthUser, rate_limit},
    db,
    error::{ApiError, FieldError},
    practice::attempts::practising_org,
    state::AppState,
};

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct SubmitTurnForm {
    /// Typed answer, 1–1000 characters. Send either `text` or `audio`.
    text: Option<String>,
    /// WAV, PCM 16-bit mono, 8–48 kHz, 0.3–60 s, at most 2 MB.
    #[schema(value_type = Option<String>, format = Binary)]
    audio: Option<Vec<u8>>,
}

enum Content {
    Text(String),
    Audio { bytes: Vec<u8>, duration_ms: u32 },
}

async fn read_form(mut multipart: Multipart) -> Result<(Option<String>, Option<Vec<u8>>), ApiError> {
    let (mut text, mut audio) = (None, None);
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| ApiError::BadRequest("invalid multipart body".into()))?
    {
        match field.name() {
            Some("text") => {
                text = Some(
                    field
                        .text()
                        .await
                        .map_err(|_| ApiError::BadRequest("invalid text field".into()))?,
                );
            }
            Some("audio") => {
                let mut bytes = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|_| ApiError::PayloadTooLarge)? {
                    bytes.extend_from_slice(&chunk);
                    if bytes.len() > MAX_TURN_AUDIO_BYTES {
                        return Err(ApiError::PayloadTooLarge);
                    }
                }
                audio = Some(bytes);
            }
            _ => {}
        }
    }
    Ok((text, audio))
}

fn validate(text: Option<String>, audio: Option<Vec<u8>>) -> Result<Content, ApiError> {
    let text = text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    match (text, audio) {
        (Some(_), Some(_)) => Err(ApiError::field("text", "Kirim teks atau rekaman, bukan keduanya")),
        (None, None) => Err(ApiError::field("text", "Tulis jawaban atau kirim rekaman")),
        (Some(t), None) if t.chars().count() > MAX_TURN_TEXT => {
            Err(ApiError::field("text", "Maksimal 1000 karakter"))
        }
        (Some(t), None) => Ok(Content::Text(t)),
        (None, Some(bytes)) => match audio::inspect_wav_max(&bytes, MAX_TURN_AUDIO_MS) {
            Ok(info) => Ok(Content::Audio {
                bytes,
                duration_ms: info.duration_ms,
            }),
            Err(AudioError::TooLong) => Err(ApiError::field("audio", "Rekaman maksimal 60 detik")),
            Err(err) => Err(ApiError::Validation(vec![FieldError::new(
                "audio",
                err.message(),
            )])),
        },
    }
}

/// Sends the talent's next message (typed `text` or recorded `audio`); answers 202 with the
/// queued turn. The reply arrives over `/v1/ws` (`conversation.*` events) and in the session.
#[utoipa::path(
    operation_id = "submit_conversation_turn",
    post, path = "/v1/conversations/{id}/turns", tag = "conversation", security(("bearer" = [])),
    params(("id" = Uuid, Path)),
    request_body(content_type = "multipart/form-data", content = SubmitTurnForm),
    responses(
        (status = 202, body = ConversationTurn),
        (status = 403, body = crate::error::Problem),
        (status = 404, body = crate::error::Problem),
        (status = 409, body = crate::error::Problem, description = "Sesi selesai, balasan belum selesai, atau batas giliran"),
        (status = 413, body = crate::error::Problem),
        (status = 422, body = crate::error::Problem),
        (status = 429, body = crate::error::Problem),
    )
)]
pub async fn submit(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    multipart: Multipart,
) -> Result<(StatusCode, Json<ConversationTurn>), ApiError> {
    let org = practising_org(&auth)?;
    rate_limit::hit(&state, "conversation", &auth.user_id.to_string(), TURN_LIMIT, 60).await?;
    let (text, audio) = read_form(multipart).await?;
    let content = validate(text, audio)?;

    let mut tx = db::scoped(&state.db, &auth).await?;
    let status: ConversationStatus = sqlx::query_scalar(
        "SELECT status FROM conversation_sessions WHERE id = $1 AND user_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(auth.user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    if status != ConversationStatus::Active {
        return Err(ApiError::Conflict("Sesi sudah selesai".into()));
    }
    let (pending, user_turns): (bool, i64) = sqlx::query_as(
        "SELECT coalesce(bool_or(status IN ('queued', 'processing')), false), count(*)
         FROM conversation_turns WHERE session_id = $1 AND role = 'user'",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if pending {
        return Err(ApiError::Conflict("Tunggu balasan sebelumnya".into()));
    }
    if user_turns >= MAX_USER_TURNS {
        return Err(ApiError::Conflict(
            "Batas giliran tercapai, akhiri sesi untuk melihat ringkasan".into(),
        ));
    }
    let mut upload = None;
    let turn = match &content {
        Content::Text(text) => {
            turns::insert(
                &mut tx,
                id,
                org,
                auth.user_id,
                TurnRole::User,
                Some(TurnInput::Text),
                TurnStatus::Queued,
                text,
                None,
                None,
                None,
            )
            .await?
        }
        Content::Audio { bytes, duration_ms } => {
            let turn = turns::insert(
                &mut tx,
                id,
                org,
                auth.user_id,
                TurnRole::User,
                Some(TurnInput::Audio),
                TurnStatus::Queued,
                "",
                None,
                Some(i32::try_from(*duration_ms).unwrap_or(i32::MAX)),
                None,
            )
            .await?;
            upload = Some(
                turn_audio::put(&mut tx, &state.store, turn.id, org, auth.user_id, WAV_MIME, bytes).await?,
            );
            turn
        }
    };
    sqlx::query("INSERT INTO jobs (organization_id, kind, payload) VALUES ($1, $2, $3)")
        .bind(org)
        .bind(REPLY_JOB)
        .bind(json!({ "session_id": id, "turn_id": turn.id, "user_id": auth.user_id }))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    if let Some(upload) = upload {
        upload.keep();
    }
    state.jobs_wake.notify_one();
    Ok((StatusCode::ACCEPTED, Json(turn)))
}
