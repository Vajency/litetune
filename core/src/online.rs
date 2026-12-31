//! Helpers for online search and the audio cache (yt-dlp front end).
//! Pure logic only: no process spawn, no network.

use crate::model::{Track, UNKNOWN_GENRE};
use serde_json::Value;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

/// Prefix of online track ids in the queue.
pub const ONLINE_PREFIX: &str = "yt:";
/// Max size of the audio cache folder.
pub const MAX_CACHE_BYTES: u64 = 500 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineTrack {
    /// Queue id: `yt:<video id>`.
    pub id: String,
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    pub url: String,
}

impl OnlineTrack {
    /// Placeholder track so the player can show online items like local ones.
    pub fn as_track(&self) -> Track {
        Track {
            id: self.id.clone(),
            path: PathBuf::new(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: "YouTube".to_string(),
            track_no: None,
            year: None,
            duration_ms: self.duration_ms,
            genre: UNKNOWN_GENRE.to_string(),
        }
    }
}

pub fn is_online_id(id: &str) -> bool {
    id.starts_with(ONLINE_PREFIX)
}

/// Parse the JSON printed by `yt-dlp -J --flat-playlist "ytsearch20:<query>"`.
pub fn parse_search_json(text: &str) -> Result<Vec<OnlineTrack>, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|_| "yt-dlp gave an answer that is not JSON.".to_string())?;
    let entries = value
        .get("entries")
        .and_then(|e| e.as_array())
        .ok_or_else(|| "yt-dlp found no results.".to_string())?;
    let mut out = Vec::new();
    for e in entries {
        let Some(video_id) = e
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        else {
            continue;
        };
        let title = e
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("(no title)")
            .to_string();
        let artist = ["channel", "uploader", "uploader_id"]
            .iter()
            .find_map(|k| e.get(*k).and_then(|v| v.as_str()))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown")
            .to_string();
        let duration_ms = e
            .get("duration")
            .and_then(|v| v.as_f64())
            .filter(|d| *d > 0.0)
            .map(|d| (d * 1000.0) as u64)
            .unwrap_or(0);
        out.push(OnlineTrack {
            id: format!("{ONLINE_PREFIX}{video_id}"),
            video_id: video_id.to_string(),
            title,
            artist,
            duration_ms,
            url: format!("https://www.youtube.com/watch?v={video_id}"),
        });
    }
    if out.is_empty() {
        return Err("yt-dlp found no results.".to_string());
    }
    Ok(out)
}

/// Find yt-dlp in this order: the path from settings, next to the exe, then on PATH.
pub fn find_yt_dlp(custom: &str, exe_dir: Option<&Path>, path_env: Option<&OsStr>) -> Option<PathBuf> {
    let custom = custom.trim();
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return Some(p);
        }
    }
    let name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
    if let Some(dir) = exe_dir {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(paths) = path_env {
        for dir in std::env::split_paths(paths) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Audio cache folder: `%LOCALAPPDATA%\LiteTune\cache` on Windows.
/// `LITETUNE_CACHE_DIR` overrides it.
pub fn cache_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("LITETUNE_CACHE_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    if cfg!(windows) {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.trim().is_empty() {
                return PathBuf::from(local).join("LiteTune").join("cache");
            }
        }
    } else if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("litetune");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".cache").join("litetune");
    }
    PathBuf::from(".litetune-cache")
}

