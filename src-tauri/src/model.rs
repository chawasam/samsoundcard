// model.rs — persistent state types (keymap, prefs, app state).

use engine::{Keymode, KeyParams, Priority};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Keymap {
    pub version: u32,
    pub global: Global,
    pub banks: Vec<Bank>,
    pub active_bank: usize,
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            version: 1,
            global: Global::default(),
            banks: vec![Bank::new("Bank 1")],
            active_bank: 0,
        }
    }
}

impl Keymap {
    pub fn bank(&self, idx: usize) -> Option<&Bank> {
        self.banks.get(idx)
    }

    pub fn bank_mut(&mut self, idx: usize) -> Option<&mut Bank> {
        self.banks.get_mut(idx)
    }

    pub fn slot(&self, bank: usize, key: u16) -> Option<&KeySlot> {
        self.banks
            .get(bank)
            .and_then(|b| b.keys.get(&key_name(key)))
    }

    pub fn slot_mut(&mut self, bank: usize, key: u16) -> Option<&mut KeySlot> {
        self.banks
            .get_mut(bank)
            .and_then(|b| b.keys.get_mut(&key_name(key)))
    }

    pub fn clamp_active(&mut self) {
        if self.banks.is_empty() {
            self.banks.push(Bank::new("Bank 1"));
        }
        if self.active_bank >= self.banks.len() {
            self.active_bank = self.banks.len() - 1;
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Global {
    pub master_volume: f32,
    pub limiter: Limiter,
    #[serde(rename = "midiCC")]
    pub midi_cc: Vec<MidiCcRule>,
    // Shared FX buses. Flat fields, not a nested object: `set_global` merges one level deep.
    pub reverb_size: f32,
    pub reverb_damp: f32,
    pub echo_secs: f32,
    pub echo_feedback: f32,
}

impl Default for Global {
    fn default() -> Self {
        Self {
            master_volume: 1.0,
            limiter: Limiter::default(),
            midi_cc: Vec::new(),
            reverb_size: engine::FxParams::default().reverb_size,
            reverb_damp: engine::FxParams::default().reverb_damp,
            echo_secs: engine::FxParams::default().echo_secs,
            echo_feedback: engine::FxParams::default().echo_feedback,
        }
    }
}

impl Global {
    pub fn master(&self) -> f32 {
        bounded(self.master_volume, 0.0, 4.0, 1.0)
    }

    pub fn fx(&self) -> engine::FxParams {
        engine::FxParams {
            reverb_size: bounded(self.reverb_size, 0.0, 1.0, 0.7),
            reverb_damp: bounded(self.reverb_damp, 0.0, 1.0, 0.5),
            echo_secs: bounded(self.echo_secs, 0.01, engine::dsp::ECHO_MAX_SECS, 0.35),
            echo_feedback: bounded(self.echo_feedback, 0.0, engine::dsp::ECHO_MAX_FEEDBACK, 0.35),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Limiter {
    pub on: bool,
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack: f32,
    pub release: f32,
    pub knee_db: f32,
    pub makeup: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        Self {
            on: false,
            threshold_db: -1.0,
            ratio: 4.0,
            attack: 0.003,
            release: 0.1,
            knee_db: 0.0,
            makeup: 1.0,
        }
    }
}

impl Limiter {
    pub fn to_engine(&self) -> engine::LimiterParams {
        engine::LimiterParams {
            on: self.on,
            threshold_db: bounded(self.threshold_db, -60.0, 0.0, -1.0),
            ratio: bounded(self.ratio, 1.0, 100.0, 4.0),
            attack: bounded(self.attack, 0.0001, 1.0, 0.003),
            release: bounded(self.release, 0.001, 5.0, 0.1),
            knee_db: bounded(self.knee_db, 0.0, 24.0, 0.0),
            // makeup is a linear gain; old keymaps saved 0.0, which meant "none", not silence.
            makeup: if self.makeup > 0.0 { bounded(self.makeup, 0.0, 16.0, 1.0) } else { 1.0 },
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Bank {
    pub name: String,
    pub keys: BTreeMap<String, KeySlot>,
}

impl Bank {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            keys: BTreeMap::new(),
        }
    }
}

impl Default for Bank {
    fn default() -> Self {
        Self::new("Bank")
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct KeySlot {
    pub file: Option<String>,
    pub volume: f32,
    pub pan: f32,
    pub speed: f32,
    pub start: f64,
    pub end: Option<f64>,
    pub fade_in: f32,
    pub fade_out: f32,
    pub fade_out_to_end: bool,
    #[serde(rename = "loop", alias = "looped")]
    pub looped: bool,
    pub keymode: Keymode,
    pub shift_keymode: Keymode,
    pub priority: Priority,
    pub choke_group: Option<u32>,
    pub duck_percent: f32,
    pub limit_one_play: bool,
    pub rand_pitch: f32,
    pub rand_gain_db: f32,
    #[serde(default)]
    pub lowpass_hz: f32,
    #[serde(default)]
    pub highpass_hz: f32,
    /// Send to the shared reverb bus, 0..1.
    pub reverb: f32,
    /// Send to the shared echo bus, 0..1.
    pub echo: f32,
    pub midi: Option<MidiNote>,
    pub playlist: Option<Playlist>,
    pub color: Option<String>,
    pub label: Option<String>,
    pub duration: Option<f64>,
    pub lufs: Option<f64>,
    /// Normalise to the loudness target (on by default; off keeps the file's own level).
    pub loudness_auto: bool,
}

impl Default for KeySlot {
    fn default() -> Self {
        Self {
            file: None,
            volume: 1.0,
            pan: 0.0,
            speed: 0.0,
            start: 0.0,
            end: None,
            fade_in: 0.0,
            fade_out: 0.0,
            fade_out_to_end: false,
            looped: false,
            keymode: Keymode::Sustain,
            shift_keymode: Keymode::Kill,
            priority: Priority::Normal,
            choke_group: None,
            duck_percent: 0.0,
            limit_one_play: false,
            rand_pitch: 0.0,
            rand_gain_db: 0.0,
            lowpass_hz: 0.0,
            highpass_hz: 0.0,
            reverb: 0.0,
            echo: 0.0,
            midi: None,
            playlist: None,
            color: None,
            label: None,
            duration: None,
            lufs: None,
            loudness_auto: true,
        }
    }
}

/// Gain that brings a file measured at `lufs` to the target, capped at +12 dB.
pub fn loudness_gain(loudness_target: f64, lufs: f64) -> f32 {
    let max = 10f64.powf(12.0 / 20.0);
    10f64.powf((loudness_target - lufs) / 20.0).min(max) as f32
}

/// A keymap file can hold any number: NaN or infinity reaching the engine would poison the
/// limiter and FX state and silence everything until restart. Bounds are wider than the UI's.
fn bounded(v: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { default }
}

fn bounded64(v: f64, lo: f64, hi: f64, default: f64) -> f64 {
    if v.is_finite() { v.clamp(lo, hi) } else { default }
}

impl KeySlot {
    pub fn to_params(&self, loudness_target: f64) -> KeyParams {
        let mut gain = bounded(self.volume, 0.0, 4.0, 1.0);
        if let (Some(lufs), true) = (self.lufs, self.loudness_auto) {
            gain *= loudness_gain(loudness_target, lufs);
        }
        KeyParams {
            gain,
            pan: bounded(self.pan, -1.0, 1.0, 0.0),
            speed: bounded(self.speed, -48.0, 48.0, 0.0),
            start: bounded64(self.start, 0.0, f64::MAX, 0.0),
            end: self.end.filter(|e| e.is_finite() && *e >= 0.0),
            fade_in: bounded(self.fade_in, 0.0, 3600.0, 0.0),
            fade_out: bounded(self.fade_out, 0.0, 3600.0, 0.0),
            fade_out_to_end: self.fade_out_to_end,
            looped: self.looped,
            keymode: self.keymode,
            shift_keymode: self.shift_keymode,
            priority: self.priority,
            choke_group: self.choke_group,
            duck_percent: bounded(self.duck_percent, 0.0, 100.0, 0.0),
            limit_one_play: self.limit_one_play,
            rand_pitch: bounded(self.rand_pitch, 0.0, 24.0, 0.0),
            rand_gain_db: bounded(self.rand_gain_db, 0.0, 24.0, 0.0),
            lowpass_hz: bounded(self.lowpass_hz, 0.0, 24000.0, 0.0),
            highpass_hz: bounded(self.highpass_hz, 0.0, 24000.0, 0.0),
            reverb: self.reverb.clamp(0.0, 1.0),
            echo: self.echo.clamp(0.0, 1.0),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct MidiNote {
    pub device: Option<String>,
    pub channel: u8,
    pub note: u8,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct MidiCcRule {
    pub device: Option<String>,
    pub channel: u8,
    pub cc: u8,
    pub param: String,
    pub mode: String,
    pub step: f32,
    pub keys: Vec<u16>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Playlist {
    pub name: String,
    pub mode: String,
    #[serde(rename = "loop", alias = "looped")]
    pub looped: bool,
    pub shuffle: bool,
    pub items: Vec<PlaylistItem>,
}

impl Default for Playlist {
    fn default() -> Self {
        Self {
            name: String::new(),
            mode: "sequential".into(),
            looped: false,
            shuffle: false,
            items: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct PlaylistItem {
    pub file: String,
    pub label: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Collapsed {
    pub nav: bool,
    pub numpad: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    pub language: String,
    pub theme: String,
    pub output_device: Option<String>,
    pub buffer_frames: u32,
    pub fade_curve: String,
    pub duck_ramp: f32,
    pub loudness_target: f64,
    pub background_input: bool,
    pub background_combo: Option<String>,
    pub minimize_to_tray: bool,
    pub space_pause: bool,
    pub view: String,
    pub key_size: f32,
    pub collapsed: Collapsed,
    /// Keyboard-only view: no toolbar, panels or footer (portrait monitors).
    pub compact: bool,
    pub recent_files: Vec<String>,
    pub keep_awake: bool,
    pub midi_note_channel: u8,
    pub midi_cc_channel: u8,
    pub accent: String,
    /// Text size multiplier (1.2 = Windows' own 14px body text).
    pub text_scale: f32,
    /// Look for a new version on start (notify only, never installs by itself).
    pub check_updates: bool,
    /// The user chose "skip this version" for this one.
    pub skipped_version: Option<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            theme: "dark".into(),
            output_device: None,
            buffer_frames: 256,
            fade_curve: "linear".into(),
            duck_ramp: 0.15,
            loudness_target: -16.0,
            background_input: false,
            background_combo: None,
            minimize_to_tray: false,
            space_pause: false,
            view: "keyboard".into(),
            key_size: 1.0,
            collapsed: Collapsed::default(),
            compact: false,
            recent_files: Vec::new(),
            keep_awake: true,
            midi_note_channel: 0,
            midi_cc_channel: 0,
            accent: "violet".into(),
            text_scale: 1.2,
            check_updates: true,
            skipped_version: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct RecordingState {
    pub input: bool,
    pub output: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct AppState {
    pub keymap: Keymap,
    pub path: Option<String>,
    pub dirty: bool,
    pub prefs: Prefs,
    pub can_undo: bool,
    pub can_redo: bool,
    pub missing: Vec<String>,
    pub recording: RecordingState,
    pub layout: String,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            keymap: Keymap::default(),
            path: None,
            dirty: false,
            prefs: Prefs::default(),
            can_undo: false,
            can_redo: false,
            missing: Vec::new(),
            recording: RecordingState::default(),
            layout: "us".into(),
        }
    }
}

pub fn parse_key(s: &str) -> Option<u16> {
    let s = s.trim();
    let v = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()?
    } else {
        s.parse::<u32>().ok()?
    };
    if v <= 0x1FF {
        Some(v as u16)
    } else {
        None
    }
}

/// Must equal `hex()` in ui/src/lib/layout.js: the UI finds a key's slot by this exact string.
pub fn key_name(key: u16) -> String {
    format!("0x{:02X}", key)
}

/// Re-spell every key of a bank with `key_name` (older files wrote "0x2", the UI looks up "0x02")
/// and drop sounds on the stop keys, which can never play and are not drawn.
pub fn normalize_keys(bank: &mut Bank) {
    let old = std::mem::take(&mut bank.keys);
    for (name, slot) in old {
        let key = parse_key(&name);
        if key.is_some_and(|k| STOP_KEYS.contains(&k)) {
            continue;
        }
        bank.keys.insert(key.map(key_name).unwrap_or(name), slot);
    }
}

// Keys that can hold a sound, per block of the drawn keyboard, in the same order as `ALL_KEYS` in
// ui/src/lib/layout.js (a test keeps the two in step). Esc and Backspace are stop keys.
const MAIN: [u16; 62] = [
    0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x57, 0x58, // F1-F12
    0x29, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, // ` 1-0 - =
    0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x2B,
    0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x1C,
    0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x39,
];
const NAV: [u16; 10] = [0x152, 0x147, 0x149, 0x153, 0x14F, 0x151, 0x148, 0x14B, 0x150, 0x14D];
const NUMPAD: [u16; 17] = [
    0x145, 0x135, 0x37, 0x4A, 0x47, 0x48, 0x49, 0x4E, 0x4B, 0x4C, 0x4D, 0x4F, 0x50, 0x51, 0x11C,
    0x52, 0x53,
];

pub const STOP_KEYS: [u16; 2] = [0x01, 0x0E];

#[cfg(test)]
fn layout_order() -> Vec<u16> {
    [&MAIN[..], &NAV[..], &NUMPAD[..]].concat()
}

/// The keys after `key` in its own block, starting with `key`. A multi-file drop fills only these,
/// so it never spills into a block the user may have collapsed. Empty if `key` cannot hold a sound.
pub fn block_from(key: u16) -> &'static [u16] {
    for block in [&MAIN[..], &NAV[..], &NUMPAD[..]] {
        if let Some(i) = block.iter().position(|k| *k == key) {
            return &block[i..];
        }
    }
    &[]
}

#[cfg(test)]
mod layout_tests {
    use super::layout_order;

    #[test]
    fn keymap_without_fx_fields_loads_dry() {
        let slot: super::KeySlot = serde_json::from_str(r#"{"file":"a.wav","volume":0.5}"#).unwrap();
        assert_eq!((slot.reverb, slot.echo), (0.0, 0.0));
        let p = slot.to_params(-16.0);
        assert_eq!((p.reverb, p.echo), (0.0, 0.0));
        let global: super::Global = serde_json::from_str(r#"{"masterVolume":2.0}"#).unwrap();
        assert_eq!(global.master_volume, 2.0);
        assert_eq!(global.fx(), engine::FxParams::default());
    }

    #[test]
    fn non_finite_numbers_never_reach_the_engine() {
        let slot = super::KeySlot { volume: f32::INFINITY, speed: f32::INFINITY, pan: f32::NAN, fade_in: f32::NAN, ..super::KeySlot::default() };
        let p = slot.to_params(-14.0);
        for v in [p.gain, p.speed, p.pan, p.fade_in] {
            assert!(v.is_finite(), "{v}");
        }
        let mut global = super::Global { master_volume: f32::INFINITY, echo_secs: f32::NAN, ..super::Global::default() };
        global.limiter.ratio = f32::NAN;
        assert!(global.master().is_finite());
        assert!(global.fx().echo_secs.is_finite());
        assert!(global.limiter.to_engine().ratio.is_finite());
    }

    #[test]
    fn fx_sends_are_clamped() {
        let slot = super::KeySlot { reverb: 3.0, echo: -1.0, ..Default::default() };
        let p = slot.to_params(-16.0);
        assert_eq!((p.reverb, p.echo), (1.0, 0.0));
    }

    #[test]
    fn key_name_is_padded_like_the_ui() {
        assert_eq!(super::key_name(0x02), "0x02");
        assert_eq!(super::key_name(0x3B), "0x3B");
        assert_eq!(super::key_name(0x11C), "0x11C");
    }

    #[test]
    fn old_unpadded_keys_are_migrated() {
        let mut bank = super::Bank::new("b");
        bank.keys.insert("0x2".into(), super::KeySlot::default());
        bank.keys.insert("0xE".into(), super::KeySlot::default());
        super::normalize_keys(&mut bank);
        assert!(bank.keys.contains_key("0x02") && bank.keys.len() == 1);
    }

    #[test]
    fn drops_stay_in_their_block() {
        assert_eq!(super::block_from(0x39), &[0x39]); // Space is last of the main block
        assert_eq!(super::block_from(0x150), &[0x150, 0x14D]);
        assert!(super::block_from(0x0E).is_empty());
    }

    #[test]
    fn order_matches_ui_layout() {
        let js = include_str!("../../ui/src/lib/layout.js");
        let mut ui = Vec::new();
        for line in js.lines() {
            let mut rest = line;
            while let Some(i) = rest.find("k(0x") {
                let tail = &rest[i + 4..];
                let end = tail.find(',').unwrap();
                ui.push(u16::from_str_radix(&tail[..end], 16).unwrap());
                rest = &tail[end..];
            }
        }
        assert_eq!(ui, layout_order());
    }
}
