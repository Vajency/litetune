//! Spotify library import: reads Exportify CSV files and Spotify data request
//! JSON files. No login, no API keys, no network. The picked file is the only
//! source. Imported rows are matched to local tracks by title and artist.

use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportRow {
    pub title: String,
    pub artist: String,
    pub album: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpotifyPlaylist {
    pub name: String,
    pub rows: Vec<ImportRow>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchOutcome {
    /// Local track ids that matched, in file order, without duplicates.
    pub matched_ids: Vec<String>,
    /// Rows that did not match a local track, without duplicates.
    pub missing: Vec<ImportRow>,
}

/// Read a Spotify export file. Returns one entry per playlist.
pub fn parse_import(path: &Path) -> Result<Vec<SpotifyPlaylist>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Spotify import".to_string());
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    let trimmed = text.trim_start();
    let looks_json = trimmed.starts_with('{') || trimmed.starts_with('[');
    if ext == "json" || (looks_json && ext != "csv") {
        parse_json(&text, &stem)
    } else {
        Ok(vec![parse_csv(&text, &stem)?])
    }
}

// ---------- CSV (Exportify) ----------

/// Split CSV text into records. Handles quoted fields, commas and newlines in quotes.
fn csv_records(text: &str) -> Vec<Vec<String>> {
    let mut records = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' => in_quotes = true,
                ',' => {
                    record.push(std::mem::take(&mut field));
                }
                '\r' => {}
                '\n' => {
                    record.push(std::mem::take(&mut field));
                    if record.iter().any(|f| !f.trim().is_empty()) {
                        records.push(std::mem::take(&mut record));
                    } else {
                        record.clear();
                    }
                }
                _ => field.push(c),
            }
        }
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        if record.iter().any(|f| !f.trim().is_empty()) {
            records.push(record);
        }
    }
    records
}

fn find_col(headers: &[String], names: &[&str]) -> Option<usize> {
    headers.iter().position(|h| {
        let h = h.trim().to_lowercase();
        names.iter().any(|n| h == *n)
    })
}

/// Parse an Exportify CSV file (or any CSV with track/artist/album columns).
pub fn parse_csv(text: &str, playlist_name: &str) -> Result<SpotifyPlaylist, String> {
    let records = csv_records(text);
    if records.is_empty() {
        return Err("The CSV file is empty.".into());
    }
    let headers = &records[0];
    let title_col = find_col(headers, &["track name", "title", "track", "name"])
        .ok_or("This CSV file has no \"Track Name\" column.")?;
    let artist_col = find_col(
        headers,
        &["artist name(s)", "artist name", "artists", "artist", "artist(s)"],
    )
    .ok_or("This CSV file has no \"Artist Name(s)\" column.")?;
    let album_col = find_col(headers, &["album name", "album"]);

    let mut rows: Vec<ImportRow> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for rec in records.iter().skip(1) {
        let get = |i: usize| rec.get(i).map(|s| s.trim()).unwrap_or("");
        let title = get(title_col);
        let artist = get(artist_col);
        if title.is_empty() && artist.is_empty() {
            continue;
        }
        let album = album_col.map(get).unwrap_or("").to_string();
        let key = format!(
            "{}\u{1}{}\u{1}{}",
            normalize_title(title),
            normalize(artist),
            normalize(&album)
        );
        if !seen.insert(key) {
            continue;
        }
        rows.push(ImportRow {
            title: title.to_string(),
            artist: artist.to_string(),
            album,
        });
    }
    Ok(SpotifyPlaylist {
        name: playlist_name.to_string(),
        rows,
    })
}

// ---------- JSON (Spotify data request) ----------

fn json_str<'a>(obj: &'a serde_json::Value, keys: &[&str]) -> &'a str {
    for key in keys {
        if let Some(s) = obj.get(*key).and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                return s.trim();
            }
        }
    }
    ""
}

fn row_from_json(obj: &serde_json::Value) -> Option<ImportRow> {
    // Playlist items wrap the track in "track"; streaming history does not.
    let track = obj.get("track").filter(|t| t.is_object()).unwrap_or(obj);
    let title = json_str(track, &["trackName", "title", "name"]);
    if title.is_empty() {
        return None;
    }
    let artist = json_str(track, &["artistName", "artist", "artists"]);
    let album = json_str(track, &["albumName", "album"]);
    Some(ImportRow {
        title: title.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
    })
}

