// audio.rs — owns the engine controller, sample cache, playlists and event pump.

use crate::model::{parse_key, Keymap, KeySlot};
use crate::recorder::OutputRecorder;

static REVIVING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
use engine::{Cmd, Controller, Event, KeyParams, Sample};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Fisher-Yates with a time-seeded xorshift: playlists only need "a different order each
/// time", not cryptographic randomness, so no extra crate.
fn shuffle_items<T>(items: &mut [T]) {
    let mut x = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
        | 1;
    for i in (1..items.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        items.swap(i, (x % (i as u64 + 1)) as usize);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PlMode {
    Sequential,
    Simultaneous,
    Step,
}

struct PlItem {
    file: PathBuf,
    /// Key params without loudness: each item is normalised by its own LUFS when played.
    params: KeyParams,
    /// Loudness target when auto-loudness is on.
    target: Option<f64>,
}

struct PlRuntime {
    items: Vec<PlItem>,
    mode: PlMode,
    looped: bool,
    shuffle: bool,
    next: usize,
    active: Vec<u16>,
}

struct Inner {
    app: AppHandle,
    ctrl: Mutex<Option<Controller>>,
    cache: Arc<Mutex<HashMap<PathBuf, Arc<Sample>>>>,
    rate: AtomicU32,
    output: Mutex<Option<OutputRecorder>>,
    playlists: Mutex<HashMap<u16, PlRuntime>>,
    owner: Mutex<HashMap<u16, (u16, usize)>>,
    synced: Mutex<HashSet<u16>>,
    /// Files the keymap needs cached: every bank's keys and each playlist's first item.
    keep: Mutex<HashSet<PathBuf>>,
    pending: Arc<AtomicUsize>,
    // (file, bank, key) decodes in flight, and files that failed to decode (until Reload).
    decoding: Arc<Mutex<HashSet<(PathBuf, usize, u16)>>>,
    failed: Arc<Mutex<HashSet<PathBuf>>>,
    awake: AtomicBool,
    /// Any voice sounding right now (kept by the pump thread).
    busy: AtomicBool,
    /// Bumped on every stream rebuild: the new engine starts empty, so the pump forgets voices.
    generation: AtomicU32,
    // Output stream ownership lives here (not in AudioService) so the pump thread can
    // rebuild a lost stream and replace the same stop handle the commands use.
    stop: Mutex<Option<SyncSender<()>>>,
    lost: Mutex<Option<Arc<AtomicBool>>>,
    opened: Mutex<String>,
    want: Mutex<(Option<String>, u32)>,
}

pub struct AudioService {
    inner: Arc<Inner>,
}

type Spawned = (Controller, u32, SyncSender<()>, engine::output::OutputInfo);

fn spawn_output(device: Option<String>, buffer: u32) -> Result<Spawned, String> {
    let (rtx, rrx) = std::sync::mpsc::channel();
    let (stx, srx) = sync_channel::<()>(1);
    std::thread::spawn(move || {
        match engine::output::start_output(device.as_deref(), buffer) {
            Ok((stream, ctrl, rate, info)) => {
                let _ = rtx.send(Ok((ctrl, rate, info)));
                let _ = srx.recv();
                drop(stream);
            }
            Err(e) => {
                let _ = rtx.send(Err(e));
            }
        }
    });
    let (ctrl, rate, info) = rrx.recv().map_err(|_| "audio thread died".to_string())??;
    Ok((ctrl, rate, stx, info))
}

impl Inner {
    fn send(&self, cmd: Cmd) -> bool {
        let mut guard = self.ctrl.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_mut() {
            Some(ctrl) => ctrl.send(cmd),
            None => false,
        }
    }

    fn get_sample(&self, path: &Path) -> Option<Arc<Sample>> {
        self.cache.lock().ok().and_then(|c| c.get(path).cloned())
    }

    /// After a shuffle: start with an item that is already decoded, so the press does not
    /// decode a long file while the app lock is held. Only one item ahead is kept decoded.
    fn cached_first(&self, items: &mut [PlItem]) {
        if let Some(i) = items.iter().position(|it| self.get_sample(&it.file).is_some()) {
            items.swap(0, i);
        }
    }

    fn ensure_sample(&self, path: &Path) -> Result<Arc<Sample>, String> {
        if let Some(s) = self.get_sample(path) {
            return Ok(s);
        }
        let sample = Arc::new(engine::decode_file(path, self.rate.load(Ordering::Relaxed))?);
        if let Ok(mut c) = self.cache.lock() {
            c.insert(path.to_path_buf(), sample.clone());
        }
        Ok(sample)
    }

    fn request_decode(&self, path: PathBuf, bank: usize, key: u16) {
        if self.failed.lock().map(|f| f.contains(&path)).unwrap_or(false) {
            return;
        }
        let job = (path.clone(), bank, key);
        match self.decoding.lock() {
            Ok(mut d) => {
                if !d.insert(job.clone()) {
                    return;
                }
            }
            Err(_) => return,
        }
        let inner = self.app.clone();
        let cache = self.cache.clone();
        let rate = self.rate.load(Ordering::Relaxed);
        let pending = self.pending.clone();
        let decoding = self.decoding.clone();
        let failed = self.failed.clone();
        std::thread::spawn(move || {
            // At most 4 decodes at once; the rest wait their turn (never dropped).
            loop {
                let n = pending.load(Ordering::SeqCst);
                if n < 4 && pending.compare_exchange(n, n + 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            // Already decoded for another key (same file on two keys): reuse it, only the key's
            // duration/lufs still need filling in.
            let cached = cache.lock().ok().and_then(|c| c.get(&path).cloned());
            let result = match cached {
                Some(s) => Ok(s),
                None => engine::decode_file(&path, rate).map(Arc::new),
            };
            pending.fetch_sub(1, Ordering::SeqCst);
            if let Ok(mut d) = decoding.lock() {
                d.remove(&job);
            }
            let sample = match result {
                Ok(s) => s,
                Err(e) => {
                    // A dropped file that cannot be decoded must say so, not sit silently on the key.
                    if let Ok(mut f) = failed.lock() {
                        f.insert(path.clone());
                    }
                    // A missing file is already marked on its key; only a file that exists but
                    // will not decode needs a toast (else opening an old keymap floods the screen).
                    if path.exists() {
                        let _ = inner.emit("toast", serde_json::json!({ "level": "error", "text": e }));
                    }
                    return;
                }
            };
            let state = match inner.try_state::<Mutex<crate::commands::AppCore>>() {
                Some(s) => s,
                None => return,
            };
            let (params, active, snapshot) = {
                let mut core = match state.lock() {
                    Ok(c) => c,
                    Err(_) => return,
                };
                // Stale result: the device rate changed meanwhile, or the key got another file.
                let current = core.keymap.slot(bank, key).and_then(|s| s.file.clone());
                if core.audio.rate() != rate || current.as_deref().map(Path::new) != Some(path.as_path()) {
                    return;
                }
                if let Ok(mut c) = cache.lock() {
                    c.insert(path.clone(), sample.clone());
                }
                if let Some(slot) = core.keymap.slot_mut(bank, key) {
                    slot.duration = Some(sample.frames as f64 / sample.rate as f64);
                    slot.lufs = sample.lufs;
                }
                let params = core
                    .keymap
                    .slot(bank, key)
                    .map(|s| s.to_params(core.prefs.loudness_target));
                let active = core.keymap.active_bank == bank;
                (params, active, core.snapshot())
            };
            if let (Some(params), true) = (params, active) {
                core_send(&inner, Cmd::SetSlot { key, sample: Some(sample), params });
            }
            let _ = inner.emit("state", snapshot);
        });
    }
}

fn core_send(app: &AppHandle, cmd: Cmd) {
    if let Some(state) = app.try_state::<Mutex<crate::commands::AppCore>>() {
        if let Ok(core) = state.lock() {
            core.audio.send(cmd);
        }
    }
}

impl AudioService {
    pub fn new(app: AppHandle, device: Option<String>, buffer: u32) -> Self {
        let inner = Arc::new(Inner {
            app,
            ctrl: Mutex::new(None),
            cache: Arc::new(Mutex::new(HashMap::new())),
            rate: AtomicU32::new(48_000),
            output: Mutex::new(None),
            playlists: Mutex::new(HashMap::new()),
            keep: Mutex::new(HashSet::new()),
            owner: Mutex::new(HashMap::new()),
            synced: Mutex::new(HashSet::new()),
            pending: Arc::new(AtomicUsize::new(0)),
            decoding: Arc::new(Mutex::new(HashSet::new())),
            failed: Arc::new(Mutex::new(HashSet::new())),
            awake: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            generation: AtomicU32::new(0),
            stop: Mutex::new(None),
            lost: Mutex::new(None),
            opened: Mutex::new(String::new()),
            want: Mutex::new((None, 256)),
        });
        let svc = Self { inner: inner.clone() };
        svc.rebuild(device, buffer);
        std::thread::spawn(move || pump_loop(inner));
        svc
    }

    /// (Re)open the output. Returns true when a stream is running afterwards. The new engine
    /// is empty: callers must push globals and slots again (`commands::resync_engine`).
    pub fn rebuild(&self, device: Option<String>, buffer: u32) -> bool {
        let inner = &self.inner;
        inner.generation.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut w) = inner.want.lock() {
            *w = (device.clone(), buffer);
        }
        if let Ok(mut s) = inner.stop.lock() {
            *s = None;
        }
        if let Ok(mut c) = inner.ctrl.lock() {
            *c = None;
        }
        if let Ok(mut l) = inner.lost.lock() {
            *l = None;
        }
        match spawn_output(device, buffer) {
            Ok((ctrl, rate, stop, info)) => {
                // Samples are resampled to the device rate at decode time; a new rate means
                // every cached sample would play at the wrong pitch.
                if inner.rate.swap(rate, Ordering::Relaxed) != rate {
                    if let Ok(mut cache) = inner.cache.lock() {
                        cache.clear();
                    }
                }
                if let Ok(mut c) = inner.ctrl.lock() {
                    *c = Some(ctrl);
                }
                if let Ok(mut s) = inner.stop.lock() {
                    *s = Some(stop);
                }
                if let Ok(mut l) = inner.lost.lock() {
                    *l = Some(info.lost);
                }
                if let Ok(mut o) = inner.opened.lock() {
                    *o = info.device_name;
                }
                if let Ok(mut p) = inner.playlists.lock() {
                    p.clear();
                }
                if let Ok(mut o) = inner.owner.lock() {
                    o.clear();
                }
                // The new engine starts with the recording tap off. Keep recording; a new sample
                // rate needs a new file because the WAV header carries the rate.
                let resume = match inner.output.lock() {
                    Ok(mut out) => {
                        if let Some(rec) = out.take() {
                            *out = if rec.rate() == rate {
                                Some(rec)
                            } else {
                                let dir = rec.dir();
                                let _ = rec.finish();
                                OutputRecorder::create(&dir, rate).ok()
                            };
                        }
                        out.is_some()
                    }
                    Err(_) => false,
                };
                if resume {
                    inner.send(Cmd::SetTap(true));
                }
                true
            }
            Err(_) => false,
        }
    }

    /// True when the stream died, failed to open, or (on "system default") Windows switched
    /// the default device — e.g. a headset was plugged in or unplugged.
    fn needs_reconnect(&self) -> bool {
        let inner = &self.inner;
        let running = inner.ctrl.lock().map(|c| c.is_some()).unwrap_or(false);
        if !running {
            return true;
        }
        if inner.lost.lock().ok().and_then(|l| l.as_ref().map(|f| f.load(Ordering::Relaxed))).unwrap_or(false) {
            return true;
        }
        let wanted = inner.want.lock().map(|w| w.0.clone()).unwrap_or(None);
        let opened = inner.opened.lock().map(|o| o.clone()).unwrap_or_default();
        match wanted {
            None => engine::output::default_output_name().is_some_and(|name| !opened.is_empty() && name != opened),
            // The chosen device was missing at the last rebuild (a USB interface or virtual
            // cable that takes seconds to come back), so the stream fell back to the default.
            // Move back as soon as it is listed again.
            Some(name) => name != opened && engine::output::list_output_devices().contains(&name),
        }
    }

    pub fn rate(&self) -> u32 {
        self.inner.rate.load(Ordering::Relaxed)
    }

    pub fn send(&self, cmd: Cmd) -> bool {
        self.inner.send(cmd)
    }

    pub fn evict(&self, path: &Path) {
        if let Ok(mut failed) = self.inner.failed.lock() {
            failed.remove(path);
        }
        if let Ok(mut cache) = self.inner.cache.lock() {
            cache.remove(path);
        }
    }

    pub fn ensure_sample(&self, path: &Path) -> Result<Arc<Sample>, String> {
        self.inner.ensure_sample(path)
    }

    /// Decode a playlist item into the cache in the background, so pressing the key never
    /// decodes while the app lock is held.
    fn prefetch(&self, path: PathBuf) {
        if self.inner.get_sample(&path).is_some() || self.inner.failed.lock().map(|f| f.contains(&path)).unwrap_or(true) {
            return;
        }
        let job = (path.clone(), usize::MAX, 0u16);
        let fresh = self.inner.decoding.lock().map(|mut d| d.insert(job.clone())).unwrap_or(false);
        if !fresh {
            return;
        }
        let inner = self.inner.clone();
        std::thread::spawn(move || {
            loop {
                let n = inner.pending.load(Ordering::SeqCst);
                if n < 4 && inner.pending.compare_exchange(n, n + 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let rate = inner.rate.load(Ordering::Relaxed);
            let result = engine::decode_file(&path, rate);
            inner.pending.fetch_sub(1, Ordering::SeqCst);
            if let Ok(mut d) = inner.decoding.lock() {
                d.remove(&job);
            }
            match result {
                Ok(s) if inner.rate.load(Ordering::Relaxed) == rate => {
                    if let Ok(mut c) = inner.cache.lock() {
                        c.insert(path, Arc::new(s));
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    let exists = path.exists();
                    if let Ok(mut f) = inner.failed.lock() {
                        f.insert(path);
                    }
                    if exists {
                        let _ = inner.app.emit("toast", serde_json::json!({ "level": "error", "text": e }));
                    }
                }
            }
        });
    }

    /// Drop cached samples nothing needs any more: the keymap's files stay (bank switches stay
    /// instant), playlist items only while they play or are next. A voice still playing keeps
    /// its own reference, so this never cuts a sound.
    fn trim_cache(&self) {
        let mut keep = self.inner.keep.lock().map(|k| k.clone()).unwrap_or_default();
        let playing: Vec<(u16, usize)> = self.inner.owner.lock().map(|o| o.values().copied().collect()).unwrap_or_default();
        if let Ok(rts) = self.inner.playlists.lock() {
            for (parent, rt) in rts.iter() {
                let n = rt.items.len();
                if n == 0 {
                    continue;
                }
                keep.insert(rt.items[rt.next % n].file.clone());
                for &(_, i) in playing.iter().filter(|(p, _)| p == parent) {
                    keep.insert(rt.items[i % n].file.clone());
                    keep.insert(rt.items[(i + 1) % n].file.clone());
                }
            }
        }
        if let Ok(mut c) = self.inner.cache.lock() {
            c.retain(|path, _| keep.contains(path));
        }
    }

    /// Empty = not decoded yet (never zeros, which look like a real silent file).
    pub fn peaks(&self, path: &Path) -> Vec<[f32; 2]> {
        self.inner.get_sample(path).map(|s| s.peaks.clone()).unwrap_or_default()
    }

    /// Master volume, limiter and FX settings of the keymap.
    pub fn send_global(&self, global: &crate::model::Global) {
        self.inner.send(Cmd::SetMaster { gain: global.master() });
        self.inner.send(Cmd::SetLimiter(global.limiter.to_engine()));
        self.inner.send(Cmd::SetFx(global.fx()));
    }

    /// Push the keymap's globals and the active bank's keys into the engine. The globals ride
    /// along so every path that loads a keymap (start, open, new, undo, import...) applies them.
    pub fn sync_bank(&self, keymap: &Keymap, target: f64) {
        self.send_global(&keymap.global);
        let mut keep = HashSet::new();
        for bank in &keymap.banks {
            for slot in bank.keys.values() {
                keep.extend(slot.file.as_ref().map(PathBuf::from));
                if let Some(pl) = &slot.playlist {
                    let n = if pl.mode == "simultaneous" { pl.items.len() } else { 1 };
                    keep.extend(pl.items.iter().take(n).map(|i| PathBuf::from(&i.file)));
                }
            }
        }
        if let Ok(mut k) = self.inner.keep.lock() {
            *k = keep;
        }
        self.trim_cache();
        let active = keymap.active_bank;
        let mut keys = HashSet::new();
        if let Some(bank) = keymap.bank(active) {
            for (name, slot) in &bank.keys {
                let key = match parse_key(name) {
                    Some(k) => k,
                    None => continue,
                };
                keys.insert(key);
                let sample = slot
                    .file
                    .as_ref()
                    .and_then(|f| self.inner.get_sample(Path::new(f)));
                // Also when cached but the key has no duration/lufs yet (same file dropped on a
                // second key): without lufs auto-loudness would skip that key.
                if let (true, Some(file)) = (sample.is_none() || slot.duration.is_none(), &slot.file) {
                    self.inner.request_decode(PathBuf::from(file), active, key);
                }
                // Only the first item: later items are decoded one ahead while the playlist runs
                // (all of them only when they play together).
                if let Some(pl) = &slot.playlist {
                    let n = if pl.mode == "simultaneous" { pl.items.len() } else { 1 };
                    for item in pl.items.iter().take(n) {
                        self.prefetch(PathBuf::from(&item.file));
                    }
                }
                self.inner.send(Cmd::SetSlot {
                    key,
                    sample,
                    params: slot.to_params(target),
                });
            }
        }
        if let Ok(mut synced) = self.inner.synced.lock() {
            for key in synced.iter() {
                if !keys.contains(key) {
                    self.inner.send(Cmd::SetSlot {
                        key: *key,
                        sample: None,
                        params: KeyParams::default(),
                    });
                }
            }
            *synced = keys;
        }
    }

    pub fn set_params(&self, key: u16, params: KeyParams) {
        self.inner.send(Cmd::SetParams { key, params });
    }

    pub fn clear_slot(&self, key: u16) {
        self.inner
            .send(Cmd::SetSlot { key, sample: None, params: KeyParams::default() });
    }

    pub fn handle_key(&self, keymap: &Keymap, target: f64, key: u16, down: bool, shift: bool) {
        // Esc and Backspace both stop everything.
        if down && (key == 0x01 || key == 0x0E) {
            self.inner.send(Cmd::StopAll { fade: shift });
            self.stop_all_playlists();
            return;
        }
        let slot = match keymap.slot(keymap.active_bank, key) {
            Some(s) => s.clone(),
            None => return,
        };
        if slot.playlist.is_some() {
            if down {
                self.start_playlist(key, &slot, target);
            } else {
                let hold = matches!(
                    slot.to_params(target).keymode,
                    engine::Keymode::KillHold | engine::Keymode::FadeHold | engine::Keymode::MuteHold | engine::Keymode::PauseHold
                );
                self.release_playlist(key, hold);
            }
            return;
        }
        if down {
            self.inner.send(Cmd::Press { key, shift });
        } else {
            self.inner.send(Cmd::Release { key });
        }
    }

    fn alloc_vkey(owner: &HashMap<u16, (u16, usize)>) -> Option<u16> {
        (0x180u16..=0x1FF).find(|k| !owner.contains_key(k))
    }

    fn play_item(&self, parent: u16, index: usize) {
        let (file, mut params, target, len) = {
            let rts = match self.inner.playlists.lock() {
                Ok(r) => r,
                Err(_) => return,
            };
            match rts.get(&parent) {
                Some(rt) => match rt.items.get(index) {
                    Some(i) => (i.file.clone(), i.params, i.target, rt.items.len()),
                    None => return,
                },
                None => return,
            }
        };
        let sample = match self.inner.ensure_sample(&file) {
            Ok(s) => s,
            Err(_) => return,
        };
        if let (Some(t), Some(lufs)) = (target, sample.lufs) {
            params.gain *= crate::model::loudness_gain(t, lufs);
        }
        let vkey = {
            let mut owner = match self.inner.owner.lock() {
                Ok(o) => o,
                Err(_) => return,
            };
            match Self::alloc_vkey(&owner) {
                Some(k) => {
                    owner.insert(k, (parent, index));
                    k
                }
                None => return,
            }
        };
        if !self.inner.send(Cmd::SetSlot { key: vkey, sample: Some(sample), params }) {
            if let Ok(mut owner) = self.inner.owner.lock() {
                owner.remove(&vkey);
            }
            return;
        }
        self.inner.send(Cmd::Press { key: vkey, shift: false });
        let mut upcoming = None;
        if let Ok(mut rts) = self.inner.playlists.lock() {
            if let Some(rt) = rts.get_mut(&parent) {
                rt.active.push(vkey);
                if rt.mode == PlMode::Step {
                    rt.next = (index + 1) % len.max(1);
                    // New round of a shuffled step playlist: new order.
                    if rt.next == 0 && rt.shuffle {
                        shuffle_items(&mut rt.items);
                        self.inner.cached_first(&mut rt.items);
                    }
                    upcoming = rt.items.get(rt.next).map(|i| i.file.clone());
                } else if rt.mode == PlMode::Sequential {
                    upcoming = rt.items.get((index + 1) % len.max(1)).map(|i| i.file.clone());
                }
            }
        }
        // Decode the next item while this one plays, and let finished ones go.
        if let Some(file) = upcoming {
            self.prefetch(file);
        }
        self.trim_cache();
    }

    fn start_playlist(&self, key: u16, slot: &KeySlot, target: f64) {
        let pl = match &slot.playlist {
            Some(p) => p,
            None => return,
        };
        // The key's own LUFS belongs to its main file, not to the playlist items.
        let params = KeySlot { lufs: None, ..slot.clone() }.to_params(target);
        let target = slot.loudness_auto.then_some(target);
        let mut items: Vec<PlItem> = pl
            .items
            .iter()
            .map(|i| PlItem { file: PathBuf::from(&i.file), params, target })
            .collect();
        if pl.shuffle {
            shuffle_items(&mut items);
            self.inner.cached_first(&mut items);
        }
        if items.is_empty() {
            return;
        }
        let mode = match pl.mode.as_str() {
            "simultaneous" => PlMode::Simultaneous,
            "step" => PlMode::Step,
            _ => PlMode::Sequential,
        };
        if mode == PlMode::Step {
            let idx = {
                let mut rts = match self.inner.playlists.lock() {
                    Ok(r) => r,
                    Err(_) => return,
                };
                let rt = rts.entry(key).or_insert_with(|| PlRuntime {
                    items: Vec::new(),
                    mode,
                    looped: pl.looped,
                    shuffle: pl.shuffle,
                    next: 0,
                    active: Vec::new(),
                });
                // The runtime outlives edits to the key: keep the order and position, but take
                // the current settings (volume, loudness...) and start over if the files changed.
                let changed = {
                    let mut old: Vec<&PathBuf> = rt.items.iter().map(|i| &i.file).collect();
                    let mut new: Vec<&PathBuf> = items.iter().map(|i| &i.file).collect();
                    old.sort();
                    new.sort();
                    old != new
                };
                if changed {
                    rt.items = items;
                    rt.next = 0;
                } else {
                    for item in rt.items.iter_mut() {
                        item.params = params;
                        item.target = target;
                    }
                }
                rt.looped = pl.looped;
                rt.shuffle = pl.shuffle;
                rt.next.min(rt.items.len().saturating_sub(1))
            };
            self.release_active(key);
            self.play_item(key, idx);
            return;
        }
        self.stop_playlist(key);
        let indices: Vec<usize> = if mode == PlMode::Simultaneous {
            (0..items.len()).collect()
        } else {
            vec![0]
        };
        if let Ok(mut rts) = self.inner.playlists.lock() {
            rts.insert(
                key,
                PlRuntime {
                    next: 0,
                    items,
                    mode,
                    looped: pl.looped,
                    shuffle: pl.shuffle,
                    active: Vec::new(),
                },
            );
        }
        for i in indices {
            self.play_item(key, i);
        }
    }

    // Owners are removed only in handle_ended: a vkey stays reserved until its voice is gone,
    // so it is never reused while the old voice still plays on it.
    fn active_vkeys(&self, key: u16) -> Vec<u16> {
        self.inner
            .playlists
            .lock()
            .ok()
            .and_then(|r| r.get(&key).map(|rt| rt.active.clone()))
            .unwrap_or_default()
    }

    fn release_active(&self, key: u16) {
        for vkey in self.active_vkeys(key) {
            self.inner.send(Cmd::Release { key: vkey });
        }
    }

    /// Key-up. Non-hold modes ignore it (a tap lets a sequential playlist run on);
    /// hold modes stop the current item (step) or the whole playlist.
    fn release_playlist(&self, key: u16, hold: bool) {
        if !hold {
            return;
        }
        let step = self
            .inner
            .playlists
            .lock()
            .ok()
            .and_then(|r| r.get(&key).map(|rt| rt.mode == PlMode::Step))
            .unwrap_or(false);
        if step {
            for vkey in self.active_vkeys(key) {
                self.inner.send(Cmd::StopKey { key: vkey, fade: false });
            }
        } else {
            self.stop_playlist(key);
        }
    }

    fn stop_playlist(&self, key: u16) {
        let rt = self.inner.playlists.lock().ok().and_then(|mut r| r.remove(&key));
        if let Some(rt) = rt {
            for vkey in rt.active {
                self.inner.send(Cmd::StopKey { key: vkey, fade: false });
            }
        }
    }

    fn stop_all_playlists(&self) {
        let keys: Vec<u16> = match self.inner.playlists.lock() {
            Ok(r) => r.keys().copied().collect(),
            Err(_) => return,
        };
        for key in keys {
            self.stop_playlist(key);
        }
    }

    fn handle_ended(&self, vkey: u16) {
        let (parent, index) = match self.inner.owner.lock() {
            Ok(mut o) => match o.remove(&vkey) {
                Some(v) => {
                    // The item is done: free its sample now, not when the vkey is next reused.
                    // Sent before the owner lock is released, so a new item that reuses this
                    // vkey always lands after it.
                    self.inner.send(Cmd::SetSlot { key: vkey, sample: None, params: KeyParams::default() });
                    v
                }
                None => return,
            },
            Err(_) => return,
        };
        self.trim_cache();
        let (mode, looped, next, empty) = {
            let mut rts = match self.inner.playlists.lock() {
                Ok(r) => r,
                Err(_) => return,
            };
            let rt = match rts.get_mut(&parent) {
                Some(r) => r,
                None => return,
            };
            rt.active.retain(|k| *k != vkey);
            (rt.mode, rt.looped, index + 1, rt.active.is_empty())
        };
        if !empty || mode != PlMode::Sequential {
            return;
        }
        let len = match self.inner.playlists.lock() {
            Ok(r) => r.get(&parent).map(|x| x.items.len()).unwrap_or(0),
            Err(_) => 0,
        };
        if next < len {
            if let Ok(mut rts) = self.inner.playlists.lock() {
                if let Some(rt) = rts.get_mut(&parent) {
                    rt.next = next;
                }
            }
            self.play_item(parent, next);
        } else if looped && len > 0 {
            if let Ok(mut rts) = self.inner.playlists.lock() {
                if let Some(rt) = rts.get_mut(&parent) {
                    if rt.shuffle {
                        shuffle_items(&mut rt.items);
                        self.inner.cached_first(&mut rt.items);
                    }
                }
            }
            self.play_item(parent, 0);
        } else if let Ok(mut rts) = self.inner.playlists.lock() {
            rts.remove(&parent);
        }
    }

    pub fn start_output_recording(&self) -> Result<(), String> {
        let base = self
            .inner
            .app
            .path()
            .document_dir()
            .map_err(|e| e.to_string())?
            .join("SamSoundCard")
            .join("Recordings");
        let rec = OutputRecorder::create(&base, self.rate())?;
        if !self.inner.send(Cmd::SetTap(true)) {
            return Err("engine queue full".into());
        }
        if let Ok(mut o) = self.inner.output.lock() {
            *o = Some(rec);
        }
        Ok(())
    }

    pub fn stop_output_recording(&self) -> Option<String> {
        self.inner.send(Cmd::SetTap(false));
        let rec = self.inner.output.lock().ok().and_then(|mut o| o.take());
        rec.and_then(|r| r.finish().ok())
    }

    /// True while any sound is playing; the updater refuses to install then.
    pub fn is_busy(&self) -> bool {
        self.inner.busy.load(Ordering::Relaxed)
    }

    pub fn is_output_recording(&self) -> bool {
        self.inner.output.lock().map(|o| o.is_some()).unwrap_or(false)
    }

    fn pump_ended(&self, vkey: u16) {
        self.handle_ended(vkey);
    }
}

fn pump_loop(inner: Arc<Inner>) {
    let svc = AudioService { inner: inner.clone() };
    let mut last_check = Instant::now();
    let mut keep = true;
    let mut progress: HashMap<(u16, u32), (f64, f64)> = HashMap::new();
    let mut playing: HashSet<(u16, u32)> = HashSet::new();
    let mut tap: Vec<f32> = Vec::new();
    let mut last_toast: Option<Instant> = None;
    let mut generation = inner.generation.load(Ordering::Relaxed);
    let mut last = Instant::now();
    let mut ticks = 0u32;
    loop {
        std::thread::sleep(Duration::from_millis(15));
        // Any rebuild (device change in Settings too, not only our reconnect below) drops the
        // old engine's voices without Ended events.
        let now_gen = inner.generation.load(Ordering::Relaxed);
        if now_gen != generation {
            generation = now_gen;
            progress.clear();
            playing.clear();
        }
        if last_check.elapsed() >= Duration::from_secs(1) {
            last_check = Instant::now();
            ticks = ticks.wrapping_add(1);
            // Off the pump thread: checking a dead network or USB path can take seconds, and
            // the pump must keep draining engine events and the recording tap meanwhile.
            if ticks % 3 == 0 && !REVIVING.swap(true, Ordering::SeqCst) {
                let app = inner.app.clone();
                std::thread::spawn(move || {
                    crate::commands::revive_missing(&app);
                    REVIVING.store(false, Ordering::SeqCst);
                });
            }
            if svc.needs_reconnect() {
                let (device, buffer) = inner.want.lock().map(|w| w.clone()).unwrap_or((None, 256));
                if svc.rebuild(device.clone(), buffer) {
                    progress.clear();
                    playing.clear();
                    if let Some(state) = inner.app.try_state::<Mutex<crate::commands::AppCore>>() {
                        if let Ok(core) = state.lock() {
                            crate::commands::resync_engine(&core);
                        }
                    }
                    // A device that keeps dropping out (Bluetooth) must not flood the screen.
                    if !last_toast.is_some_and(|t: Instant| t.elapsed() < Duration::from_secs(30)) {
                        last_toast = Some(Instant::now());
                        let opened = inner.opened.lock().map(|o| o.clone()).unwrap_or_default();
                        let fell_back = device.as_ref().is_some_and(|d| *d != opened);
                        let toast = if fell_back {
                            serde_json::json!({ "level": "error", "key": "toast.audioFallback", "vars": { "device": opened }, "ms": 15000 })
                        } else {
                            serde_json::json!({ "level": "warn", "key": "toast.audioReconnected" })
                        };
                        let _ = inner.app.emit("toast", toast);
                    }
                }
            }
        }
        let mut events = Vec::new();
        let recording = inner.output.lock().map(|o| o.is_some()).unwrap_or(false);
        tap.clear();
        if let Ok(mut guard) = inner.ctrl.lock() {
            if let Some(ctrl) = guard.as_mut() {
                ctrl.poll(|e| events.push(e));
                ctrl.collect_garbage();
                if recording {
                    ctrl.read_tap(|samples| tap.extend_from_slice(samples));
                }
            }
        }
        // Disk writes happen outside the engine lock: a slow disk must not delay key presses.
        if !tap.is_empty() {
            if let Ok(mut out) = inner.output.lock() {
                if let Some(rec) = out.as_mut() {
                    rec.write(&tap);
                    if let Some(e) = rec.take_error() {
                        let _ = inner.app.emit("toast", serde_json::json!({ "level": "error", "key": "toast.recordFailed", "vars": { "error": e }, "ms": 20000 }));
                    }
                }
            }
        }
        let mut meter = (0.0f32, 0.0f32);
        for ev in events {
            match ev {
                Event::Started { key, voice } => {
                    playing.insert((key, voice));
                    emit_voice(&inner, parent_of(&inner, key), voice, "started", None);
                }
                Event::Ended { key, voice } => {
                    playing.remove(&(key, voice));
                    progress.remove(&(key, voice));
                    emit_voice(&inner, parent_of(&inner, key), voice, "ended", None);
                    if key >= 0x180 {
                        svc.pump_ended(key);
                    }
                }
                Event::Paused { key, voice, paused } => {
                    let kind = if paused { "paused" } else { "resumed" };
                    emit_voice(&inner, parent_of(&inner, key), voice, kind, None);
                }
                Event::Progress { key, voice, pos, len } => {
                    progress.insert((key, voice), (pos, len));
                }
                Event::Meter { peak_l, peak_r } => meter = (peak_l, peak_r),
            }
        }
        if last.elapsed() >= Duration::from_millis(33) {
            last = Instant::now();
            if !progress.is_empty() {
                let list: Vec<serde_json::Value> = progress
                    .iter()
                    .map(|(&(key, voice), &(pos, len))| {
                        serde_json::json!({
                            "key": parent_of(&inner, key),
                            "voice": voice,
                            "pos": pos,
                            "len": len,
                        })
                    })
                    .collect();
                let _ = inner.app.emit("progress", list);
            }
            if meter != (0.0, 0.0) {
                let _ = inner
                    .app
                    .emit("meter", serde_json::json!({ "l": meter.0, "r": meter.1 }));
            }
        }
        // try_lock: the pump must never wait behind a slow command holding the app lock
        // (it would stall events and overflow the recording tap). Keep the last known value.
        if let Some(v) = inner
            .app
            .try_state::<Mutex<crate::commands::AppCore>>()
            .and_then(|s| s.try_lock().ok().map(|c| c.prefs.keep_awake))
        {
            keep = v;
        }
        // `playing` is maintained across the poll above; voices are removed on Ended.
        inner.busy.store(!playing.is_empty(), Ordering::Relaxed);
        set_awake(&inner, keep && !playing.is_empty());
    }
}

fn parent_of(inner: &Arc<Inner>, key: u16) -> u16 {
    if key < 0x180 {
        return key;
    }
    inner
        .owner
        .lock()
        .ok()
        .and_then(|o| o.get(&key).map(|(p, _)| *p))
        .unwrap_or(key)
}

fn emit_voice(inner: &Arc<Inner>, key: u16, voice: u32, kind: &str, extra: Option<(f64, f64)>) {
    let mut value = serde_json::json!({ "key": key, "voice": voice, "kind": kind });
    if let Some((pos, len)) = extra {
        value["pos"] = serde_json::json!(pos);
        value["len"] = serde_json::json!(len);
    }
    let _ = inner.app.emit("voice", value);
}

#[cfg(target_os = "windows")]
fn set_awake(inner: &Arc<Inner>, on: bool) {
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
    if inner.awake.swap(on, Ordering::Relaxed) == on {
        return;
    }
    let flags = if on { ES_SYSTEM_REQUIRED | ES_CONTINUOUS } else { ES_CONTINUOUS };
    unsafe {
        let _ = SetThreadExecutionState(flags);
    }
}

#[cfg(not(target_os = "windows"))]
fn set_awake(_inner: &Arc<Inner>, _on: bool) {}
