//! `GET /api/v1/ws?token=<access token>`: server -> client events `{type, data}`.
//! The client may send `{"type":"ping"}` and gets `{"type":"pong"}`; the server sends a
//! WebSocket ping frame every 30 s.

use std::time::Duration;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::Response,
};
use futures::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::{auth::jwt, error::AppResult, extract::Query, state::AppState};

#[derive(Deserialize, IntoParams)]
pub struct WsQuery {
    /// Access token (same as the Bearer token).
    pub token: String,
}

/// Upgrade to a WebSocket for realtime events.
#[utoipa::path(get, path = "/api/v1/ws", tag = "realtime", params(WsQuery),
    responses((status = 101, description = "Switching protocols"), (status = 401, body = crate::error::ErrorBody)))]
pub async fn ws(
    State(st): State<AppState>,
    Query(q): Query<WsQuery>,
    upgrade: WebSocketUpgrade,
) -> AppResult<Response> {
    let user_id = jwt::verify_access(&st.cfg, &q.token)?;
    Ok(upgrade.on_upgrade(move |socket| handle(st, user_id, socket)))
}

async fn handle(st: AppState, user_id: Uuid, socket: WebSocket) {
    let mut rx = st.realtime.subscribe(user_id);
    let (mut sink, mut stream) = socket.split();
    let mut ping = tokio::time::interval(Duration::from_secs(30));
    ping.tick().await;
    tracing::debug!(%user_id, "ws connected");
    loop {
        tokio::select! {
            msg = rx.recv() => match msg {
                Ok(payload) => {
                    if sink.send(Message::Text(payload.as_ref().into())).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Lagged(n)) => {
                    tracing::warn!(%user_id, skipped = n, "ws client lagging");
                }
                Err(RecvError::Closed) => break,
            },
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    let is_ping = serde_json::from_str::<serde_json::Value>(text.as_str())
                        .map(|v| v["type"] == "ping")
                        .unwrap_or(false);
                    if is_ping && sink.send(Message::Text(r#"{"type":"pong"}"#.into())).await.is_err() {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
            _ = ping.tick() => {
                if sink.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
    drop(rx);
    st.realtime.release(user_id);
    tracing::debug!(%user_id, "ws disconnected");
}
