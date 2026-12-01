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
    pub master_volume: Option<f32>,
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

pub fn import(path: &Path) -> Result<Imported, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("read soundplant: {e}"))?;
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
        let filename = match find(entry, &["filename"]) {
            Some(v) => match text(Some(v)) {
                Some(f) => f,
                None => continue,
            },
            None => continue,
        };
        let key = if code > 127 {
            0x100 | (code & 0x7F)
        } else {
            code
        } as u16;
        let mut slot = KeySlot::default();
        let file = Path::new(&filename);
        slot.file = Some(if file.is_absolute() {
            file.to_string_lossy().to_string()
        } else {
            base.join(file).to_string_lossy().to_string()
        });

        if let Some(b) = find(entry, &["loop"]).and_then(|v| boolean(Some(v))) {
            slot.looped = b;
        }
        if let Some(v) = num(find(entry, &["volume"])) {
            slot.volume = (v / 100.0) as f32;
        }
        if let Some(v) = num(find(entry, &["pan"])) {
            slot.pan = (v / 100.0) as f32;
        }
        if let Some(v) = num(find(entry, &["pitch", "speed"])) {
            slot.speed = v as f32;
        }
        if let Some(v) = num(find(entry, &["startOffset", "start"])) {
            slot.start = v;
        }
        if let Some(v) = num(find(entry, &["endOffset", "end"])) {
            slot.end = Some(v);
        }
        if let Some(v) = num(find(entry, &["fadeIn"])) {
            slot.fade_in = v as f32;
        }
        if let Some(v) = num(find(entry, &["fadeOut"])) {
            slot.fade_out = v as f32;
        }
        if let Some(v) = text(find(entry, &["keymode"])) {
            let mode = v.to_ascii_lowercase().replace(['/', ' '], "-");
            if let Ok(km) = serde_json::from_value::<engine::Keymode>(Value::String(mode)) {
                slot.keymode = km;
            }
        }
        if let Some(v) = find(entry, &["channelPriority", "priority"]) {
            match v {
                Value::String(s) => {
                    let p = s.to_ascii_lowercase();
                    if let Ok(pri) =
                        serde_json::from_value::<engine::Priority>(Value::String(p))
                    {
                        slot.priority = pri;
                    }
                }
                _ => {
                    if let Some(n) = num(Some(v)) {
                        slot.priority = match n as i64 {
                            1 => engine::Priority::High,
                            2 => engine::Priority::Highest,
                            _ => engine::Priority::Normal,
                        };
                    }
                }
            }
        }
        if let Some(v) = text(find(entry, &["color", "keyColor"])) {
            slot.color = Some(v);
        }
        if let Some(v) = text(find(entry, &["label", "keyLabel"])) {
            slot.label = Some(v);
        }

        for prop in entry.keys() {
            let lower = prop.to_ascii_lowercase();
            let known = [
                "filename",
                "displaykeyid",
                "loop",
                "volume",
                "pan",
                "pitch",
                "speed",
                "startoffset",
                "start",
                "endoffset",
                "end",
                "fadein",
                "fadeout",
                "keymode",
                "channelpriority",
                "priority",
                "color",
                "keycolor",
                "label",
                "keylabel",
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

    let mut master_volume = None;
    if let Some(global) = obj
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("globalSettings"))
        .and_then(|(_, v)| v.as_object())
    {
        master_volume = find(global, &["masterVolume"])
            .and_then(|v| num(Some(v)))
            .map(|v| (v / 100.0) as f32);
    }

    Ok(Imported { bank, report, master_volume })
}
