//! "Your devices": the desktop side of built-in sync (`qassa-sync`).
//!
//! Shared: the brand kit folder, the projects in the library (top-level
//! `.qassa` files, with the media they point at), and a few settings the UI
//! passes in. Kept per device: AI models, the device profile, the own key,
//! and copied voices (unless the person turns sharing them on).
//! Settings for sync itself live in `sync/settings.json`.

use qassa_sync::node::{Config, Event, InviteInfo, Network, Node, Status};
use qassa_sync::{Applied, Collection, Policy};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct SyncState {
    node: Mutex<Option<Node>>,
    /// The project open in the editor, kept even before sync is up so it is
    /// protected as soon as a node starts.
    open: Mutex<Option<String>>,
}

impl SyncState {
    /// Puts a freshly started node in place, holding the open project there too.
    fn install(&self, node: Node) {
        if let Some(open) = self.open.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            node.opened(Path::new(&open));
        }
        *self.node.lock().unwrap_or_else(PoisonError::into_inner) = Some(node);
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    /// "everywhere" or "localOnly".
    network: String,
    name: Option<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { network: "everywhere".into(), name: None }
    }
}

fn sync_dir(app: &AppHandle) -> Result<PathBuf, String> {
    match std::env::var_os("QASSA_PROJECTS_DIR") {
        Some(d) => Ok(PathBuf::from(d).join(".sync")),
        None => Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("sync")),
    }
}

fn load_settings(dir: &Path) -> Settings {
    std::fs::read(dir.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_settings(dir: &Path, s: &Settings) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("settings.json"), serde_json::to_vec_pretty(s).unwrap_or_default()).map_err(|e| e.to_string())
}

/// This computer's name as people know it, e.g. "kubuntu-desk". Never
/// "localhost", which names no device in particular.
fn host_name() -> String {
    device_name(crate::sysfacts::host_name())
}

fn device_name(said: Option<String>) -> String {
    said.filter(|h| !h.trim().is_empty() && !h.trim().eq_ignore_ascii_case("localhost")).unwrap_or_else(|| "My computer".into())
}

fn network(s: &Settings) -> Network {
    match (std::env::var("QASSA_SYNC_NETWORK").as_deref(), s.network.as_str()) {
        (Ok("test"), _) => Network::Test,
        (_, "localOnly") => Network::LocalOnly,
        _ => Network::Everywhere,
    }
}

async fn start_node(app: AppHandle) -> Result<Node, String> {
    let dir = sync_dir(&app)?;
    let settings = load_settings(&dir);
    let mut collections = vec![
        Collection::new("brand", crate::brand::kit_dir(&app)?, Policy::LastWins).depth(0),
        Collection::new("projects", crate::projects::projects_dir(&app)?, Policy::KeepBoth).only(&["qassa"]).with_media().depth(0),
    ];
    // Copied voices stay on this computer unless the person turned sharing on.
    // Deleting the last voice is a deletion like any other (it reaches the
    // other devices), so an emptied folder is trusted.
    if crate::myvoice::sync_on(&app) {
        collections.push(Collection::new("voices", crate::myvoice::profiles_dir(&app)?, Policy::LastWins).depth(1).trust_empty());
    }
    let cfg = Config {
        dir,
        name: settings.name.clone().unwrap_or_else(host_name),
        platform: std::env::consts::OS.into(),
        collections,
        network: network(&settings),
        interval: Duration::from_secs(20),
    };
    let events = app.clone();
    Node::start(cfg, move |e| {
        let _ = match &e {
            Event::Changed { applied, .. } => events.emit("sync-changed", applied),
            Event::JoinRequest { device } => events.emit("sync-join-request", device),
            Event::JoinEnded => events.emit("sync-join-ended", ()),
            Event::Status => events.emit("sync-status", ()),
        };
    })
    .await
}

/// Starts sync in the background; the app works the same until it is up.
pub fn start(app: &AppHandle) {
    if std::env::var("QASSA_SYNC").as_deref() == Ok("0") {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match start_node(app.clone()).await {
            Ok(node) => {
                app.state::<SyncState>().install(node);
                let _ = app.emit("sync-status", ());
            }
            Err(e) => eprintln!("sync: {e}"),
        }
    });
}

