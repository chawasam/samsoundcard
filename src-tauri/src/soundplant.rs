// soundplant.rs — import a Soundplant .keymap (JSON) into a new bank.

use crate::model::{key_name, Bank, KeySlot, STOP_KEYS};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub keys: usize,
    pub skipped: Vec<String>,
}

pub struct Imported {
    pub bank: Bank,
    pub report: ImportReport,
}

fn find<'a>(obj: &'a Map<String, Value>, names: &[&str]) -> Option<&'a Value> {
    obj.iter()
        .find(|(k, _)| names.iter().any(|n| k.eq_ignore_ascii_case(n)))
        .map(|(_, v)| v)
}

fn num(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse::<f64>().ok(),
        _ => None,
    }
}

fn text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

fn boolean(v: Option<&Value>) -> Option<bool> {
    match v? {
        Value::Bool(b) => Some(*b),
        _ => None,
    }
}

/// Soundplant keymode numbers (1 sustain, 2 restart, 3 kill, 4 mute, 5 pause, 6 fade, 7-10 the /hold ones).
fn keymode(n: f64) -> Option<engine::Keymode> {
    use engine::Keymode::*;
    Some(match n as i64 {
        1 => Sustain,
        2 => Restart,
        3 => Kill,
        4 => Mute,
        5 => Pause,
        6 => Fade,
        7 => KillHold,
        8 => MuteHold,
        9 => PauseHold,
        10 => FadeHold,
        _ => return None,
    })
}

/// Soundplant volume is 0-100 on a dB scale (v * 0.7 - 70 dB; above 100 it is a plain percentage).
/// Its default 85 becomes our 1.0, so a keymap that was never touched plays at our normal level.
fn volume_gain(v: f64) -> f32 {
    let db = |v: f64| if v > 100.0 { 20.0 * (v / 100.0).log10() } else { v * 0.7 - 70.0 };
    if v <= 0.0 {
        return 0.0;
    }
    (10f64.powf((db(v) - db(85.0)) / 20.0) as f32).min(3.0) // our slider tops out at 300%
}

/// "rgb(162, 106, 125)" -> "#a26a7d" (the colour picker only takes hex).
fn rgb_hex(c: &str) -> Option<String> {
    let inner = c.trim().strip_prefix("rgb(")?.strip_suffix(')')?;
    let parts: Vec<u8> = inner.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [r, g, b] => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        _ => None,
    }
}

