use crate::model::{Track, UNKNOWN_ALBUM, UNKNOWN_ARTIST, UNKNOWN_GENRE};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::prelude::Accessor;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub const SUPPORTED_EXTENSIONS: [&str; 5] = ["mp3", "flac", "wav", "ogg", "m4a"];

pub fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            let lower = e.to_lowercase();
            SUPPORTED_EXTENSIONS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

pub fn track_id(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn clean(value: Option<&str>) -> Option<String> {
    value
        .map(|s| s.trim().trim_matches('\0').trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Read one file. Never fails: when tags are missing or broken, the file name is used.
pub fn read_track(path: &Path) -> Track {
    let file_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown Title")
        .to_string();

    let mut track = Track {
        id: track_id(path),
        path: path.to_path_buf(),
        title: file_name,
        artist: UNKNOWN_ARTIST.to_string(),
        album: UNKNOWN_ALBUM.to_string(),
        track_no: None,
        year: None,
        duration_ms: 0,
        genre: UNKNOWN_GENRE.to_string(),
    };

    let Ok(tagged) = lofty::read_from_path(path) else {
        return track;
    };

    track.duration_ms = tagged.properties().duration().as_millis() as u64;

    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        if let Some(title) = clean(tag.title().as_deref()) {
            track.title = title;
        }
        if let Some(artist) = clean(tag.artist().as_deref()) {
            track.artist = artist;
        }
        if let Some(album) = clean(tag.album().as_deref()) {
            track.album = album;
        }
        track.track_no = tag.track();
        track.year = tag.date().map(|d| d.year as u32);
        if let Some(genre) = clean(tag.genre().as_deref()) {
            track.genre = genre;
        }
    }

    track
}

/// Embedded cover art of a file (front cover preferred, else the first picture).
pub fn read_cover(path: &Path) -> Option<Vec<u8>> {
    let tagged = lofty::read_from_path(path).ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let pictures = tag.pictures();
    let picture = pictures
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures.first())?;
    let data = picture.data();
    if data.is_empty() || data.len() > 12 * 1024 * 1024 {
        return None;
    }
    Some(data.to_vec())
}

/// Scan all supported files under the given folders. `progress` gets the count so far.
pub fn scan_folders(folders: &[PathBuf], progress: &mut dyn FnMut(usize)) -> Vec<Track> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut tracks = Vec::new();
    for folder in folders {
        if !folder.is_dir() {
            continue;
        }
        for entry in WalkDir::new(folder)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if !entry.file_type().is_file() || !is_supported(path) {
                continue;
            }
            let id = track_id(path);
            if !seen.insert(id.clone()) {
                continue;
            }
            tracks.push(read_track(path));
            progress(tracks.len());
        }
    }
    tracks
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("litetune-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_wav(path: &Path, seconds: u32) {
        let rate = 8000u32;
        let samples = rate * seconds;
        let data_len = samples * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.resize(bytes.len() + data_len as usize, 0);
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn extension_filter() {
        assert!(is_supported(Path::new("a/b/song.MP3")));
        assert!(is_supported(Path::new("song.flac")));
        assert!(is_supported(Path::new("song.wav")));
        assert!(is_supported(Path::new("song.ogg")));
        assert!(is_supported(Path::new("song.m4a")));
        assert!(!is_supported(Path::new("cover.jpg")));
        assert!(!is_supported(Path::new("notes.txt")));
        assert!(!is_supported(Path::new("noext")));
    }

    #[test]
    fn scan_reads_wav_and_ignores_other_files() {
        let dir = temp_dir("scan");
        let sub = dir.join("sub");
        fs::create_dir_all(&sub).unwrap();
        write_wav(&dir.join("Tone.wav"), 2);
        write_wav(&sub.join("Lower.wav"), 1);
        fs::write(dir.join("cover.jpg"), b"not audio").unwrap();
        fs::write(dir.join("song.mp3"), b"not really an mp3").unwrap();

        let mut count = 0;
        let tracks = scan_folders(&[dir.clone()], &mut |n| count = n);
        assert_eq!(tracks.len(), 3);
        assert_eq!(count, 3);

        let tone = tracks.iter().find(|t| t.title == "Tone").unwrap();
        assert_eq!(tone.artist, UNKNOWN_ARTIST);
        assert_eq!(tone.album, UNKNOWN_ALBUM);
        assert!(tone.duration_ms >= 1900 && tone.duration_ms <= 2100, "{}", tone.duration_ms);
        assert!(read_cover(&tone.path).is_none());

        // Broken mp3 still gets an entry with a file-name title.
        let mp3 = tracks.iter().find(|t| t.title == "song").unwrap();
        assert_eq!(mp3.duration_ms, 0);

        // Duplicate folder does not duplicate tracks.
        let twice = scan_folders(&[dir.clone(), dir.clone()], &mut |_| {});
        assert_eq!(twice.len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_folder_is_skipped() {
        let missing = std::env::temp_dir().join("litetune-does-not-exist-xyz");
        let tracks = scan_folders(&[missing], &mut |_| {});
        assert!(tracks.is_empty());
    }
}