fn node(state: &State<SyncState>) -> Result<Node, String> {
    state.node.lock().unwrap_or_else(PoisonError::into_inner).clone().ok_or_else(|| "Sync is still starting. Try again in a moment.".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncView {
    #[serde(flatten)]
    status: Status,
    ready: bool,
    local_only: bool,
}

#[tauri::command]
pub fn sync_status(state: State<SyncState>) -> Option<SyncView> {
    let n = node(&state).ok()?;
    let status = n.status();
    let local_only = status.network == Network::LocalOnly;
    Some(SyncView { status, ready: true, local_only })
}

#[tauri::command]
pub async fn sync_invite(state: State<'_, SyncState>) -> Result<InviteInfo, String> {
    node(&state)?.invite().await
}

#[tauri::command]
pub fn sync_cancel_invite(state: State<SyncState>) {
    if let Ok(n) = node(&state) {
        n.cancel_invite();
    }
}

#[tauri::command]
pub fn sync_answer(state: State<SyncState>, allow: bool) {
    if let Ok(n) = node(&state) {
        n.answer(allow);
    }
}

/// Reaches the computer or phone showing `code` and returns its name, but
/// joins nothing yet: the person first sees "Join <name>?" and answers with
/// [`sync_join_finish`]. Until then nothing is copied anywhere.
#[tauri::command]
pub async fn sync_join(state: State<'_, SyncState>, code: String) -> Result<String, String> {
    Ok(node(&state)?.ask_join(&code).await?.name)
}

/// The answer to "Join <name>?": true joins and starts syncing, false
/// forgets the code. Returns the other device's name.
#[tauri::command]
pub fn sync_join_finish(state: State<SyncState>, join: bool) -> Result<String, String> {
    node(&state)?.finish_join(join)
}

#[tauri::command]
pub fn sync_now(state: State<SyncState>) {
    if let Ok(n) = node(&state) {
        n.sync_now();
    }
}

#[tauri::command]
pub fn sync_remove(state: State<SyncState>, id: String) -> Result<(), String> {
    node(&state)?.remove(&id);
    Ok(())
}

#[tauri::command]
pub fn sync_rename(app: AppHandle, state: State<SyncState>, name: String) -> Result<(), String> {
    let dir = sync_dir(&app)?;
    let mut s = load_settings(&dir);
    s.name = Some(name.trim().chars().take(60).collect());
    save_settings(&dir, &s)?;
    node(&state)?.rename(&name);
    Ok(())
}

/// Internet too, or the local network only. Restarts sync.
#[tauri::command]
pub async fn sync_set_local_only(app: AppHandle, state: State<'_, SyncState>, local_only: bool) -> Result<(), String> {
    let dir = sync_dir(&app)?;
    let mut s = load_settings(&dir);
    s.network = if local_only { "localOnly" } else { "everywhere" }.into();
    save_settings(&dir, &s)?;
    let old = state.node.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(old) = old {
        // Waits until the old node has stopped scanning and saved its index.
        old.shutdown().await;
    }
    let fresh = start_node(app.clone()).await?;
    state.install(fresh);
    let _ = app.emit("sync-status", ());
    Ok(())
}

/// A project was opened here (`opened`) and/or the previous one closed.
#[tauri::command]
pub async fn sync_project(state: State<'_, SyncState>, opened: Option<String>, closed: Option<String>) -> Result<Applied, String> {
    *state.open.lock().unwrap_or_else(PoisonError::into_inner) = opened.clone();
    let Ok(n) = node(&state) else { return Ok(Applied::default()) };
    // Closing looks for the last edits, which may hash new media: off the main thread.
    let applied = tauri::async_runtime::spawn_blocking(move || {
        let applied = closed.map(|c| n.closed(Path::new(&c))).unwrap_or_default();
        if let Some(o) = opened {
            n.opened(Path::new(&o));
        }
        applied
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(applied)
}

/// Another device's name if it has this project open right now.
#[tauri::command]
pub fn sync_open_elsewhere(state: State<SyncState>, path: String) -> Option<String> {
    node(&state).ok()?.open_elsewhere(Path::new(&path))
}

#[tauri::command]
pub fn sync_set_pref(state: State<SyncState>, key: String, value: serde_json::Value) {
    if let Ok(n) = node(&state) {
        n.set_pref(&key, value);
    }
}

#[tauri::command]
pub fn sync_prefs(state: State<SyncState>) -> HashMap<String, serde_json::Value> {
    node(&state).map(|n| n.prefs()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_never_called_localhost() {
        assert_eq!(device_name(Some("kubuntu-desk".into())), "kubuntu-desk");
        assert_eq!(device_name(Some("localhost".into())), "My computer");
        assert_eq!(device_name(Some("  ".into())), "My computer");
        assert_eq!(device_name(None), "My computer");
    }
}
