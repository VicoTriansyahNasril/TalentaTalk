//! Conversation practice and mock interviews (M5).

pub mod ai;
pub mod turns;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum ConversationKind {
    /// Free conversation about a professional topic.
    Conversation,
    /// Mock job interview over the organization's interview questions.
    Interview,
}
