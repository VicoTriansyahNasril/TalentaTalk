//! Pronunciation practice: talents upload recordings of catalog items, the job runner scores
//! them through the AI service, and the app polls the attempt for per-phoneme feedback.
//!
//! An attempt belongs to one user in one organization; RLS admits only that user
//! (`organization_id = app.org_id AND user_id = app.user_id`), and every query also filters on
//! the caller explicitly. Another user's attempt is a 404.

pub mod attempts;
pub mod audio_store;
pub mod score_job;

use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    attempts::router()
}