/// Keep the cache folder under `max_bytes`: delete the oldest files first.
pub fn prune_cache(dir: &Path, max_bytes: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
    let mut total: u64 = 0;
    for e in entries.flatten() {
        let Ok(meta) = e.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let size = meta.len();
        total += size;
        let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        files.push((modified, size, e.path()));
    }
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|(t, _, _)| *t);
    for (_, size, path) in files {
        if total <= max_bytes {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

/// Cached audio file for a video id, when it already exists.
pub fn cached_audio(dir: &Path, video_id: &str) -> Option<PathBuf> {
    let prefix = format!("{video_id}.");
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with(&prefix) || name.ends_with(".part") || name.ends_with(".ytdl") {
            continue;
        }
        let Ok(meta) = e.metadata() else {
            continue;
        };
        if !meta.is_file() || meta.len() < 1024 {
            continue;
        }
        let t = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        if best.as_ref().map(|(bt, _)| t > *bt).unwrap_or(true) {
            best = Some((t, e.path()));
        }
    }
    best.map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("litetune-online-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_ytdlp_search_json() {
        let json = r#"{
            "entries": [
                {"id": "abc123", "title": "  Song One  ", "channel": "Artist A", "duration": 215.5},
                {"id": "def456", "title": "Song Two", "uploader": "Artist B", "duration": null},
                {"title": "No id"},
                {"id": "ghi789"}
            ]
        }"#;
        let list = parse_search_json(json).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].id, "yt:abc123");
        assert_eq!(list[0].video_id, "abc123");
        assert_eq!(list[0].title, "Song One");
        assert_eq!(list[0].artist, "Artist A");
        assert_eq!(list[0].duration_ms, 215_500);
        assert_eq!(list[0].url, "https://www.youtube.com/watch?v=abc123");
        assert_eq!(list[1].artist, "Artist B");
        assert_eq!(list[1].duration_ms, 0);
        assert_eq!(list[2].title, "(no title)");
        assert_eq!(list[2].artist, "Unknown");
        assert!(is_online_id(&list[0].id));
        assert!(!is_online_id("C:/Music/a.mp3"));
        assert_eq!(list[0].as_track().title, "Song One");
    }

    #[test]
    fn rejects_bad_search_json() {
        assert!(parse_search_json("not json").is_err());
        assert!(parse_search_json("{}").is_err());
        assert!(parse_search_json(r#"{"entries": []}"#).is_err());
        assert!(parse_search_json(r#"{"entries": [{"title": "x"}]}"#).is_err());
    }

    #[test]
    fn finds_yt_dlp_in_order() {
        let root = temp_dir("find");
        let exe_dir = root.join("app");
        let path_dir = root.join("tools");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(&path_dir).unwrap();
        let name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
        let custom = root.join("custom").join(name);
        let beside = exe_dir.join(name);
        let on_path = path_dir.join(name);
        let path_env = std::ffi::OsString::from(path_dir.as_os_str());
        let path_env = Some(path_env.as_os_str());

        // Nothing found.
        assert_eq!(find_yt_dlp("", Some(&exe_dir), path_env), None);
        // On PATH only.
        fs::write(&on_path, b"x").unwrap();
        assert_eq!(find_yt_dlp("", Some(&exe_dir), path_env), Some(on_path.clone()));
        // Next to the exe wins over PATH.
        fs::write(&beside, b"x").unwrap();
        assert_eq!(find_yt_dlp("", Some(&exe_dir), path_env), Some(beside.clone()));
        // The custom path wins over both.
        fs::create_dir_all(custom.parent().unwrap()).unwrap();
        fs::write(&custom, b"x").unwrap();
        assert_eq!(
            find_yt_dlp(custom.to_str().unwrap(), Some(&exe_dir), path_env),
            Some(custom.clone())
        );
        // A custom path that does not exist falls back to the next option.
        assert_eq!(
            find_yt_dlp("Z:/nope/yt-dlp.exe", Some(&exe_dir), path_env),
            Some(beside)
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prune_deletes_oldest_first() {
        let dir = temp_dir("prune");
        let mut paths = Vec::new();
        for i in 0..3 {
            let p = dir.join(format!("old{i}.m4a"));
            fs::write(&p, vec![0u8; 100]).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(30));
            paths.push(p);
        }
        prune_cache(&dir, 250);
        assert!(!paths[0].exists(), "oldest file must be deleted first");
        assert!(paths[1].exists());
        assert!(paths[2].exists());
        // Under the limit: nothing happens.
        prune_cache(&dir, 1000);
        assert!(paths[1].exists() && paths[2].exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cached_audio_skips_partial_files() {
        let dir = temp_dir("cache");
        assert_eq!(cached_audio(&dir, "abc"), None);
        let data = vec![7u8; 2048];
        fs::write(dir.join("abc.m4a.part"), &data).unwrap();
        assert_eq!(cached_audio(&dir, "abc"), None);
        fs::write(dir.join("abc.webm"), &data).unwrap();
        assert_eq!(cached_audio(&dir, "abc"), Some(dir.join("abc.webm")));
        let _ = fs::remove_dir_all(&dir);
    }
}
