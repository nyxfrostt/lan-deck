use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use tokio::sync::{RwLock, broadcast};
use tracing::{debug, info, warn};

use crate::actions::execute_action;
use crate::config::{Config, GridConfig, Page};
use crate::telemetry::TelemetrySnapshot;

#[derive(RustEmbed)]
#[folder = "assets/"]
struct Assets;

#[derive(Clone)]
pub struct AppState {
    pub config_path: PathBuf,
    pub config: Arc<RwLock<Config>>,
    pub token: Arc<RwLock<String>>,
    pub telemetry_tx: broadcast::Sender<TelemetrySnapshot>,
    pub latest_telemetry: Arc<RwLock<TelemetrySnapshot>>,
    pub config_tx: broadcast::Sender<ClientConfigPayload>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientConfigPayload {
    pub grid: GridConfig,
    pub pages: Vec<Page>,
}

impl From<&Config> for ClientConfigPayload {
    fn from(cfg: &Config) -> Self {
        Self {
            grid: cfg.grid.clone(),
            pages: cfg.pages.clone(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct TokenQuery {
    pub token: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ClientMessage {
    TriggerTile {
        tile_id: String,
        #[serde(default)]
        request_id: Option<String>,
    },
    ReloadConfig {
        #[serde(default)]
        request_id: Option<String>,
    },
    Ping,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum ActionStatus {
    Ok,
    Error,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ServerMessage {
    Config {
        grid: GridConfig,
        pages: Vec<Page>,
    },
    Telemetry {
        data: TelemetrySnapshot,
    },
    ActionResult {
        tile_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        status: ActionStatus,
        message: String,
    },
    ReloadResult {
        #[serde(skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        status: ActionStatus,
        message: String,
    },
    Pong,
}

/// Builds the Axum router with WebSocket, API, and embedded PWA static asset routes.
pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/ws", get(ws_handler))
        .route("/api/config", get(api_get_config))
        .route("/api/reload", post(api_reload_config))
        .route("/", get(serve_index))
        .route("/{*path}", get(serve_static))
        .with_state(state)
}

/// Constant-time token verification to prevent timing side-channels.
pub fn verify_token(expected: &str, provided: Option<&str>) -> bool {
    let Some(candidate) = provided else {
        return false;
    };
    let expected_bytes = expected.as_bytes();
    let candidate_bytes = candidate.as_bytes();
    if expected_bytes.is_empty() || expected_bytes.len() != candidate_bytes.len() {
        return false;
    }

    let mut diff = 0u8;
    for (&a, &b) in expected_bytes.iter().zip(candidate_bytes.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

fn extract_token<'a>(query: &'a TokenQuery, headers: &'a HeaderMap) -> Option<&'a str> {
    if let Some(token) = query.token.as_deref() {
        return Some(token);
    }
    if let Some(header_val) = headers.get("x-deck-token").and_then(|v| v.to_str().ok()) {
        return Some(header_val);
    }
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(bearer) = auth.strip_prefix("Bearer ") {
            return Some(bearer.trim());
        }
    }
    None
}

async fn is_authorized(state: &AppState, query: &TokenQuery, headers: &HeaderMap) -> bool {
    let expected = state.token.read().await;
    let provided = extract_token(query, headers);
    verify_token(&expected, provided)
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(query): Query<TokenQuery>,
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Response {
    if !is_authorized(&state, &query, &headers).await {
        warn!("Odrzucono nieautoryzowane połączenie WebSocket (401)");
        return (StatusCode::UNAUTHORIZED, "Nieprawidłowy lub brakujący token").into_response();
    }

    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: AppState) {
    info!("Połączono nowego klienta WebSocket");
    let (mut sender, mut receiver) = socket.split();

    let mut telemetry_rx = state.telemetry_tx.subscribe();
    let mut config_rx = state.config_tx.subscribe();

    // Send current config immediately upon connection.
    {
        let cfg = state.config.read().await;
        let payload = ServerMessage::Config {
            grid: cfg.grid.clone(),
            pages: cfg.pages.clone(),
        };
        if send_json(&mut sender, &payload).await.is_err() {
            return;
        }
    }

    // Send latest telemetry immediately so widgets populate without waiting for next tick.
    {
        let snap = state.latest_telemetry.read().await.clone();
        let payload = ServerMessage::Telemetry { data: snap };
        if send_json(&mut sender, &payload).await.is_err() {
            return;
        }
    }

    loop {
        tokio::select! {
            telemetry = telemetry_rx.recv() => {
                match telemetry {
                    Ok(snapshot) => {
                        let msg = ServerMessage::Telemetry { data: snapshot };
                        if send_json(&mut sender, &msg).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(n)) => {
                        debug!(skipped = n, "Klient WS pominął zaległe ramki telemetrii");
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            cfg_update = config_rx.recv() => {
                match cfg_update {
                    Ok(payload) => {
                        let msg = ServerMessage::Config {
                            grid: payload.grid,
                            pages: payload.pages,
                        };
                        if send_json(&mut sender, &msg).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let cfg = state.config.read().await;
                        let msg = ServerMessage::Config {
                            grid: cfg.grid.clone(),
                            pages: cfg.pages.clone(),
                        };
                        if send_json(&mut sender, &msg).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        let response = handle_client_text(&text, &state).await;
                        if let Some(msg) = response {
                            if send_json(&mut sender, &msg).await.is_err() {
                                break;
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if sender.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(err)) => {
                        debug!(error = %err, "Błąd odczytu ramki WebSocket");
                        break;
                    }
                }
            }
        }
    }

    info!("Rozłączono klienta WebSocket");
}

async fn handle_client_text(raw: &str, state: &AppState) -> Option<ServerMessage> {
    let parsed: ClientMessage = match serde_json::from_str(raw) {
        Ok(msg) => msg,
        Err(err) => {
            warn!(error = %err, "Odebrano nieprawidłową wiadomość JSON od klienta");
            return Some(ServerMessage::ActionResult {
                tile_id: String::new(),
                request_id: None,
                status: ActionStatus::Error,
                message: format!("Nieprawidłowe żądanie: {err}"),
            });
        }
    };

    match parsed {
        ClientMessage::Ping => Some(ServerMessage::Pong),
        ClientMessage::TriggerTile {
            tile_id,
            request_id,
        } => {
            let tile = {
                let cfg = state.config.read().await;
                cfg.find_tile(&tile_id).cloned()
            };

            let Some(tile) = tile else {
                warn!(%tile_id, "Nie znaleziono kafelka o podanym ID");
                return Some(ServerMessage::ActionResult {
                    tile_id,
                    request_id,
                    status: ActionStatus::Error,
                    message: "Nie znaleziono kafelka w konfiguracji".to_string(),
                });
            };

            info!(tile_id = %tile.id, label = %tile.label, "Wykonywanie akcji kafelka");
            match execute_action(&tile.action).await {
                Ok(msg) => Some(ServerMessage::ActionResult {
                    tile_id: tile.id,
                    request_id,
                    status: ActionStatus::Ok,
                    message: msg,
                }),
                Err(err) => {
                    warn!(tile_id = %tile.id, error = %err, "Akcja kafelka zakończona błędem");
                    Some(ServerMessage::ActionResult {
                        tile_id: tile.id,
                        request_id,
                        status: ActionStatus::Error,
                        message: err.to_string(),
                    })
                }
            }
        }
        ClientMessage::ReloadConfig { request_id } => match reload_config_from_disk(state).await {
            Ok(pages_count) => Some(ServerMessage::ReloadResult {
                request_id,
                status: ActionStatus::Ok,
                message: format!("Przeładowano konfigurację ({pages_count} strony)"),
            }),
            Err(err) => Some(ServerMessage::ReloadResult {
                request_id,
                status: ActionStatus::Error,
                message: err,
            }),
        },
    }
}

async fn reload_config_from_disk(state: &AppState) -> Result<usize, String> {
    let path = state.config_path.clone();
    let loaded = tokio::task::spawn_blocking(move || Config::load_from_file(&path))
        .await
        .map_err(|e| format!("Błąd zadania przeładowania: {e}"))?
        .map_err(|e| e.to_string())?;

    let pages_count = loaded.pages.len();
    let payload = ClientConfigPayload::from(&loaded);

    {
        let mut cfg_guard = state.config.write().await;
        *cfg_guard = loaded.clone();
    }

    if let Some(new_token) = loaded
        .server
        .token
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        let mut token_guard = state.token.write().await;
        if *token_guard != new_token {
            *token_guard = new_token.to_string();
            info!("Zaktualizowano token parowania na podstawie config.toml");
        }
    }

    let _ = state.config_tx.send(payload);
    info!(pages = pages_count, "Przeładowano konfigurację z dysku");
    Ok(pages_count)
}

async fn api_get_config(
    Query(query): Query<TokenQuery>,
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Response {
    if !is_authorized(&state, &query, &headers).await {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }

    let cfg = state.config.read().await;
    Json(ClientConfigPayload::from(&*cfg)).into_response()
}

async fn api_reload_config(
    Query(query): Query<TokenQuery>,
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Response {
    if !is_authorized(&state, &query, &headers).await {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }

    match reload_config_from_disk(&state).await {
        Ok(pages_count) => Json(serde_json::json!({
            "status": "ok",
            "pages": pages_count
        }))
        .into_response(),
        Err(message) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "status": "error",
                "message": message
            })),
        )
            .into_response(),
    }
}

async fn send_json(
    sender: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    msg: &ServerMessage,
) -> Result<(), ()> {
    let serialized = serde_json::to_string(msg).map_err(|_| ())?;
    sender
        .send(Message::Text(serialized.into()))
        .await
        .map_err(|_| ())
}

async fn serve_index() -> Response {
    serve_asset("index.html")
}

async fn serve_static(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.is_empty() {
        return serve_asset("index.html");
    }
    serve_asset(path)
}

fn serve_asset(path: &str) -> Response {
    match Assets::get(path) {
        Some(content) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            (
                [(header::CONTENT_TYPE, mime.as_ref().to_string())],
                content.data.into_owned(),
            )
                .into_response()
        }
        None => (StatusCode::NOT_FOUND, "404 Not Found").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    fn test_state(token: &str) -> AppState {
        let cfg = Config::default_config();
        let (telemetry_tx, _) = broadcast::channel(16);
        let (config_tx, _) = broadcast::channel(8);
        AppState {
            config_path: PathBuf::from("config.toml"),
            config: Arc::new(RwLock::new(cfg)),
            token: Arc::new(RwLock::new(token.to_string())),
            telemetry_tx,
            latest_telemetry: Arc::new(RwLock::new(TelemetrySnapshot::default())),
            config_tx,
        }
    }

    #[test]
    fn verify_token_accepts_exact_match_and_rejects_others() {
        assert!(verify_token("K7M9X2", Some("K7M9X2")));
        assert!(!verify_token("K7M9X2", Some("k7m9x2")));
        assert!(!verify_token("K7M9X2", Some("K7M9X3")));
        assert!(!verify_token("K7M9X2", Some("K7M9X")));
        assert!(!verify_token("K7M9X2", Some("")));
        assert!(!verify_token("K7M9X2", None));
        assert!(!verify_token("", Some("")));
    }

    #[tokio::test]
    async fn api_and_ws_reject_unauthorized_requests_with_401() {
        let app = build_router(test_state("SECRET42"));

        let res_no_token = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/config")
                    .body(Body::empty())
                    .expect("build req"),
            )
            .await
            .expect("send req");
        assert_eq!(res_no_token.status(), StatusCode::UNAUTHORIZED);

        let res_wrong_token = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/config?token=WRONG")
                    .body(Body::empty())
                    .expect("build req"),
            )
            .await
            .expect("send req");
        assert_eq!(res_wrong_token.status(), StatusCode::UNAUTHORIZED);

        let res_valid_token = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/config?token=SECRET42")
                    .body(Body::empty())
                    .expect("build req"),
            )
            .await
            .expect("send req");
        assert_eq!(res_valid_token.status(), StatusCode::OK);

        let res_header_token = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/config")
                    .header("x-deck-token", "SECRET42")
                    .body(Body::empty())
                    .expect("build req"),
            )
            .await
            .expect("send req");
        assert_eq!(res_header_token.status(), StatusCode::OK);
    }
}