pub fn import(path: &Path) -> Result<Imported, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("read soundplant: {e}"))?;
    if raw.trim_start().starts_with("[#") {
        return Err("this keymap is from Soundplant 47 or older; open it in Soundplant 50+, save it, then import".into());
    }
    let value: Value =
        serde_json::from_str(&raw).map_err(|e| format!("parse soundplant: {e}"))?;
    let obj = value
        .as_object()
        .ok_or_else(|| "soundplant: top level is not an object".to_string())?;
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Imported".into());
    let mut bank = Bank::new(name);
    let mut report = ImportReport::default();
    let mut skipped_props: HashSet<String> = HashSet::new();

    for (raw_key, raw) in obj {
        if raw_key.eq_ignore_ascii_case("globalSettings") {
            continue;
        }
        let code = match raw_key.trim().parse::<u32>() {
            Ok(n) => n,
            Err(_) => continue,
        };
        let entry = match raw.as_object() {
            Some(e) => e,
            None => continue,
        };
        let filename = match text(find(entry, &["filename"])) {
            Some(f) if !f.trim().is_empty() => f,
            _ => continue, // Soundplant saves every key, empty ones with filename ""
        };
        let key = if code > 127 {
            0x100 | (code & 0x7F)
        } else {
            code
        } as u16;
        let mut slot = KeySlot::default();
        let file = Path::new(&filename);
        let mut resolved = if file.is_absolute() { file.to_path_buf() } else { base.join(file) };
        // Checked before touching the disk: a shared keymap must not make Windows connect to a
        // network share (and send the user's credentials) or point a key at a non-sound file.
        if !crate::store::is_sound_path(&resolved.to_string_lossy()) {
            continue;
        }
        // A keymap copied to another PC keeps its old absolute paths; Soundplant then looks next to the keymap.
        if !resolved.exists() {
            if let Some(near) = file.file_name().map(|n| base.join(n)).filter(|p| p.exists()) {
                resolved = near;
            }
        }
        slot.file = Some(resolved.to_string_lossy().to_string());

        if let Some(b) = boolean(find(entry, &["loop"])) {
            slot.looped = b;
        }
        if let Some(v) = num(find(entry, &["volume"])) {
            slot.volume = volume_gain(v);
        }
        if let Some(v) = num(find(entry, &["pan"])) {
            slot.pan = (v / 100.0).clamp(-1.0, 1.0) as f32;
        }
        if let Some(v) = num(find(entry, &["pitch"])) {
            slot.speed = v.clamp(-24.0, 24.0) as f32; // semitones, same as ours
        }
        if let Some(v) = num(find(entry, &["startOffsetSeconds"])) {
            slot.start = v.max(0.0);
        }
        if boolean(find(entry, &["endOffsetUnset"])) != Some(true) {
            slot.end = num(find(entry, &["endOffsetSeconds"]));
        }
        let main_mode = num(find(entry, &["keymode"])).and_then(keymode);
        if let Some(km) = main_mode {
            slot.keymode = km;
        }
        if let Some(km) = num(find(entry, &["shiftmode"])).and_then(keymode) {
            slot.shift_keymode = km;
        }
        // Soundplant fades only in its fade keymodes; our engine fades every press, so only take them there.
        if matches!(main_mode, Some(engine::Keymode::Fade | engine::Keymode::FadeHold)) {
            slot.fade_in = num(find(entry, &["fadeInSeconds"])).unwrap_or(0.0).max(0.0) as f32;
            slot.fade_out = num(find(entry, &["fadeOutSeconds"])).unwrap_or(0.0).max(0.0) as f32;
        }
        if let Some(b) = boolean(find(entry, &["fadeOutToEnd"])) {
            slot.fade_out_to_end = b && slot.fade_out > 0.0;
        }
        if let Some(v) = num(find(entry, &["priority"])) {
            if v < 0.0 {
                slot.priority = engine::Priority::Duck;
                slot.duck_percent = ((1.0 + v) * 100.0).clamp(0.0, 100.0) as f32;
            } else {
                slot.priority = match v as i64 {
                    1 => engine::Priority::Autokill,
                    3 => engine::Priority::High,
                    4 => engine::Priority::Autofade,
                    5 => engine::Priority::Highest,
                    _ => engine::Priority::Normal,
                };
            }
        }
        if let Some(v) = text(find(entry, &["colorString"])).and_then(|c| rgb_hex(&c)) {
            slot.color = Some(v);
        }

        for prop in entry.keys() {
            let lower = prop.to_ascii_lowercase();
            let known = [
                "filename",
                "displaykeyid",
                "smallname",
                "lastknownfilesize",
                "loop",
                "volume",
                "pan",
                "pitch",
                "startoffsetseconds",
                "endoffsetseconds",
                "endoffsetunset",
                "fadeinseconds",
                "fadeoutseconds",
                "fadeouttoend",
                "keymode",
                "shiftmode",
                "priority",
                "colorstring",
            ];
            if !known.contains(&lower.as_str()) && skipped_props.insert(lower.clone())
                && report.skipped.len() < 50 {
                    report.skipped.push(format!("{raw_key}: {prop}"));
                }
        }

        if STOP_KEYS.contains(&key) {
            continue; // Esc / Backspace stop sounds here and cannot hold one
        }
        bank.keys.insert(key_name(key), slot);
        report.keys += 1;
    }

    Ok(Imported { bank, report })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Shape copied from a real Soundplant 59.5.2 save (most per-key effect props trimmed).
    const KEYMAP: &str = r#"{
	"2": {"displayKeyID": "1", "filename": "D:\\music\\a.wav", "smallName": "a", "colorString": "rgb(162, 106, 125)",
		"startOffsetSeconds": 0, "endOffsetSeconds": 204.9, "endOffsetUnset": true, "keymode": 1, "shiftmode": 3,
		"loop": false, "priority": 2, "fadeInSeconds": 5, "fadeOutSeconds": 5, "fadeOutToEnd": false,
		"volume": 85, "pan": 0, "pitch": 0, "eqLow": 100},
	"3": {"displayKeyID": "2", "filename": "", "keymode": 1, "volume": 85},
	"16": {"displayKeyID": "Q", "filename": "b.wav", "keymode": 6, "shiftmode": 7, "priority": -0.85,
		"fadeInSeconds": 1.5, "fadeOutSeconds": 2, "startOffsetSeconds": 1, "endOffsetSeconds": 3,
		"endOffsetUnset": false, "loop": true, "volume": 90, "pan": -100, "pitch": 12},
	"1": {"displayKeyID": "ESC", "filename": "c.wav"},
	"61000": {"displayKeyID": "▲", "filename": "d.wav", "priority": 5, "keymode": 10},
	"globalSettings": {"masterVolume": 100, "soundplantVersion": "59.5.2"}
}"#;

    fn load() -> Imported {
        let dir = std::env::temp_dir().join(format!("ssc-sp-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Untitled.keymap");
        std::fs::write(&path, KEYMAP).unwrap();
        let imported = import(&path).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        imported
    }

    #[test]
    fn keeps_only_keys_with_a_sound() {
        let im = load();
        assert_eq!(im.report.keys, 3); // empty "2" key and Esc are dropped
        assert!(!im.bank.keys.contains_key(&key_name(0x03)));
        assert!(!im.bank.keys.contains_key(&key_name(0x01)));
    }

    #[test]
    fn untouched_key_gets_our_defaults() {
        let s = &load().bank.keys[&key_name(0x02)];
        assert_eq!(s.file.as_deref(), Some(r"D:\music\a.wav"));
        assert!((s.volume - 1.0).abs() < 1e-6);
        assert_eq!(s.end, None); // endOffsetUnset
        assert_eq!(s.keymode, engine::Keymode::Sustain);
        assert_eq!(s.shift_keymode, engine::Keymode::Kill);
        assert_eq!(s.priority, engine::Priority::Normal);
        assert_eq!((s.fade_in, s.fade_out), (0.0, 0.0)); // not a fade keymode
        assert_eq!(s.color.as_deref(), Some("#a26a7d"));
    }

    #[test]
    fn set_values_are_mapped() {
        let im = load();
        let q = &im.bank.keys[&key_name(0x10)];
        assert!(q.file.as_deref().unwrap().ends_with("b.wav"));
        assert!(Path::new(q.file.as_deref().unwrap()).is_absolute());
        assert_eq!(q.keymode, engine::Keymode::Fade);
        assert_eq!(q.shift_keymode, engine::Keymode::KillHold);
        assert_eq!(q.priority, engine::Priority::Duck);
        assert!((q.duck_percent - 15.0).abs() < 1e-3);
        assert_eq!((q.fade_in, q.fade_out), (1.5, 2.0));
        assert_eq!((q.start, q.end), (1.0, Some(3.0)));
        assert!(q.looped);
        assert!((q.volume - 10f32.powf(3.5 / 20.0)).abs() < 1e-3); // 90 is +3.5 dB over 85
        assert_eq!((q.pan, q.speed), (-1.0, 12.0));
        let up = &im.bank.keys[&key_name(0x148)];
        assert_eq!(up.priority, engine::Priority::Highest);
        assert_eq!(up.keymode, engine::Keymode::FadeHold);
    }

    #[test]
    fn moved_keymap_finds_sounds_next_to_it() {
        let dir = std::env::temp_dir().join(format!("ssc-sp-moved-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kick.wav"), b"").unwrap();
        let path = dir.join("set.keymap");
        std::fs::write(&path, r#"{"30": {"filename": "Z:\\gone\\kick.wav"}, "31": {"filename": "Z:\\gone\\snare.wav"}}"#).unwrap();
        let im = import(&path).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(im.bank.keys[&key_name(0x1E)].file.as_deref(), Some(dir.join("kick.wav").to_str().unwrap()));
        assert_eq!(im.bank.keys[&key_name(0x1F)].file.as_deref(), Some(r"Z:\gone\snare.wav")); // left as saved
    }

    #[test]
    fn old_format_gets_a_clear_error() {
        let path = std::env::temp_dir().join(format!("ssc-sp-old-{}.keymap", std::process::id()));
        std::fs::write(&path, "[#keymap: [0: [#loop: 0, #srk: 2, #fname: \"a.wav\"]]]").unwrap();
        let err = import(&path).err().unwrap();
        std::fs::remove_file(&path).ok();
        assert!(err.contains("Soundplant 50+"));
    }

    #[test]
    fn real_keymap_from_env() {
        // SSC_SP_KEYMAP=<path to a real .keymap> cargo test real_keymap -- --nocapture
        if let Ok(p) = std::env::var("SSC_SP_KEYMAP") {
            let im = import(Path::new(&p)).unwrap();
            println!("{}", serde_json::to_string_pretty(&im.bank).unwrap());
        }
    }
}
