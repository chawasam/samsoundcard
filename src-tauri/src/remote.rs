// remote.rs — "Remote helper": a second person presses keys from a web browser on another
// computer (same Wi-Fi, or Tailscale across houses). Keys arrive as data and go through
// `handle_key`, never SendInput, so they reach SamSoundCard only, not the app in front.
//
// Lock order: never take the AppCore lock while holding the Remote lock. (The other way round
// happens: the "state" listener runs inside emits made under the AppCore lock.)

use crate::commands::AppCore;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as UrlPath, State as AxState};
use axum::http::header::{CONTENT_TYPE, HOST, ORIGIN};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Listener, Manager};
use tokio::sync::{mpsc, oneshot};

const FIRST_PORT: u16 = 7777;
const MAX_PRESSES_PER_SEC: u32 = 30;
const MAX_NAME: usize = 24;
/// Helpers waiting for the VJ's answer at once; more are told "busy".
const MAX_PENDING: usize = 5;
/// Open connections at once, approved or not.
const MAX_CLIENTS: usize = 32;
/// A flood beyond this is dropped. Key-ups never are: a lost key-up would leave a sound held.
const MAX_MESSAGES_PER_SEC: u32 = 120;
/// The helper page pings every 2 s: this much silence while a key is held (or before hello) ends it.
const IDLE: Duration = Duration::from_secs(10);
/// Messages queued for one helper; a helper this far behind is disconnected.
const QUEUE: usize = 256;
/// A request the streamer neither approves nor refuses goes away, so strangers on the same
/// Wi-Fi cannot keep the request slots full.
const PENDING_LIMIT: Duration = Duration::from_secs(60);
/// A bank switch rebuilds every key; it costs this many presses of the per-second budget.
const BANK_COST: u32 = 6;

#[derive(Default)]
pub struct Remote(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    stop: Option<oneshot::Sender<()>>,
    port: u16,
    allow_banks: bool,
    next_id: u32,
    clients: HashMap<u32, Client>,
    /// Helpers approved during this run: a reconnect after a network blip skips the prompt.
    tokens: HashSet<String>,
    /// The view last sent to everyone: an unchanged one (a prefs change) is not sent again.
    last_view: String,
    /// When a request last brought the window up: a helper pressing "retry" must not keep doing it.
    last_popup: Option<Instant>,
}

struct Client {
    name: String,
    approved: bool,
    token: Option<String>,
    /// Dropping the sender closes the helper's connection.
    tx: mpsc::Sender<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    running: bool,
    links: Vec<Link>,
    allow_banks: bool,
    clients: Vec<ClientInfo>,
}

#[derive(Serialize, Clone)]
struct Link {
    url: String,
    kind: &'static str,
}

#[derive(Serialize, Clone)]
struct ClientInfo {
    id: u32,
    name: String,
    approved: bool,
}

fn info(app: &AppHandle) -> Info {
    let remote = app.state::<Remote>();
    let inner = match remote.0.lock() {
        Ok(inner) => inner,
        Err(_) => return Info { running: false, links: vec![], allow_banks: false, clients: vec![] },
    };
    let running = inner.stop.is_some();
    let mut clients: Vec<ClientInfo> = inner
        .clients
        .iter()
        .filter(|(_, c)| !c.name.is_empty())
        .map(|(id, c)| ClientInfo { id: *id, name: c.name.clone(), approved: c.approved })
        .collect();
    clients.sort_by_key(|c| c.id);
    Info {
        running,
        links: if running { links(inner.port) } else { vec![] },
        allow_banks: inner.allow_banks,
        clients,
    }
}

fn emit_info(app: &AppHandle) {
    let _ = app.emit("remote", info(app));
}

