// store.rs — keymap and prefs persistence.

use crate::model::{Keymap, Prefs};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// `\\?\C:\x` -> `C:\x`. canonicalize and the resource dir return the verbatim form; mixing it
/// with plain paths breaks strip_prefix (keymaps would save absolute paths). `\\?\UNC\...` stays.
pub fn plain(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    match s.strip_prefix("\\\\?\\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

fn abs(base: &Path, file: &str) -> PathBuf {
    let p = Path::new(file);
    if p.is_absolute() {
        plain(p)
    } else {
        plain(&base.join(p))
    }
}

fn rel(base: &Path, path: &Path) -> String {
    let (base, path) = (plain(base), plain(path));
    match path.strip_prefix(&base) {
        Ok(rest) => rest.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().to_string(),
    }
}

/// Extensions SamSoundCard can play (audio, plus the audio track of common video files).
const SOUND_EXTENSIONS: [&str; 16] = [
    "wav", "mp3", "flac", "ogg", "oga", "m4a", "aac", "aif", "aiff", "aifc", "caf", "mp4", "m4v", "mov", "mkv", "webm",
];

/// A keymap file can come from anyone. Its sound paths may not point at a network share
/// (Windows would connect out and send credentials just to check the file) or at anything
/// that is not a sound (Open in editor would run it).
pub fn is_sound_path(file: &str) -> bool {
    // `\\?\C:\...` is a local path in verbatim form (what canonicalize and the resource dir
    // return); `\\?\UNC\...` is still a share.
    let local = file
        .strip_prefix("\\\\?\\")
        .is_some_and(|rest| rest.as_bytes().get(1) == Some(&b':'));
    let unc = !local && (file.starts_with("\\\\") || file.starts_with("//"));
    let ext = Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    !unc && SOUND_EXTENSIONS.contains(&ext.as_str())
}

/// Sounds that older builds installed into the app folder (`<install dir>\default-sounds`).
/// They no longer ship, so a keymap that still points at them gets those keys emptied instead
/// of showing them as missing. Only that exact folder: a user folder of the same name is kept.
fn was_default_sound(file: &str) -> bool {
    let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("default-sounds"))) else {
        return false;
    };
    let dir = plain(&dir).to_string_lossy().to_ascii_lowercase() + "\\";
    plain(Path::new(file))
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('/', "\\")
        .starts_with(&dir)
}

pub fn load_keymap(path: &Path) -> Result<Keymap, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("read keymap: {e}"))?;
    let mut map: Keymap =
        serde_json::from_str(&text).map_err(|e| format!("parse keymap: {e}"))?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    for bank in &mut map.banks {
        crate::model::normalize_keys(bank);
        for slot in bank.keys.values_mut() {
            if let Some(file) = slot.file.clone() {
                let full = abs(dir, &file).to_string_lossy().to_string();
                slot.file = (is_sound_path(&full) && !was_default_sound(&full)).then_some(full);
            }
            if let Some(pl) = &mut slot.playlist {
                for item in &mut pl.items {
                    item.file = abs(dir, &item.file).to_string_lossy().to_string();
                }
                pl.items.retain(|item| is_sound_path(&item.file) && !was_default_sound(&item.file));
            }
        }
        // A slot whose sound was rejected above has nothing left to play.
        bank.keys.retain(|_, slot| {
            slot.file.is_some() || slot.playlist.as_ref().is_some_and(|pl| !pl.items.is_empty())
        });
    }
    map.clamp_active();
    Ok(map)
}

pub fn save_keymap(keymap: &Keymap, path: &Path) -> Result<(), String> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut copy = keymap.clone();
    for bank in &mut copy.banks {
        for slot in bank.keys.values_mut() {
            if let Some(file) = slot.file.clone() {
                slot.file = Some(rel(dir, Path::new(&file)));
            }
            if let Some(pl) = &mut slot.playlist {
                for item in &mut pl.items {
                    item.file = rel(dir, Path::new(&item.file));
                }
            }
        }
    }
    let text = serde_json::to_string_pretty(&copy).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, text).map_err(|e| format!("write keymap: {e}"))
}

