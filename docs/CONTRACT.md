# CONTRACT — the interfaces every milestone builds against

Single source of truth for the engine API, the Tauri command/event API and behaviour semantics.
If code and this file disagree, this file wins; change it first.

## A. Ownership model
- **Backend (src-tauri) owns all state** (keymap, prefs, undo stack). The UI is a view: it renders the
  `state` event and calls commands. The UI never keeps its own copy of key settings.
- **Engine owns only what is playing.** It knows samples + params per key slot, nothing about banks,
  files, playlists or undo.
- **Two key-input paths, never both for one press.** A WH_KEYBOARD_LL hook is never called while a
  Tauri/WebView2 window of our own process has focus (tauri-apps/tauri#13919, measured in TTplus
  App PC 2026-07-20). So: **window focused → the UI** handles `keydown`/`keyup` (ignore `repeat`), maps
  `KeyboardEvent.code` → scan code (layout-independent) and calls `press_key`/`release_key`, and calls
  `preventDefault` on every mapped key plus F5, F7, F12, Ctrl+P/F/R/W/U. **Window not focused → the hook**,
  only when `prefs.backgroundInput`; the hook also skips any event while our own window is foreground.
- Key id = `u16` Windows scan code, extended keys | 0x100 (e.g. Numpad Enter = 0x11C). Max 0x1FF →
  the engine preallocates 512 slots.

## B. Engine crate API (`engine/`)

```rust
pub const SLOTS: usize = 512;
pub type KeyId = u16;

pub struct Sample {             // immutable after decode; shared as Arc<Sample>
    pub rate: u32,              // == engine rate (resampled on decode)
    pub data: Vec<f32>,         // interleaved stereo (mono duplicated, >2 ch downmixed)
    pub frames: usize,
    pub peaks: Vec<[f32; 2]>,   // 2048 buckets of [min, max] over the mono sum, for waveform UI
    pub lufs: Option<f64>,      // integrated loudness (ebur128), None if silent
}
pub fn decode_file(path: &Path, target_rate: u32) -> Result<Sample, String>;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "kebab-case")]
pub enum Keymode { Sustain, Restart, Kill, KillHold, Fade, FadeHold, Mute, MuteHold, Pause, PauseHold }
#[derive(... same derives)] #[serde(rename_all = "kebab-case")]
pub enum Priority { Normal, High, Highest, Autokill, Autofade, Duck }

#[derive(Clone, Copy, Debug)]
pub struct KeyParams {
    pub gain: f32,            // linear = volume * loudness_gain, 0..=3*4
    pub pan: f32,             // -1..=1, balance law (unity at centre)
    pub speed: f32,           // semitones -60..=60, resample playback (rate = 2^(s/12))
    pub start: f64, pub end: Option<f64>,       // seconds in the sample
    pub fade_in: f32, pub fade_out: f32,        // seconds
    pub fade_out_to_end: bool,                  // apply fade_out before `end` automatically
    pub looped: bool,
    pub keymode: Keymode, pub shift_keymode: Keymode,
    pub priority: Priority, pub choke_group: Option<u32>, pub duck_percent: f32,
    pub limit_one_play: bool,
    pub rand_pitch: f32, pub rand_gain_db: f32,
    pub lowpass_hz: f32, pub highpass_hz: f32,  // 0 = off
    pub reverb: f32, pub echo: f32,             // sends to the shared FX buses, 0..=1
}
impl Default for KeyParams // gain 1, pan 0, speed 0, start 0, end None, fades 0, false, Sustain, Kill, Normal, None, 0, false

pub enum Cmd {
    SetSlot { key: KeyId, sample: Option<Arc<Sample>>, params: KeyParams },
    SetParams { key: KeyId, params: KeyParams },     // live: affects playing voices of that key
    Press { key: KeyId, shift: bool },
    Release { key: KeyId },
    StopAll { fade: bool },                          // Esc / Backspace: every voice except Priority::Highest
    StopNormal { fade: bool },                       // `stop_normal` command (no key bound): voices whose level is Normal
    Panic,                                           // kill everything, no exceptions
    ResetLimitOnePlay,
    SetMaster { gain: f32 },
    SetLimiter(LimiterParams),
    SetFx(FxParams),                                 // shared buses: reverb_size, reverb_damp, echo_secs (<=2), echo_feedback (<=0.9)
    SetFadeCurve(FadeCurve),                         // Linear | Exponential
    SetDuckRamp { secs: f32 },
    Seek { key: KeyId, secs: f64 },                  // newest voice of key
    SetTap(bool),                                    // output recording tap on/off
}
pub enum Event {
    Started { key: KeyId, voice: u32 },
    Ended { key: KeyId, voice: u32 },                // natural end OR stopped
    Paused { key: KeyId, voice: u32, paused: bool },
    Progress { key: KeyId, voice: u32, pos: f64, len: f64 }, // ~every 33 ms per playing voice
    Meter { peak_l: f32, peak_r: f32 },              // ~every 33 ms, post-limiter
}
pub struct Engine;      // lives in the audio callback
pub struct Controller;  // lives on the app side
pub fn new(rate: u32) -> (Engine, Controller);
impl Engine { pub fn render(&mut self, out: &mut [f32]); }  // interleaved stereo, RT-safe
impl Controller {
    pub fn send(&mut self, cmd: Cmd) -> bool;             // false if queue full
    pub fn poll(&mut self, f: impl FnMut(Event));         // drain events
    pub fn collect_garbage(&mut self);                    // drop Arcs released by the engine
    pub fn read_tap(&mut self, f: impl FnMut(&[f32]));    // drain recorded master samples
}
// engine/src/output.rs (cpal, WASAPI shared):
pub fn list_output_devices() -> Vec<String>;
pub fn start_output(device: Option<&str>, buffer_frames: u32) -> Result<(OutputStream, Controller, u32 /*rate*/), String>;
```
RT rules: `render` never allocates, locks, logs or does IO. Queues = `rtrb` (cmd 4096, event 8192,
garbage 1024, tap 48000*2*2). Voice pool preallocated 256; when full, steal the oldest Normal voice.
An Arc dropped by the engine (slot replaced, voice ended) is pushed into the garbage queue, never
dropped in `render`.

