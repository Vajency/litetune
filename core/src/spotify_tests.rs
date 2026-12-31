//! Tests for the Spotify import parsers and fuzzy matching.
use crate::*;
use std::path::PathBuf;


fn track(id: &str, title: &str, artist: &str, album: &str) -> Track {
    Track {
        id: id.into(),
        path: PathBuf::from(format!("{id}.mp3")),
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        track_no: None,
        year: None,
        duration_ms: 1000,
        genre: "Unknown Genre".into(),
    }
}

const EXPORTIFY_CSV: &str = "Track URI,Track Name,Artist URI(s),Artist Name(s),Album URI,Album Name,Track Duration (ms)\nspotify:track:1,\"Hello, World\",uri,The Artist,uri,Big Album,200000\nspotify:track:2,\"Song (feat. Guest)\",uri,Other Artist,uri,Second Album,180000\nspotify:track:3,Completely Unknown,uri,Nobody,uri,Nowhere,1000\n";

#[test]
fn parses_exportify_csv() {
    let pl = parse_csv(EXPORTIFY_CSV, "Road Trip").unwrap();
    assert_eq!(pl.name, "Road Trip");
    assert_eq!(pl.rows.len(), 3);
    assert_eq!(pl.rows[0].title, "Hello, World");
    assert_eq!(pl.rows[0].artist, "The Artist");
    assert_eq!(pl.rows[0].album, "Big Album");
    assert_eq!(pl.rows[1].title, "Song (feat. Guest)");
}

#[test]
fn csv_needs_title_and_artist_columns() {
    assert!(parse_csv("a,b,c\n1,2,3\n", "x").is_err());
    assert!(parse_csv("", "x").is_err());
}

#[test]
fn csv_quotes_and_duplicates() {
    let csv = "Track Name,Artist Name(s),Album Name\n\"Say \"\"Hi\"\"\",A,B\n\"Line\nBreak\",A,B\n\"Say \"\"Hi\"\"\",A,B\n";
    let pl = parse_csv(csv, "P").unwrap();
    assert_eq!(pl.rows.len(), 2);
    assert_eq!(pl.rows[0].title, "Say \"Hi\"");
    assert_eq!(pl.rows[1].title, "Line\nBreak");
}

#[test]
fn parses_streaming_history_json() {
    let json = r#"[
        {"endTime":"2024-01-01 10:00","artistName":"The Artist","trackName":"Hello, World","msPlayed":200000},
        {"endTime":"2024-01-01 10:05","artistName":"The Artist","trackName":"Hello, World","msPlayed":200000},
        {"endTime":"2024-01-01 10:10","artistName":"Other","trackName":"Second","msPlayed":1000}
    ]"#;
    let lists = parse_json(json, "StreamingHistory_music_0").unwrap();
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0].name, "StreamingHistory_music_0");
    assert_eq!(lists[0].rows.len(), 2);
    assert_eq!(lists[0].rows[0].title, "Hello, World");
}

#[test]
fn parses_playlist_export_json() {
    let json = r#"{
      "playlists": [
        {"name": "Gym", "items": [
          {"addedDate": "2023-01-01", "track": {"trackName": "Hello, World", "artistName": "The Artist", "albumName": "Big Album"}},
          {"addedDate": "2023-01-02", "track": {"trackName": "", "artistName": "Broken"}},
          {"addedDate": "2023-01-03", "track": null}
        ]},
        {"name": "Empty", "items": []},
        {"name": "Chill", "items": [
          {"track": {"trackName": "Second", "artistName": "Other", "albumName": "Second Album"}}
        ]}
      ]
    }"#;
    let lists = parse_json(json, "Playlist1").unwrap();
    assert_eq!(lists.len(), 2);
    assert_eq!(lists[0].name, "Gym");
    assert_eq!(lists[0].rows.len(), 1);
    assert_eq!(lists[1].name, "Chill");
    assert_eq!(lists[1].rows[0].album, "Second Album");
}

