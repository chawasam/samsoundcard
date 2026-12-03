// midi.rs — MIDI input, note mapping, CC rules and learn modes.

use crate::model::{parse_key, KeySlot, MidiCcRule, MidiNote};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
pub struct MidiShared {
    learn_note: Mutex<Option<(usize, u16)>>,
    learn_cc: Mutex<Option<(usize, Vec<u16>)>>,
}

impl MidiShared {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn learn_note(&self, bank: usize, key: u16) {
        if let Ok(mut n) = self.learn_note.lock() {
            *n = Some((bank, key));
        }
    }

    pub fn learn_cc(&self, rule_index: usize, keys: Vec<u16>) {
        if let Ok(mut c) = self.learn_cc.lock() {
            *c = Some((rule_index, keys));
        }
    }
}

enum Msg {
    Note { device: String, channel: u8, note: u8, on: bool },
    Cc { device: String, channel: u8, cc: u8, value: u8 },
}

pub fn list_inputs() -> Vec<String> {
    match midir::MidiInput::new("SamSoundCard") {
        Ok(input) => input
            .ports()
            .iter()
            .filter_map(|p| input.port_name(p).ok())
            .collect(),
        Err(_) => Vec::new(),
    }
}

pub fn start(app: AppHandle, shared: Arc<MidiShared>) {
    std::thread::spawn(move || run(app, shared));
}