pub fn save_with_sounds(keymap: &Keymap, dir: &Path) -> Result<PathBuf, String> {
    let sounds = dir.join("sounds");
    std::fs::create_dir_all(&sounds).map_err(|e| e.to_string())?;
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut copy = keymap.clone();
    for bank in &mut copy.banks {
        for slot in bank.keys.values_mut() {
            if let Some(file) = slot.file.clone() {
                let src = PathBuf::from(&file);
                if let Some(name) = src.file_name() {
                    let dest = sounds.join(name);
                    if seen.insert(dest.clone()) && src.exists() && is_sound_path(&file) {
                        std::fs::copy(&src, &dest).map_err(|e| format!("copy {file}: {e}"))?;
                    }
                    slot.file = Some(rel(dir, &dest));
                }
            }
            if let Some(pl) = &mut slot.playlist {
                for item in &mut pl.items {
                    let src = PathBuf::from(&item.file);
                    if let Some(name) = src.file_name() {
                        let dest = sounds.join(name);
                        if seen.insert(dest.clone()) && src.exists() && is_sound_path(&item.file) {
                            std::fs::copy(&src, &dest)
                                .map_err(|e| format!("copy {}: {e}", item.file))?;
                        }
                        item.file = rel(dir, &dest);
                    }
                }
            }
        }
    }
    let target = dir.join("keymap.sscmap");
    save_keymap(&copy, &target)?;
    Ok(target)
}

pub fn resolve_missing(keymap: &mut Keymap, keymap_dir: &Path, last_dir: &Path) -> Vec<String> {
    let mut missing = Vec::new();
    let mut seen = HashSet::new();
    for bank in &mut keymap.banks {
        for slot in bank.keys.values_mut() {
            if let Some(file) = slot.file.clone() {
                let p = Path::new(&file);
                if p.exists() {
                    continue;
                }
                let name = p.file_name().map(PathBuf::from).unwrap_or_default();
                let candidates = [
                    keymap_dir.join(p),
                    keymap_dir.join("sounds").join(&name),
                    last_dir.join(p),
                    last_dir.join("sounds").join(&name),
                ];
                let mut found = None;
                for c in candidates {
                    if c.exists() {
                        found = Some(c);
                        break;
                    }
                }
                match found {
                    Some(c) => slot.file = Some(c.to_string_lossy().to_string()),
                    None => {
                        if seen.insert(file.clone()) {
                            missing.push(file);
                        }
                    }
                }
            }
            if let Some(pl) = &mut slot.playlist {
                for item in &mut pl.items {
                    let p = Path::new(&item.file);
                    if p.exists() {
                        continue;
                    }
                    let name = p.file_name().map(PathBuf::from).unwrap_or_default();
                    let candidates = [
                        keymap_dir.join(p),
                        keymap_dir.join("sounds").join(&name),
                        last_dir.join(p),
                        last_dir.join("sounds").join(&name),
                    ];
                    let mut found = None;
                    for c in candidates {
                        if c.exists() {
                            found = Some(c);
                            break;
                        }
                    }
                    match found {
                        Some(c) => item.file = c.to_string_lossy().to_string(),
                        None => {
                            if seen.insert(item.file.clone()) {
                                missing.push(item.file.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    missing
}

pub fn load_prefs(dir: &Path) -> Prefs {
    let path = dir.join("prefs.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save_prefs(dir: &Path, prefs: &Prefs) -> Result<(), String> {
    // A "New window" instance has its own session settings (e.g. a second output device);
    // writing them would change the main window's device on the next launch.
    if crate::is_extra_window() {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("prefs.json"), text).map_err(|e| format!("write prefs: {e}"))
}

pub fn push_recent(prefs: &mut Prefs, path: &str) -> bool {
    let path = std::fs::canonicalize(path)
        .map(|p| plain(&p).to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string());
    // Older builds stored the verbatim form; drop those duplicates too.
    prefs.recent_files.retain(|p| plain(Path::new(p)).to_string_lossy() != path);
    prefs.recent_files.insert(0, path);
    prefs.recent_files.truncate(24);
    true
}
