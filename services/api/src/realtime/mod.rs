//! Realtime push (design §5.4 step 5, §5.5): events are published to a per-user Redis channel
//! and forwarded to that user's open WebSockets (`GET /v1/ws`) by whichever API instance holds
//! the socket. Events are hints: every state they announce is also readable over REST, so
//! publishing is best effort and clients re-read after (re)connecting.

pub mod events;
pub mod ws;

use std::sync::Arc;

use redis::{AsyncCommands, aio::ConnectionManager};
use tokio::sync::OnceCell;
use uuid::Uuid;

pub use self::events::{RealtimeEvent, RealtimeEvent as Event};
use crate::state::AppState;

/// Lazily connected, auto-reconnecting publisher connection shared by the whole process.
#[derive(Clone, Default)]
pub struct Publisher {
    conn: Arc<OnceCell<ConnectionManager>>,
}

impl Publisher {
    /// The process-wide Redis connection (multiplexed, reconnecting), opened on first use.
    /// Also used by the rate limiters: a new connection per request does not hold up under load.
    pub(crate) async fn connection(&self, client: &redis::Client) -> redis::RedisResult<ConnectionManager> {
        self.conn
            .get_or_try_init(|| ConnectionManager::new(client.clone()))
            .await
            .cloned()
    }
}

/// Redis channel carrying one user's events.
pub fn channel(namespace: &str, user: Uuid) -> String {
    format!("{namespace}:events:user:{user}")
}

/// Publishes `event` to `user`'s sockets. Never fails the caller: errors are logged.
pub async fn publish(state: &AppState, user: Uuid, event: &Event) {
    let payload = match serde_json::to_string(event) {
        Ok(p) => p,
        Err(err) => {
            tracing::error!(error = %err, "cannot serialize realtime event");
            return;
        }
    };
    let channel = channel(&state.config.redis_namespace, user);
    let result: redis::RedisResult<()> = async {
        let mut conn = state.publisher.connection(&state.redis).await?;
        let _: i64 = conn.publish(&channel, payload).await?;
        Ok(())
    }
    .await;
    if let Err(err) = result {
        tracing::warn!(error = %err, "realtime event not published");
    }
}
