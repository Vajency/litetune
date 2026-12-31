//! Autoplay: when the queue ends, pick more tracks that fit the last played one.
//! No audio analysis, no tag writes and no network: only plain string compares.

use crate::model::Track;
use std::collections::HashSet;

/// Autoplay never repeats tracks from this many recent plays while other options exist.
pub const RECENT_LIMIT: usize = 20;

/// How many tracks autoplay adds at a time.
pub const BATCH: usize = 10;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> usize {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as usize
    }

    fn shuffle(&mut self, items: &mut [usize]) {
        for i in (1..items.len()).rev() {
            let j = self.next() % (i + 1);
            items.swap(i, j);
        }
    }
}

/// Pick up to `batch` track ids for autoplay.
///
/// Order of preference: same artist, then same album, then same genre, then the
/// rest of the library shuffled. The last played track and the last
/// `RECENT_LIMIT` played tracks are skipped while other tracks exist.
pub fn pick_autoplay(
    tracks: &[Track],
    last_id: Option<&str>,
    recent: &[String],
    batch: usize,
    seed: u64,
) -> Vec<String> {
    if tracks.is_empty() || batch == 0 {
        return Vec::new();
    }
    let tail_start = recent.len().saturating_sub(RECENT_LIMIT);
    let recent_set: HashSet<&str> = recent[tail_start..].iter().map(|s| s.as_str()).collect();
    let mut picked = select(tracks, last_id, &recent_set, batch, seed);
    if picked.is_empty() && !recent_set.is_empty() {
        // Small library: everything is recent. Allow repeats, but never the last track.
        picked = select(tracks, last_id, &HashSet::new(), batch, seed);
    }
    picked
}

