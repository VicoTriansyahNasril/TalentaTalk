//! Conversation practice and mock interviews (M5, design §5.5).
//!
//! A session snapshots its topic or interview questions at start and opens with a templated
//! assistant turn. Each user turn (typed or spoken) is answered by the `conversation.reply` job:
//! transcription (spoken turns), then a streamed LLM reply pushed over the realtime socket, then
//! grammar feedback stored on the user turn. Ending a session queues `conversation.summary`.
//!
//! Sessions, turns and audio belong to one user in one organization; RLS admits only that user
//! and every query also filters `user_id`. Another user's session is a 404.

pub mod ai;
pub mod audio;
pub mod reply_job;
pub mod sessions;
pub mod submit;
pub mod summary_job;
pub mod turns;

use axum::Router;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::state::AppState;

pub const REPLY_JOB: &str = "conversation.reply";
pub const SUMMARY_JOB: &str = "conversation.summary";
/// `model_version` of the templated opening turn.
pub const TEMPLATE_MODEL: &str = "template-v1";
/// Spoken turns: at most 60 s; 16 kHz PCM16 mono is 1.92 MB.
pub const MAX_TURN_AUDIO_MS: u32 = 60_000;
pub const MAX_TURN_AUDIO_BYTES: usize = 2_000_000;
pub const MAX_TURN_TEXT: usize = 1000;
/// User turns per session.
pub const MAX_USER_TURNS: i64 = 20;
/// Turn submissions per user per minute.
pub const TURN_LIMIT: u64 = 20;

pub fn router() -> Router<AppState> {
    sessions::router()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum ConversationKind {
    /// Free conversation about a professional topic.
    Conversation,
    /// Mock job interview over the organization's interview questions.
    Interview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum ConversationStatus {
    /// Turns can be sent.
    Active,
    /// Ended by the talent; the summary is being produced.
    Summarizing,
    /// Report available.
    Completed,
}
