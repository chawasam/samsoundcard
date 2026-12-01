// commands.rs — Tauri commands and the shared backend state.

use crate::audio::AudioService;
use crate::midi::MidiShared;
use crate::model::{
    block_from, key_name, AppState, Bank, KeySlot, Keymap, Prefs, RecordingState,
};
use crate::recorder::{self, InputRecorder};
use crate::store;
use crate::undo::UndoStack;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppCore {
    pub keymap: Keymap,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub prefs: Prefs,
    pub undo: UndoStack,
    pub audio: AudioService,
    pub config_dir: PathBuf,
    pub midi: Arc<MidiShared>,
    pub input: Option<InputRecorder>,
    pub missing: Vec<String>,
    pub layout: String,
}

impl AppCore {
    pub fn snapshot(&self) -> AppState {
        AppState {
            keymap: self.keymap.clone(),
            path: self.path.as_ref().map(|p| p.to_string_lossy().to_string()),
            dirty: self.dirty,
            prefs: self.prefs.clone(),
            can_undo: self.undo.can_undo(),
            can_redo: self.undo.can_redo(),
            missing: self.missing.clone(),
            recording: RecordingState {
                input: self.input.is_some(),
                output: self.audio.is_output_recording(),
            },
            layout: self.layout.clone(),
        }
    }
}

fn emit_state(app: &AppHandle, core: &AppCore) {
    let _ = app.emit("state", core.snapshot());
}

fn merge<T: Serialize + DeserializeOwned>(target: &mut T, patch: Value) -> Result<(), String> {
    let mut base = serde_json::to_value(&*target).map_err(|e| e.to_string())?;
    if let (Some(dst), Some(src)) = (base.as_object_mut(), patch.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    *target = serde_json::from_value(base).map_err(|e| e.to_string())?;
    Ok(())
}

fn slot_file(core: &AppCore, bank: usize, key: u16) -> Result<String, String> {
    core.keymap
        .slot(bank, key)
        .and_then(|s| s.file.clone())
        .ok_or_else(|| "no sample assigned".to_string())
}

pub fn current_layout() -> String {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
        let hkl = unsafe { GetKeyboardLayout(0) };
        let lang = hkl.0 as usize & 0xFFFF;
        if lang == 0x041E {
            return "th".into();
        }
    }
    "us".into()
}

#[tauri::command]
pub fn get_state(state: State<'_, Mutex<AppCore>>) -> Result<AppState, String> {
    Ok(state.lock().map_err(|e| e.to_string())?.snapshot())
}

