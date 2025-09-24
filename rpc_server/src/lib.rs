use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{Request, Response, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use thiserror::Error;
use tokio::sync::{Mutex, RwLock};
use tower_http::trace::TraceLayer;
use tracing::{info, Span};

pub const DEFAULT_LISTEN_ADDR: &str = "0.0.0.0:5000";
pub const DEFAULT_COMMAND_LIMIT: usize = 10;
pub const MAX_COMMAND_LIMIT: usize = 50;
pub const MAX_COMMAND_QUEUE: usize = 200;
pub const MAX_EVENT_LOG: usize = 500;

type SharedState = Arc<AppState>;

#[derive(Default)]
struct AppState {
    latest_state: RwLock<Option<Value>>,
    command_queue: Mutex<VecDeque<Value>>,
    events: Mutex<VecDeque<Value>>,
}

#[derive(Clone)]
pub struct ServerConfig {
    listen_addr: SocketAddr,
}

impl ServerConfig {
    pub fn from_env() -> Self {
        std::env::var("RPC_LISTEN_ADDR")
            .ok()
            .and_then(|raw| raw.parse().ok())
            .map_or_else(Self::default, Self::new)
    }

    pub fn new(listen_addr: SocketAddr) -> Self {
        Self { listen_addr }
    }

    pub fn listen_addr(&self) -> SocketAddr {
        self.listen_addr
    }
}

impl Default for ServerConfig {
    fn default() -> Self {
        let fallback = DEFAULT_LISTEN_ADDR
            .parse()
            .unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], 5000)));
        Self::new(fallback)
    }
}

#[derive(Debug, Error)]
pub enum ServerError {
    #[error("failed to bind listener on {addr}: {source}")]
    Bind {
        addr: SocketAddr,
        #[source]
        source: std::io::Error,
    },
    #[error("server exited with error: {0}")]
    Serve(#[source] std::io::Error),
}

#[derive(Default, Deserialize)]
struct CommandQuery {
    #[serde(default)]
    limit: Option<usize>,
}

async fn receive_state(State(state): State<SharedState>, body: String) -> StatusCode {
    let parsed = serde_json::from_str::<Value>(&body).unwrap_or_else(|_| Value::String(body));
    *state.latest_state.write().await = Some(parsed);
    StatusCode::OK
}

async fn get_latest_state(State(state): State<SharedState>) -> Json<Value> {
    let latest = state
        .latest_state
        .read()
        .await
        .clone()
        .unwrap_or_else(|| Value::Object(Default::default()));
    Json(latest)
}

async fn enqueue_command(
    State(state): State<SharedState>,
    Json(command): Json<Value>,
) -> StatusCode {
    let mut queue = state.command_queue.lock().await;
    queue.push_back(command);
    while queue.len() > MAX_COMMAND_QUEUE {
        queue.pop_front();
    }
    StatusCode::OK
}

async fn drain_commands(
    State(state): State<SharedState>,
    Query(query): Query<CommandQuery>,
) -> Json<Vec<Value>> {
    let limit = query
        .limit
        .unwrap_or(DEFAULT_COMMAND_LIMIT)
        .clamp(1, MAX_COMMAND_LIMIT);

    let mut queue = state.command_queue.lock().await;
    let mut drained = Vec::with_capacity(limit);
    for _ in 0..limit {
        if let Some(item) = queue.pop_front() {
            drained.push(item);
        } else {
            break;
        }
    }

    Json(drained)
}

async fn healthz() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn record_event(State(state): State<SharedState>, Json(event): Json<Value>) -> Json<Value> {
    {
        let mut log = state.events.lock().await;
        log.push_back(event.clone());
        while log.len() > MAX_EVENT_LOG {
            log.pop_front();
        }
    }

    Json(json!({ "status": "ok" }))
}

async fn ping() -> Json<Value> {
    Json(json!({ "message": "pong" }))
}

pub(crate) fn build_router(state: SharedState) -> Router {
    Router::new()
        .route("/state", post(receive_state))
        .route("/latest_state", get(get_latest_state))
        .route("/command", post(enqueue_command))
        .route("/commands", get(drain_commands))
        .route("/event", post(record_event))
        .route("/ping", post(ping))
        .route("/healthz", get(healthz))
        .with_state(state)
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(|request: &Request<_>| {
                    tracing::info_span!(
                        "rpc_http_request",
                        method = %request.method(),
                        uri = %request.uri(),
                    )
                })
                .on_request(|request: &Request<_>, _span: &Span| {
                    info!(
                        method = %request.method(),
                        uri = %request.uri(),
                        "received request"
                    );
                })
                .on_response(|response: &Response<_>, latency: Duration, _span: &Span| {
                    info!(
                        status = %response.status(),
                        latency_ms = latency.as_millis() as u64,
                        "sent response"
                    );
                }),
        )
}

pub async fn run_server(config: ServerConfig) -> Result<(), ServerError> {
    let state: SharedState = Arc::new(AppState::default());
    let router = build_router(state);

    let addr = config.listen_addr();
    info!("=================================");
    info!("Dota Machine Gym RPC Server");
    info!("Listening on {}", addr);
    info!("Endpoints:");
    info!("  POST /state        - Dota addon sends game state");
    info!("  GET  /commands     - Dota addon polls queued commands");
    info!("  POST /command      - Agents enqueue a command");
    info!("  GET  /latest_state - Agents fetch the last state");
    info!("  GET  /healthz      - Health probe");
    info!("=================================");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|source| ServerError::Bind { addr, source })?;

    axum::serve(listener, router)
        .await
        .map_err(ServerError::Serve)
}
