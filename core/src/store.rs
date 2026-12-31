use crate::model::Library;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Folder for LiteTune data: `%APPDATA%\LiteTune` on Windows, `~/.config/litetune`
/// elsewhere. `LITETUNE_DATA_DIR` overrides it.
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("LITETUNE_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    if cfg!(windows) {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("LiteTune");
            }
        }
    } else if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("litetune");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config").join("litetune");
    }
    PathBuf::from(".litetune")
}

pub fn library_path() -> PathBuf {
    data_dir().join("library.json")
}

pub fn load_from(path: &Path) -> Library {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => Library::default(),
    }
}

pub fn save_to(path: &Path, library: &Library) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(library)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    if fs::rename(&tmp, path).is_err() {
        // Windows does not always replace an existing file with rename.
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path)?;
    }
    Ok(())
}

pub fn load_library() -> Library {
    load_from(&library_path())
}

pub fn save_library(library: &Library) -> io::Result<()> {
    save_to(&library_path(), library)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("litetune-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("library.json");

        let mut lib = Library::default();
        lib.add_folder(PathBuf::from("C:/Music"));
        lib.set_tracks(vec![Track {
            id: "C:/Music/a.mp3".into(),
            path: PathBuf::from("C:/Music/a.mp3"),
            title: "A".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            track_no: Some(1),
            year: Some(2020),
            duration_ms: 123_000,
            genre: "Rock".into(),
        }]);
        let pl = lib.create_playlist("Favourites");
        assert!(lib.add_to_playlist(&pl, "C:/Music/a.mp3"));
        assert!(!lib.add_to_playlist(&pl, "C:/Music/a.mp3"));
        assert!(!lib.add_to_playlist(&pl, "missing"));
        lib.volume = 0.5;

        save_to(&path, &lib).unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded, lib);

        // Saving again overwrites the existing file.
        save_to(&path, &lib).unwrap();
        assert_eq!(load_from(&path), lib);

        // Corrupt or missing files give an empty library.
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(load_from(&path), Library::default());
        assert_eq!(load_from(&dir.join("missing.json")), Library::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn playlist_edit_and_scan_refresh() {
        let mut lib = Library::default();
        let t = |name: &str| Track {
            id: name.into(),
            path: PathBuf::from(name),
            title: name.into(),
            artist: "x".into(),
            album: "y".into(),
            track_no: None,
            year: None,
            duration_ms: 1000,
            genre: "Unknown Genre".into(),
        };
        lib.set_tracks(vec![t("a"), t("b"), t("c")]);
        let pl = lib.create_playlist("  Road Trip ");
        assert_eq!(lib.playlist(&pl).unwrap().name, "Road Trip");
        lib.add_to_playlist(&pl, "a");
        lib.add_to_playlist(&pl, "c");
        lib.rename_playlist(&pl, "Trip");
        assert_eq!(lib.playlist(&pl).unwrap().name, "Trip");
        lib.remove_from_playlist(&pl, 0);
        assert_eq!(lib.playlist(&pl).unwrap().tracks, vec!["c".to_string()]);

        // A rescan without "c" drops it from the playlist.
        lib.set_tracks(vec![t("a"), t("b")]);
        assert!(lib.playlist(&pl).unwrap().tracks.is_empty());

        lib.delete_playlist(&pl);
        assert!(lib.playlists.is_empty());

        assert_eq!(lib.albums().len(), 1);
        assert_eq!(lib.albums()[0].track_count, 2);
        assert_eq!(lib.artists()[0].track_count, 2);
        let album = lib.album_tracks("y", "x");
        assert_eq!(album.len(), 2);
    }
}
