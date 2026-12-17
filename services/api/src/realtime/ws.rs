//! `GET /v1/ws` — one WebSocket per app instance; receives the caller's events.
//!
//! Authenticated with the normal bearer access token (header). The server sends
//! `{"type":"ready"}` once subscribed, pings every 25 s, and closes with code 4001 when the
//! access token expires (the client reconnects with a fresh token).

use std::time::Duration;

use axum::{
    extract::{
        State,
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, header},
    response::Response,
};
use futures::StreamExt;
use uuid::Uuid;

use super::channel;
use crate::{error::ApiError, state::AppState};

pub const PING_EVERY: Duration = Duration::from_secs(25);
/// Close code sent when the access token used to open the socket expires.
pub const TOKEN_EXPIRED: u16 = 4001;
const READY: &str = r#"{"type":"ready"}"#;

/// Realtime events of the signed-in user (WebSocket upgrade).
#[utoipa::path(
    operation_id = "open_realtime_socket",
    get, path = "/v1/ws", tag = "realtime", security(("bearer" = [])),
    responses(
        (status = 101, description = "WebSocket; messages are `RealtimeEvent` JSON objects"),
        (status = 401, body = crate::error::Problem),
    )
)]
pub async fn upgrade(
    State(state): State<AppState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer ").or_else(|| h.strip_prefix("bearer ")))
        .ok_or(ApiError::Unauthorized)?;
    let claims = state.jwt.verify(token.trim())?;
    let expires_in = u64::try_from(claims.exp - chrono::Utc::now().timestamp()).unwrap_or(0);
    Ok(ws
        .max_message_size(64 * 1024)
        .on_upgrade(move |socket| serve(state, claims.sub, Duration::from_secs(expires_in), socket)))
}

async fn serve(state: AppState, user: Uuid, expires_in: Duration, mut socket: WebSocket) {
    let mut pubsub = match state.redis.get_async_pubsub().await {
        Ok(p) => p,
        Err(err) => {
            tracing::warn!(error = %err, "realtime: redis unavailable");
            let _ = socket
                .send(Message::Close(Some(CloseFrame {
                    code: 1011,
                    reason: "realtime unavailable".into(),
                })))
                .await;
            return;
        }
    };
    if let Err(err) = pubsub
        .subscribe(channel(&state.config.redis_namespace, user))
        .await
    {
        tracing::warn!(error = %err, "realtime: subscribe failed");
        return;
    }
    if socket.send(Message::Text(READY.into())).await.is_err() {
        return;
    }
    let expiry = tokio::time::sleep(expires_in);
    tokio::pin!(expiry);
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + PING_EVERY, PING_EVERY);
    let mut messages = pubsub.on_message();
    loop {
        tokio::select! {
            msg = messages.next() => {
                let Some(msg) = msg else { break };
                let Ok(payload) = msg.get_payload::<String>() else { continue };
                if socket.send(Message::Text(payload.into())).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => match incoming {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                Some(Ok(_)) => {}
            },
            _ = ping.tick() => {
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
            () = &mut expiry => {
                let _ = socket
                    .send(Message::Close(Some(CloseFrame {
                        code: TOKEN_EXPIRED,
                        reason: "token expired".into(),
                    })))
                    .await;
                break;
            }
        }
    }
}
