//! Progress of one user (statistics and the unified history), for the user and for the org
//! admins of the user's organization, plus the organization analytics overview.
//!
//! Admin reads rely on the `*_org_admin_read` policies (migration `..._admin_read.sql`); every
//! query still filters `organization_id` and `user_id` explicitly.

pub mod analytics;
pub mod history;
pub mod routes;
pub mod stats;

pub use routes::router;

/// Time zone of the day buckets (activity per day, streaks).
pub const TIME_ZONE: &str = "Asia/Jakarta";
