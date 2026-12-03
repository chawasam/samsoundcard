//! In-app update from GitHub Releases. The webview gets no updater permission: it can only
//! call these two commands, so a page can never point the updater somewhere else. Every
//! download is checked against the ed25519 public key in tauri.conf.json before it runs.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Updater, UpdaterExt};

use crate::commands::AppCore;

/// The check is small; the download is a few MB on possibly slow Wi-Fi. reqwest's timeout covers
/// the whole body, so the download gets its own generous limit (still ends a dead connection).
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);

static INSTALLING: AtomicBool = AtomicBool::new(false);

#[derive(Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

/// Endpoints come from tauri.conf.json (GitHub first, then the jsDelivr mirror).
/// `SSC_UPDATE_URL` replaces them for testing; the signature check still applies.
fn updater(app: &AppHandle, timeout: Duration) -> Result<Updater, String> {
    let mut b = app.updater_builder().timeout(timeout);
    if let Ok(url) = std::env::var("SSC_UPDATE_URL") {
        let url = tauri::Url::parse(&url).map_err(|e| e.to_string())?;
        b = b.endpoints(vec![url]).map_err(|e| e.to_string())?;
    }
    b.build().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let update = updater(&app, CHECK_TIMEOUT)?.check().await.map_err(|e| e.to_string())?;
    Ok(update.map(|u| UpdateInfo { version: u.version, notes: u.body }))
}

/// Download, verify, then run the installer; on Windows the app exits when it starts.
/// The UI has already handled unsaved changes; this refuses while anything is playing.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    if busy(&app) {
        return Err("busy".into());
    }
    // The installer closes every SamSoundCard process without asking, including extra windows
    // with their own sounds and unsaved keymaps.
    if other_instances() {
        return Err("other windows".into());
    }
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err("already installing".into());
    }
    let result = download_and_install(&app).await;
    INSTALLING.store(false, Ordering::SeqCst);
    result
}

/// Anything playing or recording (or the state unreadable, to be safe): the install exits the
/// process with no cleanup, so a recording would be lost.
fn busy(app: &AppHandle) -> bool {
    app.try_state::<Mutex<AppCore>>()
        .and_then(|s| {
            s.lock()
                .ok()
                .map(|c| c.audio.is_busy() || c.input.is_some() || c.audio.is_output_recording())
        })
        .unwrap_or(true)
}

/// Another process of this same program (a "new window") is running.
#[cfg(windows)]
fn other_instances() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    let me = std::process::id();
    let Some(name) = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
    else {
        return false;
    };
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            if e.th32ProcessID != me && String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase() == name {
                found = true;
                break;
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

#[cfg(not(windows))]
fn other_instances() -> bool {
    false
}

async fn download_and_install(app: &AppHandle) -> Result<(), String> {
    let update = updater(app, DOWNLOAD_TIMEOUT)?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no update".to_string())?;
    let mut done: u64 = 0;
    let bytes = update
        .download(
            |chunk, total| {
                done += chunk as u64;
                let _ = app.emit("update-progress", serde_json::json!({ "done": done, "total": total }));
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    // A sound may have started during the download; installing now would cut it off.
    if busy(app) {
        return Err("busy".into());
    }
    update.install(bytes).map_err(|e| e.to_string())
}