/// Addresses another computer can reach: Tailscale (100.64.0.0/10) first, then home network.
fn links(port: u16) -> Vec<Link> {
    let mut out = Vec::new();
    for iface in if_addrs::get_if_addrs().unwrap_or_default() {
        let IpAddr::V4(ip) = iface.ip() else { continue };
        let [a, b, ..] = ip.octets();
        let kind = if a == 100 && (64..128).contains(&b) {
            "tailscale"
        } else if ip.is_private() {
            "lan"
        } else {
            continue;
        };
        out.push(Link { url: format!("http://{ip}:{port}"), kind });
    }
    out.sort_by_key(|l| l.kind != "tailscale");
    out
}

fn token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let state = std::collections::hash_map::RandomState::new();
    let mut a = state.build_hasher();
    a.write_u128(nanos);
    let mut b = state.build_hasher();
    b.write_u64(a.finish());
    format!("{:016x}{:016x}", a.finish(), b.finish())
}

/// What a helper sees: bank names and, per key, only what draws it (no file paths).
fn view(core: &AppCore, allow_banks: bool) -> String {
    view_of(&core.keymap, allow_banks)
}

fn current_view(app: &AppHandle, allow_banks: bool) -> Option<String> {
    let state = app.state::<Mutex<AppCore>>();
    let core = state.lock().ok()?;
    Some(view(&core, allow_banks))
}

/// Sends one helper the current view. AppCore stays locked until it is queued, so a broadcast
/// (made under AppCore) cannot slip a newer view in first. AppCore then Remote is the allowed order.
fn send_view(app: &AppHandle, id: u32, allow_banks: bool) {
    let state = app.state::<Mutex<AppCore>>();
    let Ok(core) = state.lock() else { return };
    let text = view(&core, allow_banks);
    if let Ok(inner) = app.state::<Remote>().0.lock() {
        if let Some(client) = inner.clients.get(&id) {
            let _ = client.tx.try_send(text);
        }
    };
}

fn broadcast(app: &AppHandle, text: &str) {
    let remote = app.state::<Remote>();
    let dropped = match remote.0.lock() {
        Ok(mut inner) => {
            // With nobody to send to, forget the last view: the next helper gets the current one
            // directly, and a later change back to that old view must still go out.
            if !inner.clients.values().any(|c| c.approved) {
                inner.last_view.clear();
                return;
            }
            if inner.last_view == text {
                return;
            }
            inner.last_view = text.to_string();
            let before = inner.clients.len();
            // A full queue means a stalled helper: dropping its sender disconnects it.
            inner.clients.retain(|_, c| !c.approved || c.tx.try_send(text.to_string()).is_ok());
            inner.clients.len() != before
        }
        Err(_) => false,
    };
    if dropped {
        emit_info(app);
    }
}

pub fn init(app: &AppHandle) {
    app.manage(Remote::default());
    // Every keymap or bank change reaches the helpers. The payload already holds the keymap,
    // so no AppCore lock is needed here (the emitter may still hold it).
    let handle = app.clone();
    app.listen_any("state", move |event| {
        let running = handle.state::<Remote>().0.lock().map(|i| i.stop.is_some() && !i.clients.is_empty()).unwrap_or(false);
        if !running {
            return;
        }
        let Ok(mut state) = serde_json::from_str::<Value>(event.payload()) else { return };
        let Ok(keymap) = serde_json::from_value::<crate::model::Keymap>(state["keymap"].take()) else { return };
        let allow = handle.state::<Remote>().0.lock().map(|i| i.allow_banks).unwrap_or(false);
        broadcast(&handle, &view_of(&keymap, allow));
    });
}

fn view_of(keymap: &crate::model::Keymap, allow_banks: bool) -> String {
    let banks: Vec<Value> = keymap
        .banks
        .iter()
        .map(|bank| {
            let mut keys = Map::new();
            for (name, slot) in &bank.keys {
                keys.insert(name.clone(), slot_view(slot));
            }
            json!({ "name": bank.name, "keys": keys })
        })
        .collect();
    json!({ "t": "view", "banks": banks, "activeBank": keymap.active_bank, "allowBanks": allow_banks }).to_string()
}

