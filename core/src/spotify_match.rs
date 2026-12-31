//! Fuzzy matching of imported Spotify rows to local tracks.
//! Pure string compares: no network and no heavy work.

use crate::model::Track;
use crate::spotify::{normalize, normalize_title, ImportRow, MatchOutcome};
use std::collections::{HashMap, HashSet};
// ---------- fuzzy matching ----------

fn levenshtein(a: &[char], b: &[char]) -> usize {
    if a.is_empty() {
        return b.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Similarity of two normalized strings, from 0.0 to 1.0.
pub fn similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let max_len = ac.len().max(bc.len());
    if max_len == 0 {
        return 1.0;
    }
    let dist = levenshtein(&ac, &bc);
    1.0 - (dist as f32 / max_len as f32)
}

fn tokens(s: &str) -> impl Iterator<Item = &str> {
    s.split(' ').filter(|t| t.len() >= 2)
}

/// Artist similarity: best of full-string similarity and token containment,
/// so "Artist A, Artist B" still matches a local "Artist A".
fn artist_similarity(a: &str, b: &str) -> f32 {
    let sim = similarity(a, b);
    let a_tokens: HashSet<&str> = tokens(a).collect();
    let b_tokens: HashSet<&str> = tokens(b).collect();
    let min_len = a_tokens.len().min(b_tokens.len());
    if min_len == 0 {
        return sim;
    }
    let shared = a_tokens.intersection(&b_tokens).count() as f32;
    sim.max(shared / min_len as f32)
}

fn is_good_match(title_sim: f32, artist_sim: f32) -> bool {
    (title_sim >= 0.82 && artist_sim >= 0.5) || (title_sim >= 0.65 && artist_sim >= 0.85)
}

struct IndexedTrack<'a> {
    title: String,
    artist: String,
    track: &'a Track,
}

/// Match import rows to local tracks by fuzzy title and artist.
pub fn match_rows(rows: &[ImportRow], tracks: &[Track]) -> MatchOutcome {
    let mut exact: HashMap<(String, String), usize> = HashMap::new();
    let mut token_index: HashMap<String, Vec<usize>> = HashMap::new();
    let mut indexed: Vec<IndexedTrack> = Vec::with_capacity(tracks.len());

    for (i, t) in tracks.iter().enumerate() {
        let title = normalize_title(&t.title);
        let artist = normalize(&t.artist);
        exact.entry((title.clone(), artist.clone())).or_insert(i);
        let mut seen: HashSet<&str> = HashSet::new();
        for tok in tokens(&title).chain(tokens(&artist)) {
            if seen.insert(tok) {
                token_index.entry(tok.to_string()).or_default().push(i);
            }
        }
        indexed.push(IndexedTrack {
            title,
            artist,
            track: t,
        });
    }

    let mut matched_ids: Vec<String> = Vec::new();
    let mut matched_set: HashSet<usize> = HashSet::new();
    let mut missing: Vec<ImportRow> = Vec::new();
    let mut missing_seen: HashSet<String> = HashSet::new();

    for row in rows {
        let title = normalize_title(&row.title);
        let artist = normalize(&row.artist);

        let mut best: Option<(f32, usize)> = None;
        if let Some(&i) = exact.get(&(title.clone(), artist.clone())) {
            best = Some((1.0, i));
        } else {
            let mut candidates: HashSet<usize> = HashSet::new();
            for tok in tokens(&title).chain(tokens(&artist)) {
                if let Some(list) = token_index.get(tok) {
                    candidates.extend(list.iter().copied());
                }
            }
            for i in candidates {
                let cand = &indexed[i];
                let title_sim = similarity(&title, &cand.title);
                if title_sim < 0.6 {
                    continue;
                }
                let artist_sim = artist_similarity(&artist, &cand.artist);
                if !is_good_match(title_sim, artist_sim) {
                    continue;
                }
                let score = title_sim * 0.65 + artist_sim * 0.35;
                if best.map(|(s, _)| score > s).unwrap_or(true) {
                    best = Some((score, i));
                }
            }
        }

        match best {
            Some((_, i)) => {
                if matched_set.insert(i) {
                    matched_ids.push(indexed[i].track.id.clone());
                }
            }
            None => {
                let key = format!("{}\u{1}{}", title, artist);
                if missing_seen.insert(key) {
                    missing.push(row.clone());
                }
            }
        }
    }

    MatchOutcome {
        matched_ids,
        missing,
    }
}

/// Plain text of a missing list, one line per row. Used by "Copy list".
pub fn missing_to_text(rows: &[ImportRow]) -> String {
    let mut out = String::new();
    for r in rows {
        if r.album.is_empty() {
            out.push_str(&format!("{} - {}\n", r.artist, r.title));
        } else {
            out.push_str(&format!("{} - {} ({})\n", r.artist, r.title, r.album));
        }
    }
    out
}
