use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const UNKNOWN_ARTIST: &str = "Unknown Artist";
pub const UNKNOWN_ALBUM: &str = "Unknown Album";
pub const UNKNOWN_GENRE: &str = "Unknown Genre";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Track {
    /// Stable id: the file path.
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_no: Option<u32>,
    pub year: Option<u32>,
    pub duration_ms: u64,
    #[serde(default = "default_genre")]
    pub genre: String,
}

fn default_genre() -> String {
    UNKNOWN_GENRE.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub tracks: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Library {
    #[serde(default)]
    pub folders: Vec<PathBuf>,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub playlists: Vec<Playlist>,
    #[serde(default = "default_volume")]
    pub volume: f32,
    /// Autoplay: keep playing after the queue ends.
    #[serde(default)]
    pub autoplay: bool,
    /// Read YouTube cookies from installed browsers for online playback.
    #[serde(default)]
    pub youtube_use_browser_cookies: bool,
}

fn default_volume() -> f32 {
    0.8
}

impl Default for Library {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            tracks: Vec::new(),
            playlists: Vec::new(),
            volume: default_volume(),
            autoplay: false,
            youtube_use_browser_cookies: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumGroup {
    pub album: String,
    pub artist: String,
    pub track_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtistGroup {
    pub artist: String,
    pub track_count: usize,
    pub album_count: usize,
}

impl Library {
    pub fn track_by_id(&self, id: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn playlist(&self, id: &str) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn playlist_mut(&mut self, id: &str) -> Option<&mut Playlist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }

    /// Add a folder. Returns false when it is already in the list.
    pub fn add_folder(&mut self, path: PathBuf) -> bool {
        let norm = path.to_string_lossy().to_lowercase();
        if self
            .folders
            .iter()
            .any(|f| f.to_string_lossy().to_lowercase() == norm)
        {
            return false;
        }
        self.folders.push(path);
        true
    }

    pub fn remove_folder(&mut self, index: usize) {
        if index < self.folders.len() {
            self.folders.remove(index);
        }
    }

    /// Replace the track list after a scan. Playlists drop ids that no longer exist.
    pub fn set_tracks(&mut self, tracks: Vec<Track>) {
        self.tracks = tracks;
        let existing: std::collections::HashSet<&str> =
            self.tracks.iter().map(|t| t.id.as_str()).collect();
        for playlist in &mut self.playlists {
            playlist.tracks.retain(|id| existing.contains(id.as_str()));
        }
    }

    pub fn albums(&self) -> Vec<AlbumGroup> {
        let mut out: Vec<AlbumGroup> = Vec::new();
        for t in &self.tracks {
            if let Some(g) = out
                .iter_mut()
                .find(|g| g.album == t.album && g.artist == t.artist)
            {
                g.track_count += 1;
            } else {
                out.push(AlbumGroup {
                    album: t.album.clone(),
                    artist: t.artist.clone(),
                    track_count: 1,
                });
            }
        }
        out.sort_by(|a, b| {
            a.album
                .to_lowercase()
                .cmp(&b.album.to_lowercase())
                .then_with(|| a.artist.to_lowercase().cmp(&b.artist.to_lowercase()))
        });
        out
    }

    pub fn artists(&self) -> Vec<ArtistGroup> {
        let mut out: Vec<ArtistGroup> = Vec::new();
        let mut albums_seen: Vec<(String, Vec<String>)> = Vec::new();
        for t in &self.tracks {
            match out.iter_mut().find(|g| g.artist == t.artist) {
                Some(g) => g.track_count += 1,
                None => out.push(ArtistGroup {
                    artist: t.artist.clone(),
                    track_count: 1,
                    album_count: 0,
                }),
            }
            match albums_seen.iter_mut().find(|(a, _)| *a == t.artist) {
                Some((_, albums)) => {
                    if !albums.contains(&t.album) {
                        albums.push(t.album.clone());
                    }
                }
                None => albums_seen.push((t.artist.clone(), vec![t.album.clone()])),
            }
        }
        for g in &mut out {
            g.album_count = albums_seen
                .iter()
                .find(|(a, _)| *a == g.artist)
                .map(|(_, albums)| albums.len())
                .unwrap_or(0);
        }
        out.sort_by(|a, b| a.artist.to_lowercase().cmp(&b.artist.to_lowercase()));
        out
    }

    /// Tracks of an album, in track-number order.
    pub fn album_tracks(&self, album: &str, artist: &str) -> Vec<&Track> {
        let mut out: Vec<&Track> = self
            .tracks
            .iter()
            .filter(|t| t.album == album && t.artist == artist)
            .collect();
        out.sort_by(|a, b| {
            a.track_no
                .unwrap_or(u32::MAX)
                .cmp(&b.track_no.unwrap_or(u32::MAX))
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        out
    }

    pub fn artist_tracks(&self, artist: &str) -> Vec<&Track> {
        let mut out: Vec<&Track> = self.tracks.iter().filter(|t| t.artist == artist).collect();
        out.sort_by(|a, b| {
            a.album
                .to_lowercase()
                .cmp(&b.album.to_lowercase())
                .then_with(|| {
                    a.track_no
                        .unwrap_or(u32::MAX)
                        .cmp(&b.track_no.unwrap_or(u32::MAX))
                })
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        out
    }

    fn next_playlist_id(&self) -> String {
        let mut n = self.playlists.len() + 1;
        loop {
            let id = format!("pl-{n}");
            if self.playlist(&id).is_none() {
                return id;
            }
            n += 1;
        }
    }

    /// Create a playlist and return its id.
    pub fn create_playlist(&mut self, name: &str) -> String {
        let id = self.next_playlist_id();
        let name = name.trim();
        let name = if name.is_empty() {
            "New Playlist".to_string()
        } else {
            name.to_string()
        };
        self.playlists.push(Playlist {
            id: id.clone(),
            name,
            tracks: Vec::new(),
        });
        id
    }

    pub fn rename_playlist(&mut self, id: &str, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(p) = self.playlist_mut(id) {
            p.name = name.to_string();
        }
    }

    pub fn delete_playlist(&mut self, id: &str) {
        self.playlists.retain(|p| p.id != id);
    }

    /// Add a track to a playlist. Returns false if it is already there.
    pub fn add_to_playlist(&mut self, playlist_id: &str, track_id: &str) -> bool {
        if self.track_by_id(track_id).is_none() {
            return false;
        }
        match self.playlist_mut(playlist_id) {
            Some(p) => {
                if p.tracks.iter().any(|t| t == track_id) {
                    false
                } else {
                    p.tracks.push(track_id.to_string());
                    true
                }
            }
            None => false,
        }
    }

    pub fn remove_from_playlist(&mut self, playlist_id: &str, index: usize) {
        if let Some(p) = self.playlist_mut(playlist_id) {
            if index < p.tracks.len() {
                p.tracks.remove(index);
            }
        }
    }

    pub fn playlist_tracks(&self, playlist_id: &str) -> Vec<&Track> {
        match self.playlist(playlist_id) {
            Some(p) => p
                .tracks
                .iter()
                .filter_map(|id| self.track_by_id(id))
                .collect(),
            None => Vec::new(),
        }
    }
}
