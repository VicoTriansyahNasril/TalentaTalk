//! Event payloads pushed over `GET /v1/ws` (JSON objects tagged by `type`).

use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{conversation::turns::ConversationTurn, practice::attempts::AttemptStatus};

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(tag = "type")]
pub enum RealtimeEvent {
    /// A pronunciation attempt (practice or exam answer) was scored or failed.
    #[serde(rename = "attempt.updated")]
    AttemptUpdated {
        attempt_id: Uuid,
        status: AttemptStatus,
        score: Option<f32>,
    },
    /// An exam or placement session finished scoring (re-read it for the result).
    #[serde(rename = "exam_session.completed")]
    ExamSessionCompleted { session_id: Uuid },
    /// A spoken user turn was transcribed.
    #[serde(rename = "conversation.transcript")]
    ConversationTranscript {
        session_id: Uuid,
        turn: ConversationTurn,
    },
    /// Next piece of the assistant reply to user turn `reply_to`.
    #[serde(rename = "conversation.delta")]
    ConversationDelta {
        session_id: Uuid,
        reply_to: Uuid,
        delta: String,
    },
    /// The reply stream broke and will be retried: drop the partial text.
    #[serde(rename = "conversation.reset")]
    ConversationReset { session_id: Uuid, reply_to: Uuid },
    /// The reply is complete: the user turn (with feedback) and the stored assistant turn.
    #[serde(rename = "conversation.reply")]
    ConversationReply {
        session_id: Uuid,
        user_turn: ConversationTurn,
        assistant_turn: ConversationTurn,
    },
    /// The user turn failed for good (`turn.error_code`).
    #[serde(rename = "conversation.failed")]
    ConversationFailed {
        session_id: Uuid,
        turn: ConversationTurn,
    },
    /// The session summary is ready.
    #[serde(rename = "conversation.completed")]
    ConversationCompleted { session_id: Uuid },
}