### Behaviour semantics (engine)
Press with `shift=false` uses `keymode`, with `shift=true` uses `shift_keymode`.
"playing voices of K" = voices of key K not yet ended.

| Keymode | Press while K is idle | Press while K playing | Release |
|---|---|---|---|
| sustain | start | start another, layered | – |
| restart | start | kill K's voices, start new | – |
| kill | start | kill K's voices (no new) | – |
| fade | start | fade out K's voices over `fade_out` (min 0.05 s) | – |
| mute | start | toggle mute (gain 0, keeps running) | – |
| pause | start | toggle pause | – |
| *-hold | start | same as without -hold | kill / fade / mute / pause K's voices respectively; next press unmutes/resumes instead of starting if a muted/paused voice exists |

Shift with the default `kill` shift-keymode on an idle key does nothing (it does not start).

Priority level: Highest > High > Normal; Autokill, Autofade and Duck keys are level Normal.
On start of a voice of key K:
1. `limit_one_play` and K already played since last reset → ignore the press.
2. `choke_group = Some(g)` → kill every voice (any key ≠ K, any level) whose key has the same group.
3. `Autokill` → kill voices of other keys at level Normal. `Autofade` → fade them (their own fade_out, min 0.05 s).
4. `Duck` → while ≥1 voice of K plays, all other voices get gain × (1 − duck_percent/100), ramped over
   duck ramp (default 0.15 s), restored the same way.
Voice playback: start at `start`, stop at `end` (or sample end). `looped` → wrap to `start`.
Fade in at voice start; fade_out applies at stop/fade commands, and also before `end` when
`fade_out_to_end` (not when looped). Fade curve global: linear or exponential (gain = x²).
Gain chain per voice: sample → fades → mute → duck → gain → pan → sum → master → limiter → out.
Limiter (`LimiterParams { on, threshold_db, ratio, attack, release, knee_db, makeup }`): feed-forward
peak compressor on the stereo-linked max; when `on=false` pass through but still hard-clip at ±1.0.

