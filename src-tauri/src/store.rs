// store.rs — keymap and prefs persistence.

use crate::model::{Keymap, Prefs};
use std::collections::{HashMap, HashSet};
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
    // Windows treats `/` as `\`, so `\/host/share` is a share too: check one form only.
    let file = &file.replace('/', "\\");
    // `\\?\C:\...` is a local path in verbatim form (what canonicalize and the resource dir
    // return); `\\?\UNC\...` is still a share.
    let local = file
        .strip_prefix("\\\\?\\")
        .is_some_and(|rest| rest.as_bytes().get(1) == Some(&b':'));
    let unc = !local && file.starts_with("\\\\");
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
    // Keep the last good version next to it: a keymap is hours of work.
    if path.exists() {
        let _ = std::fs::copy(path, path.with_extension("sscmap.bak"));
    }
    write_atomic(path, text.as_bytes()).map_err(|e| format!("write keymap: {e}"))
}

/// Write a temp file, flush it to disk, then rename it over `path`. A crash, power cut or full
/// disk leaves either the old file or the new one, never a half-written one. The rename is
/// retried because antivirus and OneDrive briefly hold files open.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    let result = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        let mut tries = 0;
        loop {
            match std::fs::rename(&tmp, path) {
                Ok(()) => return Ok(()),
                Err(e) if tries < 10 && e.kind() == std::io::ErrorKind::PermissionDenied => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                Err(e) => return Err(e),
            }
        }
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Same file, or byte-identical: re-saving a set into its own folder reuses its sounds.
fn same_content(a: &Path, b: &Path) -> bool {
    if let (Ok(x), Ok(y)) = (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        if x == y {
            return true;
        }
    }
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) if x.len() == y.len() => std::fs::read(a).ok() == std::fs::read(b).ok(),
        _ => false,
    }
}