fn slot_view(slot: &crate::model::KeySlot) -> Value {
    let file = slot.file.as_deref().map(|f| f.rsplit(['\\', '/']).next().unwrap_or(f).to_string());
    json!({
        "label": slot.label,
        "color": slot.color,
        "file": file,
        "keymode": slot.keymode,
        "loop": slot.looped,
        "limitOnePlay": slot.limit_one_play,
        "playlist": slot.playlist.is_some(),
        "midi": slot.midi.is_some(),
    })
}

#[tauri::command]
pub fn remote_info(app: AppHandle) -> Info {
    info(&app)
}

#[tauri::command]
pub fn remote_start(app: AppHandle) -> Result<Info, String> {
    let remote = app.state::<Remote>();
    {
        let inner = remote.0.lock().map_err(|e| e.to_string())?;
        if inner.stop.is_some() {
            drop(inner);
            return Ok(info(&app));
        }
    }
    let (listener, port) = (FIRST_PORT..FIRST_PORT + 10)
        .find_map(|port| std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).ok().map(|l| (l, port)))
        .ok_or("ports 7777-7786 are all in use")?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let router = Router::new()
        .route("/", get(page))
        .route("/assets/{*file}", get(asset))
        .route("/ws", get(ws))
        .with_state(app.clone());
    tauri::async_runtime::spawn(async move {
        let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = stop_rx.await;
            })
            .await;
    });
    {
        let mut inner = remote.0.lock().map_err(|e| e.to_string())?;
        inner.stop = Some(stop_tx);
        inner.port = port;
        // Off until the streamer allows it for this session.
        inner.allow_banks = false;
        inner.tokens.clear();
        inner.last_view.clear();
    }
    emit_info(&app);
    Ok(info(&app))
}

#[tauri::command]
pub fn remote_stop(app: AppHandle) -> Result<(), String> {
    {
        let remote = app.state::<Remote>();
        let mut inner = remote.0.lock().map_err(|e| e.to_string())?;
        if let Some(stop) = inner.stop.take() {
            let _ = stop.send(());
        }
        for client in inner.clients.values() {
            let _ = client.tx.try_send(json!({ "t": "closed" }).to_string());
        }
        // Dropping every sender closes every connection (the server only stops accepting).
        inner.clients.clear();
        inner.tokens.clear();
    }
    emit_info(&app);
    Ok(())
}

#[tauri::command]
pub fn remote_answer(app: AppHandle, id: u32, allow: bool) -> Result<(), String> {
    let allow_banks = {
        let remote = app.state::<Remote>();
        let mut inner = remote.0.lock().map_err(|e| e.to_string())?;
        let allow_banks = inner.allow_banks;
        if !allow {
            if let Some(client) = inner.clients.remove(&id) {
                let _ = client.tx.try_send(json!({ "t": "denied" }).to_string());
            }
            None
        } else {
            let token = token();
            // Missing, or already allowed (from the card or the dialog): nothing to do.
            let Some(client) = inner.clients.get_mut(&id).filter(|c| !c.approved) else { return Ok(()) };
            client.approved = true;
            client.token = Some(token.clone());
            let _ = client.tx.try_send(json!({ "t": "ok", "token": token }).to_string());
            inner.tokens.insert(token);
            Some(allow_banks)
        }
    };
    if let Some(allow_banks) = allow_banks {
        send_view(&app, id, allow_banks);
    }
    emit_info(&app);
    Ok(())
}

#[tauri::command]
pub fn remote_kick(app: AppHandle, id: u32) -> Result<(), String> {
    {
        let remote = app.state::<Remote>();
        let mut inner = remote.0.lock().map_err(|e| e.to_string())?;
        if let Some(token) = inner.clients.get(&id).map(|c| c.token.clone()) {
            // Every connection of that helper goes (a duplicated tab shares the token).
            let ids: Vec<u32> = inner
                .clients
                .iter()
                .filter(|(other, c)| **other == id || (token.is_some() && c.token == token))
                .map(|(other, _)| *other)
                .collect();
            for other in ids {
                if let Some(client) = inner.clients.remove(&other) {
                    let _ = client.tx.try_send(json!({ "t": "kicked" }).to_string());
                }
            }
            if let Some(token) = &token {
                inner.tokens.remove(token);
            }
        }
    }
    emit_info(&app);
    Ok(())
}