fn select(
    tracks: &[Track],
    last_id: Option<&str>,
    recent: &HashSet<&str>,
    batch: usize,
    seed: u64,
) -> Vec<String> {
    let last = last_id.and_then(|id| tracks.iter().find(|t| t.id == id));
    let mut used: HashSet<usize> = HashSet::new();
    if let Some(t) = last {
        if let Some(i) = tracks.iter().position(|x| x.id == t.id) {
            used.insert(i);
        }
    }
    let mut rng = Rng(seed | 1);
    let mut out: Vec<String> = Vec::new();

    let last_artist = last.map(|t| t.artist.to_lowercase());
    let last_album = last
        .map(|t| t.album.to_lowercase())
        .filter(|a| !a.is_empty() && a != "unknown album");
    let last_genre = last
        .map(|t| t.genre.to_lowercase())
        .filter(|g| !g.is_empty() && g != "unknown genre");

    let mut push_group = |out: &mut Vec<String>, used: &mut HashSet<usize>, pred: &dyn Fn(&Track) -> bool| {
        if out.len() >= batch {
            return;
        }
        let mut group: Vec<usize> = tracks
            .iter()
            .enumerate()
            .filter(|(i, t)| !used.contains(i) && !recent.contains(t.id.as_str()) && pred(t))
            .map(|(i, _)| i)
            .collect();
        rng.shuffle(&mut group);
        for i in group {
            if out.len() >= batch {
                break;
            }
            used.insert(i);
            out.push(tracks[i].id.clone());
        }
    };

    if let Some(artist) = &last_artist {
        push_group(&mut out, &mut used, &|t| t.artist.to_lowercase() == *artist);
    }
    if let Some(album) = &last_album {
        push_group(&mut out, &mut used, &|t| t.album.to_lowercase() == *album);
    }
    if let Some(genre) = &last_genre {
        push_group(&mut out, &mut used, &|t| t.genre.to_lowercase() == *genre);
    }
    push_group(&mut out, &mut used, &|_| true);

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn track(id: &str, artist: &str, album: &str, genre: &str) -> Track {
        Track {
            id: id.into(),
            path: PathBuf::from(format!("{id}.mp3")),
            title: id.into(),
            artist: artist.into(),
            album: album.into(),
            track_no: None,
            year: None,
            duration_ms: 1000,
            genre: genre.into(),
        }
    }

    fn library() -> Vec<Track> {
        vec![
            track("cur", "Artist A", "Album X", "Rock"),
            track("a1", "Artist A", "Album X", "Rock"),
            track("a2", "Artist A", "Album X", "Rock"),
            track("b1", "Artist B", "Album X", "Rock"),
            track("g1", "Artist C", "Album Y", "Rock"),
            track("g2", "Artist C", "Album Y", "Rock"),
            track("o1", "Artist D", "Album Z", "Jazz"),
            track("o2", "Artist E", "Album W", "Pop"),
            track("o3", "Artist F", "Album V", "Pop"),
        ]
    }

    #[test]
    fn order_is_artist_then_album_then_genre_then_rest() {
        let tracks = library();
        let picked = pick_autoplay(&tracks, Some("cur"), &[], 5, 7);
        assert_eq!(picked.len(), 5);
        let first: Vec<&str> = picked[0..2].iter().map(|s| s.as_str()).collect();
        assert!(first.contains(&"a1") && first.contains(&"a2"), "{first:?}");
        assert_eq!(picked[2], "b1", "same album must come next");
        let next: Vec<&str> = picked[3..5].iter().map(|s| s.as_str()).collect();
        assert!(next.contains(&"g1") && next.contains(&"g2"), "{next:?}");
    }

    #[test]
    fn rest_of_library_fills_up_without_the_last_track() {
        let tracks = library();
        let picked = pick_autoplay(&tracks, Some("cur"), &[], BATCH, 42);
        assert_eq!(picked.len(), tracks.len() - 1);
        assert!(!picked.contains(&"cur".to_string()));
        let mut unique = picked.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), picked.len());
        let first: Vec<&str> = picked[0..2].iter().map(|s| s.as_str()).collect();
        assert!(first.contains(&"a1") && first.contains(&"a2"), "{first:?}");
        assert_eq!(picked[2], "b1");
    }

    #[test]
    fn recent_tracks_are_not_repeated_while_others_exist() {
        let mut tracks = library();
        for i in 0..30 {
            tracks.push(track(
                &format!("x{i}"),
                "Artist X",
                "Album N",
                "Pop",
            ));
        }
        let recent: Vec<String> = tracks
            .iter()
            .filter(|t| t.id != "cur" && t.artist != "Artist X")
            .map(|t| t.id.clone())
            .collect();
        assert!(recent.len() < RECENT_LIMIT);
        let picked = pick_autoplay(&tracks, Some("cur"), &recent, 30, 5);
        for id in &picked {
            assert!(!recent.contains(id), "recent track repeated: {id}");
            assert_ne!(id, "cur");
        }
        assert_eq!(picked.len(), 30);
        assert!(picked.iter().all(|id| id.starts_with('x')));
    }

    #[test]
    fn only_last_twenty_count_as_recent() {
        let tracks = library();
        let mut recent: Vec<String> = vec!["a1".to_string()];
        recent.extend((0..20).map(|i| format!("missing-{i}")));
        let picked = pick_autoplay(&tracks, Some("cur"), &recent, 1, 3);
        assert_eq!(picked.len(), 1);
        assert!(picked[0] == "a1" || picked[0] == "a2", "{picked:?}");
    }

    #[test]
    fn small_library_falls_back_to_other_tracks() {
        let tracks = vec![
            track("cur", "Artist A", "Album X", "Rock"),
            track("only", "Artist A", "Album X", "Rock"),
        ];
        let recent = vec!["cur".to_string(), "only".to_string()];
        let picked = pick_autoplay(&tracks, Some("cur"), &recent, 5, 1);
        assert_eq!(picked, vec!["only".to_string()]);
    }

    #[test]
    fn no_last_track_and_empty_inputs() {
        let tracks = library();
        let picked = pick_autoplay(&tracks, None, &[], 3, 11);
        assert_eq!(picked.len(), 3);
        assert!(pick_autoplay(&tracks, None, &[], 0, 11).is_empty());
        assert!(pick_autoplay(&[], Some("cur"), &[], 5, 11).is_empty());
    }
}