#[test]
fn rejects_bad_json_and_unknown_shape() {
    assert!(parse_json("{ not json", "x").is_err());
    assert!(parse_json(r#"{"foo": 1}"#, "x").is_err());
    assert!(parse_json("[]", "x").is_err());
}

#[test]
fn normalize_is_case_and_punctuation_insensitive() {
    assert_eq!(normalize("Don't Stop!  Me"), "don t stop me");
    assert_eq!(normalize_title("Song (feat. Guest)"), "song");
    assert_eq!(normalize_title("Song - Remastered 2011"), "song");
    assert_eq!(normalize_title("Song - Live"), "song");
    assert_eq!(normalize_title("Plain Title"), "plain title");
}

#[test]
fn fuzzy_match_handles_case_punctuation_and_extra_artists() {
    let tracks = vec![
        track("t1", "Hello World", "The Artist", "Big Album"),
        track("t2", "Song", "Other Artist", "Second Album"),
        track("t3", "Totally Different", "The Artist", "Big Album"),
    ];
    let rows = vec![
        ImportRow {
            title: "HELLO, WORLD!".into(),
            artist: "the artist".into(),
            album: "".into(),
        },
        ImportRow {
            title: "Song (feat. Guest)".into(),
            artist: "Other Artist, Someone Else".into(),
            album: "".into(),
        },
        ImportRow {
            title: "Completely Unknown".into(),
            artist: "Nobody".into(),
            album: "Nowhere".into(),
        },
        // Same artist, different song: must not match.
        ImportRow {
            title: "Hello World (Acoustic Version)".into(),
            artist: "The Artist".into(),
            album: "".into(),
        },
    ];
    let out = match_rows(&rows, &tracks);
    assert_eq!(out.matched_ids, vec!["t1".to_string(), "t2".to_string()]);
    let missing_titles: Vec<&str> = out.missing.iter().map(|r| r.title.as_str()).collect();
    assert!(missing_titles.contains(&"Completely Unknown"));
    assert!(missing_titles.contains(&"Hello World (Acoustic Version)"));
}

#[test]
fn matching_deduplicates_repeats() {
    let tracks = vec![track("t1", "Hello World", "The Artist", "Big Album")];
    let rows = vec![
        ImportRow {
            title: "Hello World".into(),
            artist: "The Artist".into(),
            album: "".into(),
        },
        ImportRow {
            title: "hello world".into(),
            artist: "the artist".into(),
            album: "".into(),
        },
        ImportRow {
            title: "Missing".into(),
            artist: "X".into(),
            album: "".into(),
        },
        ImportRow {
            title: "MISSING!".into(),
            artist: "x".into(),
            album: "".into(),
        },
    ];
    let out = match_rows(&rows, &tracks);
    assert_eq!(out.matched_ids.len(), 1);
    assert_eq!(out.missing.len(), 1);
}

#[test]
fn parse_import_reads_csv_and_json_from_disk() {
    let dir = std::env::temp_dir().join(format!("litetune-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let csv_path = dir.join("My Playlist.csv");
    std::fs::write(&csv_path, EXPORTIFY_CSV).unwrap();
    let lists = parse_import(&csv_path).unwrap();
    assert_eq!(lists[0].name, "My Playlist");
    assert_eq!(lists[0].rows.len(), 3);

    let json_path = dir.join("StreamingHistory_music_0.json");
    std::fs::write(
        &json_path,
        r#"[{"artistName":"A","trackName":"B","msPlayed":1}]"#,
    )
    .unwrap();
    let lists = parse_import(&json_path).unwrap();
    assert_eq!(lists[0].name, "StreamingHistory_music_0");
    assert_eq!(lists[0].rows[0].title, "B");

    assert!(parse_import(&dir.join("missing.csv")).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_list_text() {
    let text = missing_to_text(&[
        ImportRow {
            title: "Song".into(),
            artist: "Band".into(),
            album: "Album".into(),
        },
        ImportRow {
            title: "Other".into(),
            artist: "Band".into(),
            album: "".into(),
        },
    ]);
    assert_eq!(text, "Band - Song (Album)\nBand - Other\n");
}
