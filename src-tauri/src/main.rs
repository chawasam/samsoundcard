#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod commands;
mod elevation;
mod keyhook;
mod midi;
mod model;
mod recorder;
mod remote;
mod soundplant;
mod store;
mod undo;
mod update;

use commands::AppCore;
use keyhook::{Combo, HookEvent};
use model::Keymap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

fn read_keymap(path: &Path, prefs: &mut model::Prefs) -> Result<(Keymap, Vec<String>), String> {
    let mut keymap = store::load_keymap(path)?;
    let dir = path.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
    let last = prefs
        .recent_files
        .first()
        .and_then(|p| Path::new(p).parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| dir.clone());
    let missing = store::resolve_missing(&mut keymap, &dir, &last);
    store::push_recent(prefs, &path.to_string_lossy());
    Ok((keymap, missing))
}

fn setup(app: &mut tauri::App) -> Result<(), String> {
    let handle = app.handle().clone();
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let mut prefs = store::load_prefs(&config_dir);
    let audio = audio::AudioService::new(handle.clone(), prefs.output_device.clone(), prefs.buffer_frames);
    let shared = Arc::new(midi::MidiShared::new());

    // A window opened with "File > New window" starts empty: it exists to play a second set
    // to a different output, not to mirror the first window's keys.
    let extra = is_extra_window();
    if extra {
        prefs.background_input = false;
    }
    let arg = std::env::args().nth(1).filter(|a| a.ends_with(".sscmap"));
    let launched_with_file = arg.is_some();
    let recent = prefs
        .recent_files
        .first()
        .cloned()
        .filter(|p| !extra && Path::new(p).exists());
    let mut keymap = Keymap::default();
    let mut path = None;
    let mut missing = Vec::new();
    let mut dirty = false;
    if let Some(file) = arg.or(recent) {
        let file = Path::new(&file);
        // An unreadable keymap falls back to the copy kept by the last save; it opens as
        // unsaved so the next save repairs the file.
        let loaded = read_keymap(file, &mut prefs)
            .map(|r| (r, false))
            .or_else(|_| read_keymap(&file.with_extension("sscmap.bak"), &mut prefs).map(|r| (r, true)));
        if let Ok(((map, miss), from_backup)) = loaded {
            keymap = map;
            path = Some(store::plain(file));
            missing = miss;
            dirty = from_backup;
        }
        if dirty {
            prefs.recent_files.retain(|p| !p.ends_with(".bak"));
            store::push_recent(&mut prefs, &file.to_string_lossy());
        }
    }
    // The last session ended without a normal exit while it had unsaved changes: bring them
    // back, still unsaved, instead of the last saved file.
    let recovered = !extra && !launched_with_file && {
        match store::take_recovery(&config_dir) {
            Some((map, from)) => {
                keymap = map;
                let dir = from.as_deref().and_then(Path::parent).unwrap_or(&config_dir).to_path_buf();
                missing = store::resolve_missing(&mut keymap, &dir, &dir);
                path = from;
                dirty = true;
                true
            }
            None => false,
        }
    };
    let enabled = prefs.background_input;
    let combo = prefs.background_combo.clone();
    let thai = prefs.language == "th";
    let core = AppCore {
        keymap,
        path,
        dirty,
        prefs,
        undo: undo::UndoStack::new(),
        audio,
        config_dir,
        midi: shared.clone(),
        input: None,
        missing,
        layout: commands::current_layout(),
    };
    app.manage(Mutex::new(core));
    {
        let state = app.state::<Mutex<AppCore>>();
        if let Ok(core) = state.lock() {
            // Not just sync_bank: the saved fade curve and duck ramp must reach the engine too.
            commands::resync_engine(&core);
            let _ = handle.emit("state", core.snapshot());
        };
    }
    if !extra {
        autosave(handle.clone());
    }
    if recovered {
        let handle = handle.clone();
        std::thread::spawn(move || {
            // After the window has loaded and listens for toasts.
            std::thread::sleep(std::time::Duration::from_secs(4));
            let _ = handle.emit("toast", serde_json::json!({ "level": "warn", "key": "toast.recovered", "ms": 12000 }));
        });
    }

    let show_label = if thai { "แสดงหน้าต่าง" } else { "Show window" };
    let stop_label = if thai { "หยุดเสียงทั้งหมด" } else { "Stop all sounds" };
    let quit_label = if thai { "ออก" } else { "Quit" };
    let show_item = MenuItem::with_id(app, "show", show_label, true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let stop_item = MenuItem::with_id(app, "stop", stop_label, true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let quit_item = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let menu = Menu::with_items(app, &[&show_item, &stop_item, &quit_item])
        .map_err(|e| e.to_string())?;
    let mut tray = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("SamSoundCard");
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    let _tray = tray
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            "stop" => {
                if let Some(state) = app.try_state::<Mutex<AppCore>>() {
                    if let Ok(core) = state.lock() {
                        core.audio.send(engine::Cmd::StopAll { fade: false });
                    }
                }
            }
            "quit" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.close();
                }
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
        })
        .build(app)
        .map_err(|e| e.to_string())?;

    midi::start(handle.clone(), shared);
    let hook_app = handle.clone();
    if keyhook::init(move |ev| on_hook(&hook_app, ev)).is_ok() {
        keyhook::set(enabled, Combo::parse(combo.as_deref()));
    } else {
        // Security software can block low-level hooks. Keep the app usable, background keys off.
        let state = app.state::<Mutex<AppCore>>();
        if let Ok(mut core) = state.lock() {
            core.prefs.background_input = false;
            let _ = handle.emit("state", core.snapshot());
        };
        let _ = handle.emit("toast", serde_json::json!({ "level": "error", "key": "toast.hookFailed" }));
    }
    elevation::start_watch(handle.clone());
    remote::init(&handle);
    Ok(())
}

