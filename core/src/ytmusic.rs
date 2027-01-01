//! Parsers for YouTube Music (InnerTube) search and player JSON responses.
//! Pure logic only: no network, no process spawn.

use crate::innertube::MAX_SONG_MS;
use crate::online::{OnlineTrack, ONLINE_PREFIX};
use serde_json::Value;

fn text_from_node(node: &Value) -> String {
    if let Some(runs) = node.get("runs").and_then(|r| r.as_array()) {
        return runs
            .iter()
            .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
            .collect::<String>();
    }
    node.get("simpleText")
        .and_then(|t| t.as_str())
        .or_else(|| node.get("text").and_then(|t| t.as_str()))
        .unwrap_or("")
        .to_string()
}

fn collect_music_shelves<'a>(value: &'a Value, out: &mut Vec<&'a Value>) {
    match value {
        Value::Object(map) => {
            if let Some(shelf) = map.get("musicShelfRenderer") {
                out.push(shelf);
            }
            for child in map.values() {
                collect_music_shelves(child, out);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect_music_shelves(child, out);
            }
        }
        _ => {}
    }
}

/// Text and watch video id of one flex column of a music list row.
fn flex_column(row: &Value, index: usize) -> (String, Option<String>) {
    let Some(column) = row
        .get("flexColumns")
        .and_then(|c| c.as_array())
        .and_then(|c| c.get(index))
    else {
        return (String::new(), None);
    };
    let Some(text) = column
        .get("musicResponsiveListItemFlexColumnRenderer")
        .and_then(|c| c.get("text"))
    else {
        return (String::new(), None);
    };
    let mut video_id = None;
    if let Some(runs) = text.get("runs").and_then(|r| r.as_array()) {
        for run in runs {
            if let Some(id) = run
                .get("navigationEndpoint")
                .and_then(|n| n.get("watchEndpoint"))
                .and_then(|w| w.get("videoId"))
                .and_then(|v| v.as_str())
                .filter(|id| !id.trim().is_empty())
            {
                video_id = Some(id.to_string());
                break;
            }
        }
    }
    (text_from_node(text), video_id)
}

fn row_video_id(row: &Value, from_title: Option<String>) -> Option<String> {
    if from_title.is_some() {
        return from_title;
    }
    let overlay = row
        .get("overlay")
        .and_then(|o| o.get("musicItemThumbnailOverlayRenderer"))
        .and_then(|o| o.get("content"))
        .and_then(|c| c.get("musicPlayButtonRenderer"))
        .and_then(|p| p.get("playNavigationEndpoint"))
        .and_then(|n| n.get("watchEndpoint"))
        .and_then(|w| w.get("videoId"))
        .and_then(|v| v.as_str());
    overlay
        .or_else(|| {
            row.get("navigationEndpoint")
                .and_then(|n| n.get("watchEndpoint"))
                .and_then(|w| w.get("videoId"))
                .and_then(|v| v.as_str())
        })
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
}

/// Parse `m:ss`, `h:mm:ss` or `mm:ss` into milliseconds.
pub fn parse_clock_ms(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() || !text.contains(':') {
        return None;
    }
    let mut total: u64 = 0;
    for (i, part) in text.split(':').enumerate() {
        if i > 2 {
            return None;
        }
        let n: u64 = part.trim().parse().ok()?;
        total = total * 60 + n;
    }
    Some(total * 1000)
}