fn run(app: AppHandle, shared: Arc<MidiShared>) {
    let (tx, rx) = std::sync::mpsc::channel::<Msg>();
    let mut connections: Vec<(String, midir::MidiInputConnection<()>)> = Vec::new();
    let mut connected: HashSet<String> = HashSet::new();
    let mut last_scan = Instant::now() - Duration::from_secs(10);
    loop {
        if last_scan.elapsed() >= Duration::from_secs(3) {
            last_scan = Instant::now();
            scan(&tx, &mut connections, &mut connected);
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(msg) => handle(&app, &shared, msg),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn scan(
    tx: &std::sync::mpsc::Sender<Msg>,
    connections: &mut Vec<(String, midir::MidiInputConnection<()>)>,
    connected: &mut HashSet<String>,
) {
    let probe = match midir::MidiInput::new("SamSoundCard scan") {
        Ok(p) => p,
        Err(_) => return,
    };
    let names: Vec<String> = probe
        .ports()
        .iter()
        .filter_map(|p| probe.port_name(p).ok())
        .collect();
    connections.retain(|(name, _)| {
        let alive = names.contains(name);
        if !alive {
            connected.remove(name);
        }
        alive
    });
    for name in names {
        if connected.contains(&name) {
            continue;
        }
        let input = match midir::MidiInput::new("SamSoundCard") {
            Ok(i) => i,
            Err(_) => continue,
        };
        let ports = input.ports();
        let index = match ports
            .iter()
            .position(|p| input.port_name(p).ok().as_deref() == Some(name.as_str()))
        {
            Some(i) => i,
            None => continue,
        };
        let port = &ports[index];
        let tx = tx.clone();
        let device = name.clone();
        let callback = move |_stamp: u64, message: &[u8], _: &mut ()| {
            if message.len() < 3 {
                return;
            }
            let status = message[0];
            let channel = (status & 0x0F) + 1;
            match status & 0xF0 {
                0x90 => {
                    let note = message[1];
                    let vel = message[2];
                    let msg = Msg::Note {
                        device: device.clone(),
                        channel,
                        note,
                        on: vel > 0,
                    };
                    let _ = tx.send(msg);
                }
                0x80 => {
                    let msg = Msg::Note {
                        device: device.clone(),
                        channel,
                        note: message[1],
                        on: false,
                    };
                    let _ = tx.send(msg);
                }
                0xB0 => {
                    let msg = Msg::Cc {
                        device: device.clone(),
                        channel,
                        cc: message[1],
                        value: message[2],
                    };
                    let _ = tx.send(msg);
                }
                _ => {}
            }
        };
        if let Ok(conn) = input.connect(port, "SamSoundCard input", callback, ()) {
            connections.push((name.clone(), conn));
            connected.insert(name);
        }
    }
}

fn handle(app: &AppHandle, shared: &Arc<MidiShared>, msg: Msg) {
    let state = match app.try_state::<Mutex<crate::commands::AppCore>>() {
        Some(s) => s,
        None => return,
    };
    let mut changed = false;
    {
        let mut core = match state.lock() {
            Ok(c) => c,
            Err(_) => return,
        };
        match msg {
            Msg::Note { device, channel, note, on } => {
                if let Some((bank, key)) = shared.learn_note.lock().ok().and_then(|mut n| n.take()) {
                    let snap = core.keymap.clone();
                    core.undo.push(snap);
                    if let Some(slot) = core.keymap.slot_mut(bank, key) {
                        slot.midi = Some(MidiNote {
                            device: Some(device),
                            channel,
                            note,
                        });
                    }
                    core.dirty = true;
                    changed = true;
                } else {
                    let bank = core.keymap.active_bank;
                    let keys = matching_keys(&core, bank, &device, channel, note);
                    let target = core.prefs.loudness_target;
                    for key in keys {
                        core.audio.handle_key(&core.keymap, target, key, on, false);
                    }
                }
            }
            Msg::Cc { device, channel, cc, value } => {
                if let Some((idx, keys)) = shared.learn_cc.lock().ok().and_then(|mut c| c.take()) {
                    let snap = core.keymap.clone();
                    core.undo.push(snap);
                    let old = core.keymap.global.midi_cc.get(idx).cloned().unwrap_or_default();
                    let rule = MidiCcRule {
                        device: Some(device),
                        channel,
                        cc,
                        param: if old.param.is_empty() { "volume".into() } else { old.param },
                        mode: if old.mode.is_empty() { "direct".into() } else { old.mode },
                        step: if old.step > 0.0 { old.step } else { 1.0 },
                        keys,
                    };
                    if core.keymap.global.midi_cc.len() <= idx {
                        core.keymap.global.midi_cc.resize(idx + 1, MidiCcRule::default());
                    }
                    core.keymap.global.midi_cc[idx] = rule;
                    core.dirty = true;
                    changed = true;
                } else {
                    changed = apply_cc(&mut core, &device, channel, cc, value);
                    if changed {
                        core.dirty = true;
                    }
                }
            }
        }
    }
    if changed {
        if let Ok(core) = state.lock() {
            let _ = app.emit("state", core.snapshot());
        };
    }
}

fn matching_keys(
    core: &crate::commands::AppCore,
    bank: usize,
    device: &str,
    channel: u8,
    note: u8,
) -> Vec<u16> {
    let mut out = Vec::new();
    if let Some(b) = core.keymap.bank(bank) {
        for (name, slot) in &b.keys {
            if let Some(m) = &slot.midi {
                let dev_ok = m.device.as_deref().map(|d| d == device).unwrap_or(true);
                let ch_ok = m.channel == 0 || m.channel == channel;
                if dev_ok && ch_ok && m.note == note {
                    if let Some(k) = parse_key(name) {
                        out.push(k);
                    }
                }
            }
        }
    }
    out
}

fn apply_cc(
    core: &mut crate::commands::AppCore,
    device: &str,
    channel: u8,
    cc: u8,
    value: u8,
) -> bool {
    let rules: Vec<MidiCcRule> = core
        .keymap
        .global
        .midi_cc
        .iter()
        .filter(|r| {
            let dev_ok = r.device.as_deref().map(|d| d == device).unwrap_or(true);
            (r.channel == 0 || r.channel == channel) && r.cc == cc && dev_ok
        })
        .cloned()
        .collect();
    if rules.is_empty() {
        return false;
    }
    let bank = core.keymap.active_bank;
    let target = core.prefs.loudness_target;
    let mut changed = false;
    for rule in rules {
        if rule.param == "masterVolume" {
            if let Some(v) = scaled(&rule, value, 0.0, 1.0, core.keymap.global.master_volume as f64)
            {
                core.keymap.global.master_volume = v as f32;
                core.audio.send(engine::Cmd::SetMaster { gain: core.keymap.global.master() });
                changed = true;
            }
            continue;
        }
        let keys: Vec<u16> = if rule.keys.is_empty() {
            match core.keymap.bank(bank) {
                Some(b) => b.keys.keys().filter_map(|k| parse_key(k)).collect(),
                None => Vec::new(),
            }
        } else {
            rule.keys.clone()
        };
        for key in keys {
            let duration = core
                .keymap
                .slot(bank, key)
                .and_then(|s| s.duration)
                .unwrap_or(10.0);
            let mut new_params = None;
            if let Some(slot) = core.keymap.slot_mut(bank, key) {
                let (lo, hi) = range_of(&rule.param, duration);
                let current = current_of(slot, &rule.param);
                if let Some(v) = scaled(&rule, value, lo, hi, current) {
                    if assign(slot, &rule.param, v) {
                        new_params = Some(slot.to_params(target));
                        changed = true;
                    }
                }
            }
            if let Some(p) = new_params {
                core.audio.set_params(key, p);
            }
        }
    }
    changed
}

fn range_of(param: &str, duration: f64) -> (f64, f64) {
    match param {
        "volume" | "masterVolume" => (0.0, 1.0),
        "pan" => (-1.0, 1.0),
        "speed" => (-24.0, 24.0),
        "fadeIn" | "fadeOut" => (0.0, 5.0),
        "start" | "end" => (0.0, duration.max(0.01)),
        _ => (0.0, 1.0),
    }
}

fn current_of(slot: &KeySlot, param: &str) -> f64 {
    match param {
        "volume" => slot.volume as f64,
        "pan" => slot.pan as f64,
        "speed" => slot.speed as f64,
        "fadeIn" => slot.fade_in as f64,
        "fadeOut" => slot.fade_out as f64,
        "start" => slot.start,
        "end" => slot.end.unwrap_or(slot.start),
        _ => 0.0,
    }
}

fn assign(slot: &mut KeySlot, param: &str, v: f64) -> bool {
    match param {
        "volume" => slot.volume = v as f32,
        "pan" => slot.pan = v as f32,
        "speed" => slot.speed = v as f32,
        "fadeIn" => slot.fade_in = v as f32,
        "fadeOut" => slot.fade_out = v as f32,
        "start" => slot.start = v,
        "end" => slot.end = Some(v),
        _ => return false,
    }
    true
}

fn scaled(rule: &MidiCcRule, value: u8, lo: f64, hi: f64, current: f64) -> Option<f64> {
    let span = hi - lo;
    match rule.mode.as_str() {
        "snap" => {
            let target = lo + span * value as f64 / 127.0;
            if (target - current).abs() <= span.abs() * 0.05 {
                Some(target)
            } else {
                None
            }
        }
        "relative" => {
            let step = span * (rule.step.max(0.1) as f64) / 100.0;
            let next = if (1..=63).contains(&value) {
                current + step
            } else if (65..=127).contains(&value) {
                current - step
            } else {
                return None;
            };
            Some(next.clamp(lo, hi))
        }
        _ => Some(lo + span * value as f64 / 127.0),
    }
}