fn rows_from_array(items: &[serde_json::Value]) -> Vec<ImportRow> {
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        if let Some(row) = row_from_json(item) {
            let key = format!(
                "{}\u{1}{}\u{1}{}",
                normalize_title(&row.title),
                normalize(&row.artist),
                normalize(&row.album)
            );
            if seen.insert(key) {
                rows.push(row);
            }
        }
    }
    rows
}

/// Parse JSON from a Spotify data request: a playlist export (`Playlist1.json`)
/// or a streaming history file (`StreamingHistory_music_0.json`).
pub fn parse_json(text: &str, fallback_name: &str) -> Result<Vec<SpotifyPlaylist>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("This is not valid JSON: {e}"))?;

    let mut out: Vec<SpotifyPlaylist> = Vec::new();

    // Playlist export: { "playlists": [ { "name": ..., "items": [ { "track": {...} } ] } ] }
    if let Some(playlists) = value.get("playlists").and_then(|v| v.as_array()) {
        for pl in playlists {
            let name = json_str(pl, &["name"]);
            let name = if name.is_empty() { fallback_name } else { name };
            let rows = pl
                .get("items")
                .and_then(|v| v.as_array())
                .map(|items| rows_from_array(items))
                .unwrap_or_default();
            if !rows.is_empty() {
                out.push(SpotifyPlaylist {
                    name: name.to_string(),
                    rows,
                });
            }
        }
    }

    // Single playlist object: { "name": ..., "tracks"|"items": [...] }
    if out.is_empty() {
        if let Some(items) = value
            .get("tracks")
            .or_else(|| value.get("items"))
            .and_then(|v| v.as_array())
        {
            let name = json_str(&value, &["name", "playlistName"]);
            let name = if name.is_empty() { fallback_name } else { name };
            let rows = rows_from_array(items);
            if !rows.is_empty() {
                out.push(SpotifyPlaylist {
                    name: name.to_string(),
                    rows,
                });
            }
        }
    }

    // Streaming history: [ { "endTime": ..., "artistName": ..., "trackName": ..., "msPlayed": ... } ]
    if out.is_empty() {
        if let Some(items) = value.as_array() {
            let rows = rows_from_array(items);
            if !rows.is_empty() {
                out.push(SpotifyPlaylist {
                    name: fallback_name.to_string(),
                    rows,
                });
            }
        }
    }

    if out.is_empty() {
        return Err(
            "No tracks found. Use an Exportify CSV file or a Spotify data request JSON file that has tracks."
                .into(),
        );
    }
    Ok(out)
}

// ---------- text normalization ----------

/// Lowercase, keep letters and digits, turn the rest into single spaces.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = true;
    for c in s.chars() {
        if c.is_alphanumeric() {
            for lc in c.to_lowercase() {
                out.push(lc);
            }
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

fn is_extra_tag(inner: &str) -> bool {
    let lower = inner.to_lowercase();
    ["feat", "ft.", "remaster", "remix", "live", "radio edit", "mono", "stereo", "bonus"]
        .iter()
        .any(|k| lower.contains(k))
}

/// Like `normalize`, but drops "(feat. ...)", "[Remastered]" and "- Remastered"
/// style extra text so a Spotify title still matches a shorter local title.
/// Parentheses with other words stay, so "Song (Acoustic Version)" stays distinct.
pub fn normalize_title(s: &str) -> String {
    let mut base = String::with_capacity(s.len());
    let mut inner = String::new();
    let mut open = '\0';
    for c in s.chars() {
        match c {
            '(' | '[' | '{' => {
                if open == '\0' {
                    open = c;
                    inner.clear();
                } else {
                    inner.push(c);
                }
            }
            ')' | ']' | '}' => {
                if open != '\0' {
                    if !is_extra_tag(&inner) {
                        base.push(' ');
                        base.push_str(&inner);
                        base.push(' ');
                    }
                    open = '\0';
                    inner.clear();
                }
            }
            _ if open != '\0' => inner.push(c),
            _ => base.push(c),
        }
    }
    if open != '\0' {
        base.push(' ');
        base.push_str(&inner);
    }
    let lower = base.to_lowercase();
    for sep in [" - ", " \u{2013} ", " \u{2014} "] {
        if let Some(pos) = lower.find(sep) {
            if is_extra_tag(&lower[pos + sep.len()..]) {
                base = base[..pos].to_string();
                break;
            }
        }
    }
    let n = normalize(&base);
    if n.is_empty() {
        normalize(s)
    } else {
        n
    }
}
