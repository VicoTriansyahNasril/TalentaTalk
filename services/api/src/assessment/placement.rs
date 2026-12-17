//! `/v1/placement*` — the onboarding pre-test that sets a talent's starting level.

use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
}