/// Parse the JSON from a YouTube Music song search. Only songs are kept:
/// items without a watch video id and items longer than `MAX_SONG_MS` are skipped.
pub fn parse_music_search_json(text: &str) -> Result<Vec<OnlineTrack>, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|_| "YouTube Music returned data that is not JSON.".to_string())?;
    let mut shelves = Vec::new();
    collect_music_shelves(&value, &mut shelves);
    let mut out: Vec<OnlineTrack> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for shelf in shelves {
        let Some(items) = shelf.get("contents").and_then(|c| c.as_array()) else {
            continue;
        };
        for item in items {
            let Some(row) = item.get("musicResponsiveListItemRenderer") else {
                continue;
            };
            let (title, title_video_id) = flex_column(row, 0);
            let title = title.trim().to_string();
            if title.is_empty() {
                continue;
            }
            let Some(video_id) = row_video_id(row, title_video_id) else {
                continue;
            };
            let video_id = video_id.trim().to_string();
            if video_id.is_empty() || !seen.insert(video_id.clone()) {
                continue;
            }
            let (subtitle, _) = flex_column(row, 1);
            let parts: Vec<&str> = subtitle
                .split('\u{2022}')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            let artist = parts.first().copied().unwrap_or("Unknown").to_string();
            let mut duration_ms = 0;
            for part in parts.iter().rev() {
                if let Some(ms) = parse_clock_ms(part) {
                    duration_ms = ms;
                    break;
                }
            }
            if duration_ms > MAX_SONG_MS {
                continue;
            }
            out.push(OnlineTrack {
                id: format!("{ONLINE_PREFIX}{video_id}"),
                video_id: video_id.clone(),
                title,
                artist,
                duration_ms,
                url: format!("https://www.youtube.com/watch?v={video_id}"),
            });
            if out.len() >= 20 {
                break;
            }
        }
        if out.len() >= 20 {
            break;
        }
    }
    if out.is_empty() {
        return Err("YouTube Music returned no songs.".to_string());
    }
    Ok(out)
}

/// One audio-only stream with a plain URL, ready to play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioStream {
    pub url: String,
    pub mime: String,
    pub bitrate: u32,
    /// File size in bytes, 0 when YouTube did not say.
    pub content_length: u64,
    pub duration_ms: u64,
}

/// Parse the JSON from a `/youtubei/v1/player` call and pick the best audio-only
/// format with a plain URL. AAC (m4a) wins over Opus because seeking is most
/// reliable in m4a. Formats with only a `signatureCipher` are skipped: they
/// need JavaScript to decode.
pub fn parse_player_json(text: &str) -> Result<AudioStream, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|_| "YouTube player returned data that is not JSON.".to_string())?;
    let status = value
        .get("playabilityStatus")
        .and_then(|p| p.get("status"))
        .and_then(|s| s.as_str())
        .unwrap_or("");
    if status != "OK" {
        let reason = value
            .get("playabilityStatus")
            .and_then(|p| p.get("reason"))
            .and_then(|s| s.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("YouTube did not return audio for this track.");
        return Err(reason.to_string());
    }
    let formats = value
        .get("streamingData")
        .and_then(|s| s.get("adaptiveFormats"))
        .and_then(|f| f.as_array())
        .cloned()
        .unwrap_or_default();
    let mut best: Option<(u8, u32, AudioStream)> = None;
    for f in formats {
        let mime = f
            .get("mimeType")
            .and_then(|m| m.as_str())
            .unwrap_or("");
        if !mime.starts_with("audio/") {
            continue;
        }
        let Some(url) = f
            .get("url")
            .and_then(|u| u.as_str())
            .filter(|u| !u.is_empty())
        else {
            continue;
        };
        let bitrate = f
            .get("bitrate")
            .and_then(|b| b.as_u64())
            .unwrap_or(0)
            .min(u32::MAX as u64) as u32;
        let rank: u8 = if mime.starts_with("audio/mp4") { 1 } else { 0 };
        let content_length = f
            .get("contentLength")
            .and_then(|v| {
                v.as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .or_else(|| v.as_u64())
            })
            .unwrap_or(0);
        let duration_ms = f
            .get("approxDurationMs")
            .and_then(|v| {
                v.as_str()
                    .and_then(|s| s.parse::<f64>().ok())
                    .or_else(|| v.as_u64().map(|n| n as f64))
            })
            .map(|d| d as u64)
            .unwrap_or(0);
        let candidate = AudioStream {
            url: url.to_string(),
            mime: mime.to_string(),
            bitrate,
            content_length,
            duration_ms,
        };
        let better = match &best {
            Some((best_rank, best_bitrate, _)) => (rank, bitrate) > (*best_rank, *best_bitrate),
            None => true,
        };
        if better {
            best = Some((rank, bitrate, candidate));
        }
    }
    let mut audio = best
        .map(|(_, _, a)| a)
        .ok_or_else(|| "YouTube did not return audio for this track.".to_string())?;
    if audio.duration_ms == 0 {
        audio.duration_ms = value
            .get("videoDetails")
            .and_then(|v| v.get("lengthSeconds"))
            .and_then(|s| s.as_str())
            .and_then(|s| s.parse::<u64>().ok())
            .map(|s| s * 1000)
            .unwrap_or(0);
    }
    Ok(audio)
}