#[tauri::command]
pub fn new_keymap(app: AppHandle, state: State<'_, Mutex<AppCore>>) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    core.undo.clear();
    core.keymap = Keymap::default();
    core.path = None;
    core.dirty = false;
    core.missing.clear();
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn open_keymap(app: AppHandle, state: State<'_, Mutex<AppCore>>, path: String) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let map = store::load_keymap(Path::new(&path))?;
    let dir = Path::new(&path).parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
    let last = core
        .prefs
        .recent_files
        .first()
        .and_then(|p| Path::new(p).parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| dir.clone());
    core.undo.clear();
    core.keymap = map;
    let miss = store::resolve_missing(&mut core.keymap, &dir, &last);
    core.missing = miss;
    core.path = Some(store::plain(Path::new(&path)));
    core.dirty = false;
    store::push_recent(&mut core.prefs, &path);
    let _ = store::save_prefs(&core.config_dir, &core.prefs);
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn save_keymap(app: AppHandle, state: State<'_, Mutex<AppCore>>, path: Option<String>) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let target = path
        .map(PathBuf::from)
        .or_else(|| core.path.clone())
        .ok_or_else(|| "no path".to_string())?;
    store::save_keymap(&core.keymap, &target)?;
    store::push_recent(&mut core.prefs, &target.to_string_lossy());
    let _ = store::save_prefs(&core.config_dir, &core.prefs);
    core.path = Some(target);
    core.dirty = false;
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub async fn save_with_sounds(app: AppHandle, state: State<'_, Mutex<AppCore>>, dir: String) -> Result<(), String> {
    let keymap = state.lock().map_err(|e| e.to_string())?.keymap.clone();
    let path = store::save_with_sounds(&keymap, Path::new(&dir))?;
    let mut core = state.lock().map_err(|e| e.to_string())?;
    core.path = Some(path);
    core.dirty = false;
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn import_soundplant(app: AppHandle, state: State<'_, Mutex<AppCore>>, path: String) -> Result<crate::soundplant::ImportReport, String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let imported = crate::soundplant::import(Path::new(&path))?;
    let snap = core.keymap.clone();
    core.undo.push(snap);
    if let Some(v) = imported.master_volume {
        core.keymap.global.master_volume = v;
        core.audio.send(engine::Cmd::SetMaster { gain: v });
    }
    core.keymap.banks.push(imported.bank);
    core.keymap.active_bank = core.keymap.banks.len() - 1;
    core.dirty = true;
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(&app, &core);
    Ok(imported.report)
}

#[tauri::command]
pub fn assign_files(app: AppHandle, state: State<'_, Mutex<AppCore>>, bank: usize, key: u16, paths: Vec<String>) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    if core.keymap.bank(bank).is_none() {
        return Err("no such bank".into());
    }
    let snap = core.keymap.clone();
    core.undo.push(snap);
    // Files fill keys in layout order from the dropped key, within its block of the keyboard.
    let targets = block_from(key);
    if targets.is_empty() {
        return Err("this key cannot hold a sound".into());
    }
    if paths.len() > targets.len() {
        let _ = app.emit(
            "toast",
            serde_json::json!({ "level": "warn", "key": "toast.filesSkipped", "vars": { "n": paths.len() - targets.len() } }),
        );
    }
    for (path, k) in paths.iter().zip(targets.iter().copied()) {
        let slot = core
            .keymap
            .bank_mut(bank)
            .unwrap()
            .keys
            .entry(key_name(k))
            .or_insert_with(KeySlot::default);
        slot.file = Some(path.clone());
        slot.duration = None;
        slot.lufs = None;
    }
    core.dirty = true;
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn update_key(app: AppHandle, state: State<'_, Mutex<AppCore>>, bank: usize, key: u16, patch: Value) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    if core.keymap.slot(bank, key).is_none() {
        return Err("no such key".into());
    }
    let snap = core.keymap.clone();
    core.undo.push_coalesced(snap);
    let mut slot = core
        .keymap
        .slot(bank, key)
        .cloned()
        .ok_or_else(|| "no such key".to_string())?;
    merge(&mut slot, patch)?;
    if let Some(s) = core.keymap.slot_mut(bank, key) {
        *s = slot.clone();
    }
    core.dirty = true;
    core.audio.set_params(key, slot.to_params(core.prefs.loudness_target));
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn clear_key(app: AppHandle, state: State<'_, Mutex<AppCore>>, bank: usize, key: u16) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let snap = core.keymap.clone();
    core.undo.push(snap);
    if let Some(b) = core.keymap.bank_mut(bank) {
        b.keys.remove(&key_name(key));
    }
    core.audio.clear_slot(key);
    core.dirty = true;
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn move_key(app: AppHandle, state: State<'_, Mutex<AppCore>>, from_bank: usize, from_key: u16, to_bank: usize, to_key: u16, copy: bool) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    if core.keymap.bank(from_bank).is_none() || core.keymap.bank(to_bank).is_none() {
        return Err("no such bank".into());
    }
    if !copy && from_bank == to_bank && from_key == to_key {
        return Ok(());
    }
    let snap = core.keymap.clone();
    core.undo.push(snap);
    let source = core.keymap.slot(from_bank, from_key).cloned();
    let target = core.keymap.slot(to_bank, to_key).cloned();
    if !copy {
        core.keymap.bank_mut(from_bank).unwrap().keys.remove(&key_name(from_key));
        if let Some(t) = target {
            core.keymap.bank_mut(from_bank).unwrap().keys.insert(key_name(from_key), t);
        }
    }
    match source {
        Some(s) => {
            core.keymap.bank_mut(to_bank).unwrap().keys.insert(key_name(to_key), s);
        }
        None => {
            core.keymap.bank_mut(to_bank).unwrap().keys.remove(&key_name(to_key));
        }
    }
    core.dirty = true;
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn reset_bank(app: AppHandle, state: State<'_, Mutex<AppCore>>, bank: usize) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    if core.keymap.bank(bank).is_none() {
        return Err("no such bank".into());
    }
    // Clears every key of the bank (undoable). No sounds ship with the app.
    let snap = core.keymap.clone();
    core.undo.push(snap);
    if let Some(b) = core.keymap.bank_mut(bank) {
        b.keys.clear();
    }
    core.dirty = true;
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn open_new_window() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe)
        .arg("--new-window")
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Push globals, prefs and the active bank into the engine (after a stream rebuild the engine
/// starts empty).
pub fn resync_engine(core: &AppCore) {
    let global = &core.keymap.global;
    core.audio.send(engine::Cmd::SetMaster { gain: global.master_volume });
    core.audio.send(engine::Cmd::SetLimiter(global.limiter.to_engine()));
    let curve = if core.prefs.fade_curve == "exponential" {
        engine::FadeCurve::Exponential
    } else {
        engine::FadeCurve::Linear
    };
    core.audio.send(engine::Cmd::SetFadeCurve(curve));
    core.audio.send(engine::Cmd::SetDuckRamp { secs: core.prefs.duck_ramp });
    let map = core.keymap.clone();
    core.audio.sync_bank(&map, core.prefs.loudness_target);
}

#[tauri::command]
pub fn set_global(app: AppHandle, state: State<'_, Mutex<AppCore>>, patch: Value) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let snap = core.keymap.clone();
    core.undo.push(snap);
    let mut global = core.keymap.global.clone();
    merge(&mut global, patch)?;
    core.keymap.global = global.clone();
    core.audio.send(engine::Cmd::SetMaster { gain: global.master_volume });
    core.audio.send(engine::Cmd::SetLimiter(global.limiter.to_engine()));
    core.dirty = true;
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn add_bank(app: AppHandle, state: State<'_, Mutex<AppCore>>, name: String) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let snap = core.keymap.clone();
    core.undo.push(snap);
    core.keymap.banks.push(Bank::new(name));
    core.keymap.active_bank = core.keymap.banks.len() - 1;
    core.dirty = true;
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn rename_bank(app: AppHandle, state: State<'_, Mutex<AppCore>>, idx: usize, name: String) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let snap = core.keymap.clone();
    core.undo.push(snap);
    if let Some(b) = core.keymap.bank_mut(idx) {
        b.name = name;
    }
    core.dirty = true;
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn remove_bank(app: AppHandle, state: State<'_, Mutex<AppCore>>, idx: usize) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    if core.keymap.banks.len() <= 1 || idx >= core.keymap.banks.len() {
        return Err("cannot remove bank".into());
    }
    let snap = core.keymap.clone();
    core.undo.push(snap);
    core.keymap.banks.remove(idx);
    core.keymap.clamp_active();
    core.dirty = true;
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn set_active_bank(app: AppHandle, state: State<'_, Mutex<AppCore>>, idx: usize) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    if idx >= core.keymap.banks.len() {
        return Err("no such bank".into());
    }
    core.keymap.active_bank = idx;
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn press_key(app: AppHandle, state: State<'_, Mutex<AppCore>>, key: u16, shift: bool) -> Result<(), String> {
    let core = state.lock().map_err(|e| e.to_string())?;
    core.audio.handle_key(&core.keymap, core.prefs.loudness_target, key, true, shift);
    let _ = app.emit("key-down", json!({ "key": key }));
    Ok(())
}

#[tauri::command]
pub fn release_key(app: AppHandle, state: State<'_, Mutex<AppCore>>, key: u16) -> Result<(), String> {
    let core = state.lock().map_err(|e| e.to_string())?;
    core.audio.handle_key(&core.keymap, core.prefs.loudness_target, key, false, false);
    let _ = app.emit("key-up", json!({ "key": key }));
    Ok(())
}

#[tauri::command]
pub fn stop_all(state: State<'_, Mutex<AppCore>>, fade: bool) -> Result<(), String> {
    state.lock().map_err(|e| e.to_string())?.audio.send(engine::Cmd::StopAll { fade });
    Ok(())
}

#[tauri::command]
pub fn stop_voice(state: State<'_, Mutex<AppCore>>, voice: u32, fade: bool) -> Result<(), String> {
    state.lock().map_err(|e| e.to_string())?.audio.send(engine::Cmd::StopVoice { voice, fade });
    Ok(())
}

#[tauri::command]
pub fn stop_normal(state: State<'_, Mutex<AppCore>>, fade: bool) -> Result<(), String> {
    state.lock().map_err(|e| e.to_string())?.audio.send(engine::Cmd::StopNormal { fade });
    Ok(())
}

#[tauri::command]
pub fn panic(state: State<'_, Mutex<AppCore>>) -> Result<(), String> {
    state.lock().map_err(|e| e.to_string())?.audio.send(engine::Cmd::Panic);
    Ok(())
}

#[tauri::command]
pub fn reset_limit_one_play(state: State<'_, Mutex<AppCore>>) -> Result<(), String> {
    state.lock().map_err(|e| e.to_string())?.audio.send(engine::Cmd::ResetLimitOnePlay);
    Ok(())
}

#[tauri::command]
pub fn undo(app: AppHandle, state: State<'_, Mutex<AppCore>>) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let current = core.keymap.clone();
    if let Some(prev) = core.undo.undo(current) {
        core.keymap = prev;
        core.dirty = true;
        let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
        core.audio.sync_bank(&map, target);
        emit_state(&app, &core);
    }
    Ok(())
}

#[tauri::command]
pub fn redo(app: AppHandle, state: State<'_, Mutex<AppCore>>) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let current = core.keymap.clone();
    if let Some(next) = core.undo.redo(current) {
        core.keymap = next;
        core.dirty = true;
        let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
        core.audio.sync_bank(&map, target);
        emit_state(&app, &core);
    }
    Ok(())
}

#[tauri::command]
pub fn get_peaks(state: State<'_, Mutex<AppCore>>, bank: usize, key: u16) -> Result<Vec<[f32; 2]>, String> {
    let core = state.lock().map_err(|e| e.to_string())?;
    Ok(match core.keymap.slot(bank, key).and_then(|s| s.file.as_ref()) {
        Some(f) => core.audio.peaks(Path::new(f)),
        None => Vec::new(),
    })
}

/// Called every few seconds: a file that was missing when the keymap opened (e.g. on a USB
/// drive plugged in later) comes back on its key without a restart.
pub fn revive_missing(app: &AppHandle) {
    let state = match app.try_state::<Mutex<AppCore>>() {
        Some(s) => s,
        None => return,
    };
    let missing = match state.lock() {
        Ok(core) => core.missing.clone(),
        Err(_) => return,
    };
    // Probe outside the lock: a dead network path can take seconds.
    let back: Vec<String> = missing.into_iter().filter(|f| Path::new(f).exists()).collect();
    if back.is_empty() {
        return;
    }
    let mut core = match state.lock() {
        Ok(c) => c,
        Err(_) => return,
    };
    for f in &back {
        core.audio.evict(Path::new(f));
    }
    core.missing.retain(|f| !back.contains(f));
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(app, &core);
}

#[tauri::command]
pub fn list_output_devices() -> Result<Vec<String>, String> {
    Ok(engine::output::list_output_devices())
}

#[tauri::command]
pub fn list_input_devices() -> Result<Vec<String>, String> {
    Ok(recorder::list_input_devices())
}

#[tauri::command]
pub fn is_elevated() -> bool {
    crate::elevation::is_elevated()
}

/// Start an elevated copy (UAC prompt) and quit. Async: the UAC prompt can stay open a while
/// and must not block the main thread. The UI has already dealt with unsaved changes.
#[tauri::command]
pub async fn relaunch_as_admin(app: AppHandle, state: State<'_, Mutex<AppCore>>) -> Result<bool, String> {
    {
        let core = state.lock().map_err(|e| e.to_string())?;
        if core.input.is_some() || core.audio.is_output_recording() {
            return Err("stop recording first".into());
        }
    }
    match crate::elevation::relaunch_as_admin() {
        Ok(()) => {
            app.exit(0);
            Ok(true)
        }
        // The user said No at the UAC prompt: keep running, nothing to report as an error.
        Err(e) if e == "cancelled" => Ok(false),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub fn set_prefs(app: AppHandle, state: State<'_, Mutex<AppCore>>, patch: Value) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let old = core.prefs.clone();
    let mut prefs = core.prefs.clone();
    merge(&mut prefs, patch)?;
    let device_changed = old.output_device != prefs.output_device || old.buffer_frames != prefs.buffer_frames;
    core.prefs = prefs.clone();
    if !crate::is_extra_window() {
        let _ = store::save_prefs(&core.config_dir, &prefs);
    }
    if device_changed {
        core.audio.rebuild(prefs.output_device.clone(), prefs.buffer_frames);
        resync_engine(&core);
    }
    crate::keyhook::set(
        prefs.background_input,
        crate::keyhook::Combo::parse(prefs.background_combo.as_deref()),
    );
    let curve = if prefs.fade_curve == "exponential" {
        engine::FadeCurve::Exponential
    } else {
        engine::FadeCurve::Linear
    };
    core.audio.send(engine::Cmd::SetFadeCurve(curve));
    core.audio.send(engine::Cmd::SetDuckRamp { secs: prefs.duck_ramp });
    let map = core.keymap.clone();
    core.audio.sync_bank(&map, prefs.loudness_target);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub fn start_input_recording(app: AppHandle, state: State<'_, Mutex<AppCore>>, device: Option<String>, stereo: bool, monitor: bool) -> Result<(), String> {
    let _ = monitor;
    let mut core = state.lock().map_err(|e| e.to_string())?;
    if core.input.is_some() {
        return Err("already recording".into());
    }
    let dir = app
        .path()
        .document_dir()
        .map_err(|e| e.to_string())?
        .join("SamSoundCard")
        .join("Recordings");
    core.input = Some(InputRecorder::start(device.as_deref(), stereo, &dir)?);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub async fn stop_input_recording(app: AppHandle, state: State<'_, Mutex<AppCore>>, save: bool, bank: Option<usize>, key: Option<u16>) -> Result<Option<String>, String> {
    let mut rec = state
        .lock()
        .map_err(|e| e.to_string())?
        .input
        .take()
        .ok_or_else(|| "not recording".to_string())?;
    // Finalising and trimming a long take rewrites the whole file: do it without the lock.
    let result = rec.stop(save);
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let path = match result {
        Ok(path) => path,
        Err(e) => {
            // Keep the recorder (and its .part file) so the take is not lost.
            core.input = Some(rec);
            emit_state(&app, &core);
            return Err(e);
        }
    };
    let saved = path.clone();
    if let Some(path) = path {
        let snap = core.keymap.clone();
        core.undo.push(snap);
        // Recording into an empty key is the normal case: create the slot.
        if let (Some(bank), Some(key)) = (bank, key) {
            if let Some(b) = core.keymap.banks.get_mut(bank) {
                let slot = b.keys.entry(crate::model::key_name(key)).or_default();
                slot.file = Some(path);
                slot.duration = None;
                slot.lufs = None;
            }
        }
        core.dirty = true;
        let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
        core.audio.sync_bank(&map, target);
    }
    emit_state(&app, &core);
    Ok(saved)
}

#[tauri::command]
pub fn toggle_output_recording(app: AppHandle, state: State<'_, Mutex<AppCore>>) -> Result<Option<String>, String> {
    let core = state.lock().map_err(|e| e.to_string())?;
    let result = if core.audio.is_output_recording() {
        core.audio.stop_output_recording()
    } else {
        core.audio.start_output_recording()?;
        None
    };
    emit_state(&app, &core);
    Ok(result)
}

#[tauri::command]
pub fn midi_list_inputs() -> Result<Vec<String>, String> {
    Ok(crate::midi::list_inputs())
}

#[tauri::command]
pub fn midi_learn_note(state: State<'_, Mutex<AppCore>>, bank: usize, key: u16) -> Result<(), String> {
    state.lock().map_err(|e| e.to_string())?.midi.learn_note(bank, key);
    Ok(())
}

#[tauri::command]
pub fn midi_learn_cc(state: State<'_, Mutex<AppCore>>, rule_index: usize, keys: Vec<u16>) -> Result<(), String> {
    state.lock().map_err(|e| e.to_string())?.midi.learn_cc(rule_index, keys);
    Ok(())
}

#[tauri::command]
pub fn open_in_editor(state: State<'_, Mutex<AppCore>>, bank: usize, key: u16) -> Result<(), String> {
    let core = state.lock().map_err(|e| e.to_string())?;
    let file = slot_file(&core, bank, key)?;
    if !store::is_sound_path(&file) {
        return Err("not a sound file".into());
    }
    tauri_plugin_opener::open_path(file, None::<String>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reload_sound(app: AppHandle, state: State<'_, Mutex<AppCore>>, bank: usize, key: u16) -> Result<(), String> {
    let mut core = state.lock().map_err(|e| e.to_string())?;
    let file = slot_file(&core, bank, key)?;
    core.audio.evict(Path::new(&file));
    if let Some(slot) = core.keymap.slot_mut(bank, key) {
        slot.duration = None;
        slot.lufs = None;
    }
    let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
    core.audio.sync_bank(&map, target);
    emit_state(&app, &core);
    Ok(())
}

#[tauri::command]
pub async fn export_selection_wav(state: State<'_, Mutex<AppCore>>, bank: usize, key: u16, path: String) -> Result<(), String> {
    let (slot, sample) = {
        let core = state.lock().map_err(|e| e.to_string())?;
        let slot = core
            .keymap
            .slot(bank, key)
            .cloned()
            .ok_or_else(|| "no such key".to_string())?;
        let file = slot.file.clone().ok_or_else(|| "no sample assigned".to_string())?;
        let sample = core.audio.ensure_sample(Path::new(&file))?;
        (slot, sample)
    };
    let rate = sample.rate;
    let start = (slot.start.max(0.0) * rate as f64) as usize;
    let end = slot
        .end
        .map(|e| (e.max(0.0) * rate as f64) as usize)
        .unwrap_or(sample.frames)
        .min(sample.frames);
    let start = start.min(end);
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(&path, spec).map_err(|e| e.to_string())?;
    for frame in start..end {
        let i = frame * 2;
        if i + 1 < sample.data.len() {
            writer.write_sample(sample.data[i]).map_err(|e| e.to_string())?;
            writer.write_sample(sample.data[i + 1]).map_err(|e| e.to_string())?;
        }
    }
    writer.finalize().map_err(|e| e.to_string())?;
    Ok(())
}