#[tauri::command]
pub fn remote_allow_banks(app: AppHandle, allow: bool) -> Result<(), String> {
    app.state::<Remote>().0.lock().map_err(|e| e.to_string())?.allow_banks = allow;
    if let Some(text) = current_view(&app, allow) {
        broadcast(&app, &text);
    }
    emit_info(&app);
    Ok(())
}

// ---- web server -------------------------------------------------------------------------

async fn page(AxState(app): AxState<AppHandle>) -> Response {
    file(&app, "remote.html")
}

async fn asset(AxState(app): AxState<AppHandle>, UrlPath(name): UrlPath<String>) -> Response {
    file(&app, &format!("assets/{name}"))
}

/// The helper page is the UI build's remote.html. A release build serves it from the files
/// embedded in the exe; a dev build (which embeds nothing) reads ui/dist from disk.
fn file(app: &AppHandle, path: &str) -> Response {
    #[cfg(debug_assertions)]
    let found = {
        let _ = app;
        if path.contains("..") {
            None
        } else {
            let disk = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/dist").join(path);
            std::fs::read(disk).ok().map(|bytes| (bytes, mime(path).to_string()))
        }
    };
    #[cfg(not(debug_assertions))]
    let found = app.asset_resolver().get(path.to_string()).map(|a| (a.bytes().to_vec(), a.mime_type().to_string()));
    match found {
        Some((bytes, mime)) => ([(CONTENT_TYPE, mime)], bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(debug_assertions)]
fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

async fn ws(upgrade: WebSocketUpgrade, headers: HeaderMap, AxState(app): AxState<AppHandle>) -> Response {
    // Only the helper page served here may connect, not a script on some other web page.
    let origin = headers.get(ORIGIN).and_then(|v| v.to_str().ok());
    let host = headers.get(HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if origin.is_some_and(|o| o.strip_prefix("http://") != Some(host)) || !host_is_address(host) {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade.max_message_size(4096).max_frame_size(4096).on_upgrade(move |socket| helper(app, socket))
}

/// The helper is opened by IP (or localhost on this PC). A domain name here means DNS
/// rebinding: a web page whose domain now resolves to this PC, which would pass the Origin
/// check above because its Origin and Host match each other.
fn host_is_address(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    let name = name.trim_start_matches('[').trim_end_matches(']');
    name.eq_ignore_ascii_case("localhost") || name.parse::<std::net::IpAddr>().is_ok()
}

/// A send that gives up on a helper which stopped reading.
async fn send(socket: &mut WebSocket, text: String) -> bool {
    matches!(tokio::time::timeout(IDLE, socket.send(Message::Text(text.into()))).await, Ok(Ok(())))
}

async fn helper(app: AppHandle, mut socket: WebSocket) {
    let (tx, mut rx) = mpsc::channel::<String>(QUEUE);
    let id = {
        let remote = app.state::<Remote>();
        let Ok(mut inner) = remote.0.lock() else { return };
        if inner.stop.is_none() || inner.clients.len() >= MAX_CLIENTS {
            return;
        }
        inner.next_id += 1;
        let id = inner.next_id;
        inner.clients.insert(id, Client { name: String::new(), approved: false, token: None, tx });
        id
    };
    let mut held: HashSet<u16> = HashSet::new();
    let mut named = false;
    let mut window = (Instant::now(), 0u32);
    let mut messages = (Instant::now(), 0u32);
    let connected = Instant::now();
    loop {
        if connected.elapsed() > PENDING_LIMIT && !is_approved(&app, id) {
            break;
        }
        // Silence only matters while a key is held: a dropped Wi-Fi often sends nothing, and the
        // held sound would ring on. An idle helper may stay silent (a hidden tab's pings slow down).
        // A connection that never says hello is closed too: it would hold a place unseen.
        let watch = !held.is_empty() || !named;
        let pending = !is_approved(&app, id);
        tokio::select! {
            incoming = async {
                if watch {
                    tokio::time::timeout(IDLE, socket.recv()).await
                } else if pending {
                    tokio::time::timeout(PENDING_LIMIT, socket.recv()).await
                } else {
                    Ok(socket.recv().await)
                }
            } => {
                let Ok(incoming) = incoming else { break };
                let Some(Ok(Message::Text(text))) = incoming else {
                    if matches!(incoming, Some(Ok(_))) { continue }
                    break;
                };
                let Ok(msg) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                named |= msg.get("t").and_then(Value::as_str) == Some("hello");
                let key_up = msg.get("t").and_then(Value::as_str) == Some("key") && msg.get("down") != Some(&Value::Bool(true));
                if !key_up {
                    if messages.0.elapsed() >= Duration::from_secs(1) {
                        messages = (Instant::now(), 0);
                    }
                    messages.1 += 1;
                    if messages.1 > MAX_MESSAGES_PER_SEC {
                        continue;
                    }
                }
                if let Some(reply) = on_message(&app, id, &msg, &mut held, &mut window) {
                    if !send(&mut socket, reply).await {
                        break;
                    }
                }
            }
            outgoing = rx.recv() => match outgoing {
                Some(text) => {
                    if !send(&mut socket, text).await {
                        break;
                    }
                }
                None => {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
            },
        }
    }
    // A helper that drops out must not leave a hold-to-play key sounding.
    for key in held {
        press(&app, key, false, false);
    }
    let removed = app.state::<Remote>().0.lock().map(|mut i| i.clients.remove(&id).is_some()).unwrap_or(false);
    if removed {
        emit_info(&app);
    }
}

fn is_approved(app: &AppHandle, id: u32) -> bool {
    let remote = app.state::<Remote>();
    let inner = remote.0.lock().unwrap_or_else(|e| e.into_inner());
    inner.clients.get(&id).is_some_and(|c| c.approved)
}

fn on_message(app: &AppHandle, id: u32, msg: &Value, held: &mut HashSet<u16>, window: &mut (Instant, u32)) -> Option<String> {
    let kind = msg.get("t").and_then(Value::as_str).unwrap_or("");
    if kind == "ping" {
        return Some(json!({ "t": "pong", "at": msg.get("at") }).to_string());
    }
    if kind == "hello" {
        let name: String = msg.get("name").and_then(Value::as_str).unwrap_or("").trim().chars().take(MAX_NAME).collect();
        let name = if name.is_empty() { "?".to_string() } else { name };
        let token = msg.get("token").and_then(Value::as_str).unwrap_or("").to_string();
        let (approved, allow_banks, popup) = {
            let remote = app.state::<Remote>();
            let mut inner = remote.0.lock().ok()?;
            let known = !token.is_empty() && inner.tokens.contains(&token);
            let allow_banks = inner.allow_banks;
            let waiting = inner.clients.iter().filter(|(other, c)| **other != id && !c.approved && !c.name.is_empty()).count();
            if !known && waiting >= MAX_PENDING && inner.clients.get(&id).is_some_and(|c| c.name.is_empty()) {
                // Dropping the sender closes this connection once "busy" is sent.
                inner.clients.remove(&id);
                return Some(json!({ "t": "busy" }).to_string());
            }
            // A waiting helper repeating hello changes nothing and must not pop the window again.
            if !known && inner.clients.get(&id).is_some_and(|c| !c.name.is_empty()) {
                return Some(json!({ "t": "wait" }).to_string());
            }
            let popup = !known && inner.last_popup.map_or(true, |at| at.elapsed() >= Duration::from_secs(10));
            if popup {
                inner.last_popup = Some(Instant::now());
            }
            let client = inner.clients.get_mut(&id)?;
            client.name = name;
            if known {
                client.approved = true;
                client.token = Some(token.clone());
                // One connection per helper: a reconnect replaces the old one (dropping its
                // sender ends it, and it lets go of its held keys). "replaced" tells that page not
                // to reconnect, or two open tabs would keep taking the connection from each other.
                inner.clients.retain(|other, c| {
                    let keep = *other == id || c.token.as_deref() != Some(token.as_str());
                    if !keep {
                        let _ = c.tx.try_send(json!({ "t": "replaced" }).to_string());
                    }
                    keep
                });
            }
            (known, allow_banks, popup)
        };
        emit_info(app);
        if !approved {
            // The request card lives in the window: bring it out of the tray and flash the taskbar.
            if let Some(window) = app.get_webview_window("main").filter(|_| popup) {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
            }
            return Some(json!({ "t": "wait" }).to_string());
        }
        send_view(app, id, allow_banks);
        return Some(json!({ "t": "ok", "token": token }).to_string());
    }

    let allow_banks = {
        let remote = app.state::<Remote>();
        let inner = remote.0.lock().ok()?;
        if !inner.clients.get(&id).is_some_and(|c| c.approved) {
            return None;
        }
        inner.allow_banks
    };
    match kind {
        "key" => {
            let key = u16::try_from(msg.get("key").and_then(Value::as_u64)?).ok()?;
            let down = msg.get("down").and_then(Value::as_bool).unwrap_or(false);
            let shift = msg.get("shift").and_then(Value::as_bool).unwrap_or(false);
            if down {
                if window.0.elapsed() >= Duration::from_secs(1) {
                    *window = (Instant::now(), 0);
                }
                if window.1 >= MAX_PRESSES_PER_SEC || !held.insert(key) {
                    return None;
                }
                window.1 += 1;
            } else if !held.remove(&key) {
                return None;
            }
            press(app, key, down, shift);
        }
        "stop" => {
            let state = app.state::<Mutex<AppCore>>();
            let core = state.lock().ok()?;
            core.audio.handle_key(&core.keymap, core.prefs.loudness_target, 0x01, true, false);
        }
        "bank" if allow_banks => {
            let idx = usize::try_from(msg.get("idx").and_then(Value::as_u64)?).ok()?;
            if window.0.elapsed() >= Duration::from_secs(1) {
                *window = (Instant::now(), 0);
            }
            if window.1 + BANK_COST > MAX_PRESSES_PER_SEC {
                return None;
            }
            window.1 += BANK_COST;
            // Let go first: a key-up after the switch would release the other bank's slot.
            for key in held.drain() {
                press(app, key, false, false);
            }
            let state = app.state::<Mutex<AppCore>>();
            let mut core = state.lock().ok()?;
            if idx < core.keymap.banks.len() && idx != core.keymap.active_bank {
                core.keymap.active_bank = idx;
                let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
                core.audio.sync_bank(&map, target);
                let _ = app.emit("state", core.snapshot());
            }
        }
        _ => {}
    }
    None
}

fn press(app: &AppHandle, key: u16, down: bool, shift: bool) {
    let state = app.state::<Mutex<AppCore>>();
    let Ok(core) = state.lock() else { return };
    core.audio.handle_key(&core.keymap, core.prefs.loudness_target, key, down, shift);
    let _ = app.emit(if down { "key-down" } else { "key-up" }, json!({ "key": key, "remote": true }));
}

#[cfg(test)]
mod tests {
    use super::host_is_address;

    #[test]
    fn only_addresses_pass_the_host_check() {
        for ok in ["192.168.1.5:7777", "localhost:7777", "127.0.0.1", "[::1]:7777", "LOCALHOST:7778"] {
            assert!(host_is_address(ok), "{ok}");
        }
        for bad in ["evil.com:7777", "evil.com", "", "192.168.1.5.nip.io:7777"] {
            assert!(!host_is_address(bad), "{bad}");
        }
    }
}