fn on_hook(app: &AppHandle, ev: HookEvent) {
    let state = match app.try_state::<Mutex<AppCore>>() {
        Some(s) => s,
        None => return,
    };
    // A panic elsewhere while holding the lock must not leave every key dead for the show.
    let mut core = state.lock().unwrap_or_else(|e| e.into_inner());
    match ev {
        HookEvent::Key { key, down, shift } => {
            let target = core.prefs.loudness_target;
            core.audio.handle_key(&core.keymap, target, key, down, shift);
            let _ = app.emit(if down { "key-down" } else { "key-up" }, serde_json::json!({ "key": key }));
        }
        HookEvent::Panic => {
            core.audio.send(engine::Cmd::Panic);
            core.prefs.background_input = false;
            let _ = store::save_prefs(&core.config_dir, &core.prefs);
            keyhook::set(false, Combo::parse(core.prefs.background_combo.as_deref()));
            let _ = app.emit("state", core.snapshot());
            let _ = app.emit("toast", serde_json::json!({ "level": "warn", "key": "toast.panicHookOff" }));
        }
        HookEvent::BankPrev | HookEvent::BankNext => {
            let n = core.keymap.banks.len();
            if n == 0 {
                return;
            }
            let cur = core.keymap.active_bank;
            core.keymap.active_bank = if matches!(ev, HookEvent::BankPrev) {
                (cur + n - 1) % n
            } else {
                (cur + 1) % n
            };
            let (map, target) = (core.keymap.clone(), core.prefs.loudness_target);
            core.audio.sync_bank(&map, target);
            let _ = app.emit("state", core.snapshot());
        }
    }
}

/// Every 30 s: unsaved changes go to the recovery file; once saved (or discarded) it goes away.
fn autosave(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last = String::new();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            let Some(state) = app.try_state::<Mutex<AppCore>>() else { continue };
            let (dirty, keymap, path, dir) = {
                let core = state.lock().unwrap_or_else(|e| e.into_inner());
                (core.dirty, core.keymap.clone(), core.path.clone(), core.config_dir.clone())
            };
            if !dirty {
                if !last.is_empty() {
                    store::clear_recovery(&dir);
                    last.clear();
                }
                continue;
            }
            let now = serde_json::to_string(&keymap).unwrap_or_default();
            if now != last && store::write_recovery(&dir, &keymap, path.as_deref()).is_ok() {
                last = now;
            }
        }
    });
}

fn open_second(app: &AppHandle, file: &str) {
    // The UI asks about unsaved changes first, then opens it like File > Open.
    let _ = app.emit("open-request", file);
}

pub(crate) fn is_extra_window() -> bool {
    std::env::args().any(|a| a == "--new-window")
}

fn main() {
    // A relaunch-as-admin waits for the old instance to quit before the single-instance guard.
    elevation::wait_for_parent();
    // Launching the app again (shortcut, file double-click) focuses the main window, so a
    // stray double-click never gives two windows that both answer the same keys. Extra windows
    // are opened on purpose from File > New window and skip the single-instance guard.
    let mut builder = tauri::Builder::default();
    if !is_extra_window() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(file) = argv.iter().skip(1).find(|a| a.ends_with(".sscmap")) {
                open_second(app, file);
            }
            // A second launch brings the one window back, also when it is hidden in the tray.
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| {
            if let WindowEvent::Resized(_) = event {
                if matches!(window.is_minimized(), Ok(true)) {
                    let minimize = window
                        .app_handle()
                        .try_state::<Mutex<AppCore>>()
                        .and_then(|state| state.lock().ok().map(|core| core.prefs.minimize_to_tray))
                        .unwrap_or(false);
                    if minimize {
                        let _ = window.hide();
                    }
                }
            }
        })
        .setup(|app| {
            setup(app).map_err(|e| -> Box<dyn std::error::Error> { Box::new(std::io::Error::other(e)) })?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            update::check_update,
            update::install_update,
            commands::new_keymap,
            commands::open_keymap,
            commands::save_keymap,
            commands::save_with_sounds,
            commands::import_soundplant,
            commands::assign_files,
            commands::update_key,
            commands::clear_key,
            commands::move_key,
            commands::set_global,
            commands::add_bank,
            commands::rename_bank,
            commands::remove_bank,
            commands::reset_bank,
            commands::open_new_window,
            commands::set_active_bank,
            commands::press_key,
            commands::release_key,
            commands::stop_all,
            commands::stop_normal,
            commands::stop_voice,
            commands::panic,
            commands::reset_limit_one_play,
            commands::undo,
            commands::redo,
            commands::get_peaks,
            commands::list_output_devices,
            commands::list_input_devices,
            commands::is_elevated,
            commands::relaunch_as_admin,
            commands::set_prefs,
            commands::start_input_recording,
            commands::stop_input_recording,
            commands::toggle_output_recording,
            commands::midi_list_inputs,
            commands::midi_learn_note,
            commands::midi_learn_cc,
            commands::open_in_editor,
            commands::reload_sound,
            commands::export_selection_wav,
            commands::reveal_in_explorer,
            remote::remote_info,
            remote::remote_start,
            remote::remote_stop,
            remote::remote_answer,
            remote::remote_kick,
            remote::remote_allow_banks
        ])
        .build(tauri::generate_context!())
        .expect("error while running SamSoundCard")
        .run(|app, event| {
            // A normal exit, whatever the user chose about unsaved changes: nothing to recover.
            if matches!(event, tauri::RunEvent::Exit) && !is_extra_window() {
                if let Ok(dir) = app.path().app_config_dir() {
                    store::clear_recovery(&dir);
                }
            }
        });
}