/// Where `src` goes inside `sounds`: its own name, or `name (2).ext` when that name already
/// holds a different sound (two `kick.wav` from different folders, or another set's file).
fn place(src: &Path, sounds: &Path, placed: &mut HashMap<PathBuf, PathBuf>, used: &mut HashSet<PathBuf>) -> Result<PathBuf, String> {
    if let Some(dest) = placed.get(src) {
        return Ok(dest.clone());
    }
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = Path::new(&name).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = Path::new(&name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut n = 1;
    let dest = loop {
        let candidate = sounds.join(if n == 1 { name.clone() } else { format!("{stem} ({n}){ext}") });
        n += 1;
        if used.contains(&candidate) {
            continue;
        }
        if candidate.exists() && !same_content(src, &candidate) {
            continue;
        }
        break candidate;
    };
    if src.exists() && !dest.exists() {
        std::fs::copy(src, &dest).map_err(|e| format!("copy {}: {e}", src.display()))?;
    }
    used.insert(dest.clone());
    placed.insert(src.to_path_buf(), dest.clone());
    Ok(dest)
}

pub fn save_with_sounds(keymap: &Keymap, dir: &Path) -> Result<PathBuf, String> {
    let sounds = dir.join("sounds");
    std::fs::create_dir_all(&sounds).map_err(|e| e.to_string())?;
    let mut placed = HashMap::new();
    let mut used = HashSet::new();
    let mut copy = keymap.clone();
    for bank in &mut copy.banks {
        for slot in bank.keys.values_mut() {
            if let Some(file) = slot.file.clone() {
                if is_sound_path(&file) {
                    let dest = place(Path::new(&file), &sounds, &mut placed, &mut used)?;
                    slot.file = Some(rel(dir, &dest));
                }
            }
            if let Some(pl) = &mut slot.playlist {
                for item in &mut pl.items {
                    if is_sound_path(&item.file) {
                        let dest = place(Path::new(&item.file), &sounds, &mut placed, &mut used)?;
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
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Prefs::default();
    };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        // Keep the unreadable file for support instead of overwriting it on the next save.
        let _ = std::fs::copy(&path, dir.join("prefs.bad.json"));
        Prefs::default()
    })
}

pub fn save_prefs(dir: &Path, prefs: &Prefs) -> Result<(), String> {
    // A "New window" instance has its own session settings (e.g. a second output device);
    // writing them would change the main window's device on the next launch.
    if crate::is_extra_window() {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    write_atomic(&dir.join("prefs.json"), text.as_bytes()).map_err(|e| format!("write prefs: {e}"))
}

/// Unsaved work, written every 30 s while there are changes and removed on a normal exit.
/// It survives a crash, a power cut or Windows shutting down with the app open.
#[derive(serde::Serialize, serde::Deserialize)]
struct Recovery {
    path: Option<PathBuf>,
    keymap: Keymap,
}

fn recovery_file(dir: &Path) -> PathBuf {
    dir.join("recovery.json")
}

pub fn write_recovery(dir: &Path, keymap: &Keymap, path: Option<&Path>) -> Result<(), String> {
    let text = serde_json::to_string(&Recovery { path: path.map(Path::to_path_buf), keymap: keymap.clone() })
        .map_err(|e| e.to_string())?;
    write_atomic(&recovery_file(dir), text.as_bytes()).map_err(|e| e.to_string())
}

pub fn clear_recovery(dir: &Path) {
    let _ = std::fs::remove_file(recovery_file(dir));
}

/// The unsaved work left by a session that did not exit normally, with the same path checks
/// as a keymap file.
pub fn take_recovery(dir: &Path) -> Option<(Keymap, Option<PathBuf>)> {
    let text = std::fs::read_to_string(recovery_file(dir)).ok()?;
    let Recovery { path, mut keymap } = serde_json::from_str(&text).ok()?;
    for bank in &mut keymap.banks {
        for slot in bank.keys.values_mut() {
            slot.file = slot.file.take().filter(|f| is_sound_path(f));
            if let Some(pl) = &mut slot.playlist {
                pl.items.retain(|item| is_sound_path(&item.file));
            }
        }
    }
    Some((keymap, path))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_shares_are_refused_in_any_slash_form() {
        for share in [r"\\evil\s\a.wav", r"//evil/s/a.wav", r"\/evil/s/a.wav", r"/\evil\s\a.wav", r"\\?\UNC\evil\s\a.wav"] {
            assert!(!is_sound_path(share), "{share}");
        }
        assert!(is_sound_path(r"C:\Music\kick.wav"));
        assert!(is_sound_path(r"\\?\C:\Music\kick.wav"));
        assert!(is_sound_path("sounds/kick.wav"));
        assert!(!is_sound_path(r"C:\Windows\notepad.exe"));
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("ssc-atomic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.sscmap");
        write_atomic(&path, b"old").unwrap();
        write_atomic(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert!(!dir.join("a.sscmap.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_keeps_the_previous_file_as_bak() {
        let dir = std::env::temp_dir().join(format!("ssc-bak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("set.sscmap");
        std::fs::write(&path, "previous").unwrap();
        save_keymap(&Keymap::default(), &path).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("set.sscmap.bak")).unwrap(), "previous");
        assert!(load_keymap(&path).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recovery_round_trip_keeps_work_and_drops_shares() {
        let dir = std::env::temp_dir().join(format!("ssc-rec-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut map = Keymap::default();
        for (key, file) in [("1e", r"C:\Music\kick.wav"), ("1f", r"\/evil/s/a.wav")] {
            let slot = crate::model::KeySlot { file: Some(file.into()), ..Default::default() };
            map.banks[0].keys.insert(key.into(), slot);
        }
        write_recovery(&dir, &map, Some(Path::new(r"C:\sets\live.sscmap"))).unwrap();
        let (back, path) = take_recovery(&dir).unwrap();
        assert_eq!(path.as_deref(), Some(Path::new(r"C:\sets\live.sscmap")));
        assert_eq!(back.banks[0].keys["1e"].file.as_deref(), Some(r"C:\Music\kick.wav"));
        assert_eq!(back.banks[0].keys["1f"].file, None);
        clear_recovery(&dir);
        assert!(take_recovery(&dir).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_with_sounds_keeps_same_named_files_apart() {
        let root = std::env::temp_dir().join(format!("ssc-sws-{}", std::process::id()));
        for (sub, body) in [("a", "AAAA"), ("b", "BB")] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
            std::fs::write(root.join(sub).join("kick.wav"), body).unwrap();
        }
        let mut map = Keymap::default();
        for (key, sub) in [("1e", "a"), ("1f", "b")] {
            let slot = crate::model::KeySlot { file: Some(root.join(sub).join("kick.wav").to_string_lossy().into_owned()), ..Default::default() };
            map.banks[0].keys.insert(key.into(), slot);
        }
        let out = root.join("out");
        save_with_sounds(&map, &out).unwrap();
        assert_eq!(std::fs::read_to_string(out.join("sounds").join("kick.wav")).unwrap(), "AAAA");
        assert_eq!(std::fs::read_to_string(out.join("sounds").join("kick (2).wav")).unwrap(), "BB");
        // Saving the same set again reuses the files instead of adding copies.
        save_with_sounds(&map, &out).unwrap();
        assert_eq!(std::fs::read_dir(out.join("sounds")).unwrap().count(), 2);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
