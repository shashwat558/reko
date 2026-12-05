//! Phone remote: a small web server on the local network.
//!
//! Scanning the QR code opens a page on the phone (no app needed) that
//! controls the prompter and shows the script in step with it. Every request
//! must carry a random token from the QR code, so other people on the same
//! Wi-Fi can't take control.

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Listener};
use tokio::sync::{broadcast, oneshot};

const PAGE: &str = include_str!("remote.html");
const PREFERRED_PORT: u16 = 7789;

pub struct Remote {
    pub url: String,
    pub qr_svg: String,
    stop: Option<oneshot::Sender<()>>,
    listeners: Vec<tauri::EventId>,
    shared: Arc<Shared>,
}

struct Shared {
    token: String,
    app: AppHandle,
    /// Messages for phones (already JSON).
    tx: broadcast::Sender<String>,
    /// Latest state and script, sent to phones as they connect.
    last_state: Mutex<Option<String>>,
    last_script: Mutex<Option<String>>,
    clients: AtomicUsize,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInfo {
    pub running: bool,
    pub url: Option<String>,
    pub qr_svg: Option<String>,
    pub clients: usize,
}

impl Remote {
    pub fn info(&self) -> RemoteInfo {
        RemoteInfo {
            running: true,
            url: Some(self.url.clone()),
            qr_svg: Some(self.qr_svg.clone()),
            clients: self.shared.clients.load(Ordering::SeqCst),
        }
    }

    pub fn stop(mut self, app: &AppHandle) {
        for id in self.listeners.drain(..) {
            app.unlisten(id);
        }
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
    }
}

/// The address other devices on the network can reach us at.
fn lan_ip() -> IpAddr {
    // Connecting a UDP socket sends nothing; it just picks the outgoing interface.
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?; // TEST-NET address, never routed
            s.local_addr()
        })
        .map(|a| a.ip())
        .unwrap_or(IpAddr::from([127, 0, 0, 1]))
}

fn random_token() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..16].to_string()
}

pub fn qr_svg(text: &str) -> String {
    use qrcode::render::svg;
    qrcode::QrCode::new(text.as_bytes())
        .map(|code| code.render::<svg::Color>().min_dimensions(220, 220).quiet_zone(true).build())
        .unwrap_or_default()
}

pub async fn start(app: AppHandle) -> anyhow::Result<Remote> {
    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", PREFERRED_PORT)).await {
        Ok(l) => l,
        Err(_) => tokio::net::TcpListener::bind(("0.0.0.0", 0)).await?,
    };
    let port = listener.local_addr()?.port();
    let token = random_token();
    let url = format!("http://{}:{port}/?t={token}", lan_ip());
    let (tx, _) = broadcast::channel(64);
    let shared = Arc::new(Shared {
        token,
        app: app.clone(),
        tx,
        last_state: Mutex::new(None),
        last_script: Mutex::new(None),
        clients: AtomicUsize::new(0),
    });

    // The prompter broadcasts its state and script; forward both to phones.
    let mut listeners = Vec::new();
    for (event, kind) in [("reko:state", "state"), ("reko:script-info", "script"), ("reko:pos", "pos"), ("reko:rec-state", "rec")] {
        let sh = shared.clone();
        listeners.push(app.listen_any(event, move |ev| {
            let msg = format!(r#"{{"type":"{kind}","data":{}}}"#, ev.payload());
            match kind {
                "state" => *sh.last_state.lock() = Some(msg.clone()),
                "script" => *sh.last_script.lock() = Some(msg.clone()),
                _ => {}
            }
            let _ = sh.tx.send(msg);
        }));
    }

    let router = Router::new()
        .route("/", get(page))
        .route("/ws", get(ws))
        .with_state(shared.clone());
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    tauri::async_runtime::spawn(async move {
        let server = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
            .with_graceful_shutdown(async {
                let _ = stop_rx.await;
            });
        if let Err(e) = server.await {
            log::warn!("remote server: {e}");
        }
    });
    // Ask the prompter for a fresh snapshot for the first phone.
    let _ = app.emit("reko:remote-hello", ());
    log::info!("phone remote at {url}");
    Ok(Remote { qr_svg: qr_svg(&url), url, stop: Some(stop_tx), listeners, shared })
}

#[derive(Deserialize)]
struct TokenQuery {
    t: Option<String>,
}

fn authorized(sh: &Shared, q: &TokenQuery) -> bool {
    q.t.as_deref() == Some(sh.token.as_str())
}

async fn page(State(sh): State<Arc<Shared>>, Query(q): Query<TokenQuery>) -> Response {
    if !authorized(&sh, &q) {
        return (StatusCode::FORBIDDEN, "Scan the QR code in Reko to connect.").into_response();
    }
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], PAGE).into_response()
}

async fn ws(State(sh): State<Arc<Shared>>, Query(q): Query<TokenQuery>, upgrade: WebSocketUpgrade) -> Response {
    if !authorized(&sh, &q) {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade.on_upgrade(move |socket| client(socket, sh))
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum FromPhone {
    Action { action: String },
    Set { values: HashMap<String, serde_json::Value> },
    Seek { fraction: f64 },
}

const ALLOWED_ACTIONS: &[&str] = &["toggle", "pause", "faster", "slower", "back", "forward", "restart", "end", "mode", "visibility", "lock", "record"];
const ALLOWED_SETTINGS: &[&str] = &["speed", "fontSize", "mirrorX", "mirrorY", "mode"];

async fn client(socket: WebSocket, sh: Arc<Shared>) {
    let n = sh.clients.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = sh.app.emit("reko:remote-clients", n);
    let (mut sink, mut stream) = socket.split();
    let mut rx = sh.tx.subscribe();

    let hello: Vec<String> = [sh.last_script.lock().clone(), sh.last_state.lock().clone()].into_iter().flatten().collect();
    let _ = sh.app.emit("reko:remote-hello", ());

    let send_task = tokio::spawn(async move {
        for m in hello {
            if sink.send(Message::text(m)).await.is_err() {
                return;
            }
        }
        loop {
            match rx.recv().await {
                Ok(m) => {
                    if sink.send(Message::text(m)).await.is_err() {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            }
        }
    });

    while let Some(Ok(msg)) = stream.next().await {
        let Message::Text(text) = msg else { continue };
        let Ok(cmd) = serde_json::from_str::<FromPhone>(text.as_str()) else { continue };
        match cmd {
            FromPhone::Action { action } if ALLOWED_ACTIONS.contains(&action.as_str()) => crate::dispatch(&sh.app, &action),
            FromPhone::Set { values } => {
                let filtered: HashMap<_, _> = values.into_iter().filter(|(k, _)| ALLOWED_SETTINGS.contains(&k.as_str())).collect();
                if !filtered.is_empty() {
                    let _ = sh.app.emit_to(crate::prompter::LABEL, "reko:remote-set", filtered);
                }
            }
            FromPhone::Seek { fraction } if fraction.is_finite() => {
                let _ = sh.app.emit_to(crate::prompter::LABEL, "reko:remote-seek", fraction.clamp(0.0, 1.0));
            }
            _ => {}
        }
    }
    send_task.abort();
    let n = sh.clients.fetch_sub(1, Ordering::SeqCst).saturating_sub(1);
    let _ = sh.app.emit("reko:remote-clients", n);
}