## C. Tauri commands (src-tauri → UI)
All return `Result<T, String>`. Mutating commands push one undo step and emit `state`.

```
get_state() -> AppState
new_keymap()  open_keymap(path)  save_keymap(path: Option<String>)  save_with_sounds(dir)
import_soundplant(path) -> ImportReport { keys, skipped: Vec<String> }
assign_files(bank, key, paths: Vec<String>)     // fills key, then following keys in layout order
update_key(bank, key, patch: serde_json::Value) // shallow-merge into KeySlot
clear_key(bank, key)
move_key(from_bank, from_key, to_bank, to_key, copy: bool)   // swap if target occupied and !copy
set_global(patch)                                // masterVolume, limiter, reverbSize, reverbDamp, echoSecs, echoFeedback (flat: the merge is one level deep)
add_bank(name) rename_bank(idx, name) remove_bank(idx) set_active_bank(idx)
press_key(key, shift) release_key(key)           // mouse/touch triggers, same path as keyboard
stop_all(fade) stop_normal(fade) panic() reset_limit_one_play()
undo() redo()
get_peaks(bank, key) -> Vec<[f32;2]>             // 2048 buckets
list_output_devices() -> Vec<String>  list_input_devices() -> Vec<String>
set_prefs(patch)
start_input_recording(device, stereo, monitor) stop_input_recording(save: bool, bank, key)
toggle_output_recording() -> Option<String>      // returns saved file path when stopping
midi_list_inputs() -> Vec<String>  midi_learn_note(bank, key)  midi_learn_cc(rule_index)
open_in_editor(bank, key)  reload_sound(bank, key)  export_selection_wav(bank, key, path)
reveal_in_explorer(path)
check_update() -> Option<{ version, notes }>    // tauri.conf endpoints (GH, then jsDelivr mirror); SSC_UPDATE_URL overrides
install_update()                                 // Err("busy") while a sound plays; on success Windows exits the app
```
`AppState = { keymap: Keymap, path: Option<String>, dirty: bool, prefs: Prefs, canUndo, canRedo,
missing: Vec<String> /* files not found */, recording: { input: bool, output: bool }, layout: "us"|"th"|… }`

## D. Events (backend → UI), via `app.emit`
- `state` → `AppState` (after every mutation)
- `voice` → `{ key, voice, kind: "started"|"ended"|"paused"|"resumed", pos?, len? }`
- `progress` → `[{ key, voice, pos, len }]` batched at ~30 Hz
- `meter` → `{ l, r }` at ~30 Hz
- `key-down` / `key-up` → `{ key }` from the hook (for the glow; UI never handles keyboard triggers)
- `toast` → `{ level: "info"|"warn"|"error", text }`
- `update-progress` → `{ done, total? }` bytes while an update downloads

## E. Keymap JSON (`.sscmap`) — see SPEC §3. Key names in JSON are hex scan codes as strings
(`"0x1E"`, `"0x02"`, `"0x11C"`): uppercase, at least two hex digits, exactly as `key_name()` and
the UI `hex()` spell them; older files with `"0x2"` are re-spelled on load. `KeySlot` field names are camelCase exactly as in SPEC §3.

## F. Prefs (`%APPDATA%\SamSoundCard\prefs.json`)
`{ language: "auto"|"th"|"en", theme: "dark"|"light", outputDevice: null|string, bufferFrames: 256,
fadeCurve: "linear", duckRamp: 0.15, loudnessTarget: -16, backgroundInput: false,
backgroundCombo: null|"ctrl"|"alt"|"ctrl+alt", minimizeToTray: true, spacePause: false,
view: "keyboard"|"pad", keySize: 1.0 (unused since the keyboard fills the window), collapsed: { nav: false, numpad: false },
recentFiles: [], keepAwake: true, midiNoteChannel: 0, midiCcChannel: 0,
checkUpdates: true, skippedVersion: null|string }`
