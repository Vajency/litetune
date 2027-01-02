//! Direct YouTube Music calls over HTTP: song search and audio streaming.
//! No external programs, no downloads to disk.
use crate::stream::HttpStream;
use litetune_core::{
    generate_cpn, parse_music_search_json, parse_player_json, search_body, OnlineTrack,
    PlayerClient, API_FORMAT_VERSION, PLAYER_CLIENTS, WEB_REMIX_UA, YT_MUSIC_SEARCH_API,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Timeout for one YouTube call. Clients are asked in parallel, so one slow
/// client never holds playback back.
const CALL_TIMEOUT_SECS: u64 = 3;
/// A round of all clients must answer within this time.
const ROUND_WAIT: Duration = Duration::from_millis(4200);
/// Try a second round with fresh visitor ids when YouTube answers with a
/// sign-in check. From some home IPs a retry with a new visitor id passes.
const ROUNDS: usize = 2;

/// Result of the background work for one online track.
pub enum OnlineResult {
    /// Direct stream is open and ready to decode.
    Stream {
        id: String,
        stream: HttpStream,
        duration_ms: u64,
    },
    /// Every client failed. `title` is one plain line; `detail` holds the
    /// reason from each client.
    Failed {
        id: String,
        title: String,
        detail: String,
    },
}

/// Result of the direct InnerTube player call.
pub struct DirectStream {
    pub stream: HttpStream,
    pub duration_ms: u64,
}

/// Shorten a message so one line fits in the app bar.
pub fn short(msg: &str) -> String {
    let one_line: String = msg.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() > 150 {
        let mut out: String = one_line.chars().take(147).collect();
        out.push_str("...");
        out
    } else {
        one_line
    }
}

fn post_json(
    url: &str,
    user_agent: &str,
    headers: &[(&str, &str)],
    body: &str,
    timeout_secs: u64,
) -> Result<String, String> {
    // minreq keeps header name case. YouTube answers HTTP 403 to lowercase
    // header names (for example on googlevideo), so that matters here.
    let mut req = minreq::post(url)
        .with_header("Content-Type", "application/json")
        .with_header("User-Agent", user_agent)
        .with_header("Accept", "application/json")
        .with_body(body.as_bytes().to_vec())
        .with_timeout(timeout_secs.max(1));
    for (name, value) in headers {
        req = req.with_header(*name, *value);
    }
    let resp = req
        .send()
        .map_err(|e| format!("Could not reach YouTube: {e}"))?;
    if resp.status_code != 200 {
        return Err(format!("YouTube answered HTTP {}.", resp.status_code));
    }
    resp.as_str()
        .map(|s| s.to_string())
        .map_err(|e| format!("Could not read YouTube's answer: {e}"))
}

/// Search YouTube Music for songs with the WEB_REMIX client. Songs only.
pub fn music_search(query: &str, cookies: Option<&str>) -> Result<Vec<OnlineTrack>, String> {
    let mut headers: Vec<(&str, &str)> = vec![
        ("X-Goog-Api-Format-Version", API_FORMAT_VERSION),
        ("Origin", "https://music.youtube.com"),
        ("Referer", "https://music.youtube.com/"),
    ];
    // Keep the cookie value alive for the request.
    let cookie_header;
    if let Some(c) = cookies.filter(|c| !c.trim().is_empty()) {
        cookie_header = c.to_string();
        headers.push(("Cookie", &cookie_header));
    }
    let text = post_json(
        YT_MUSIC_SEARCH_API,
        WEB_REMIX_UA,
        &headers,
        &search_body(query),
        12,
    )?;
    parse_music_search_json(&text)
}

/// One visitor id per client, kept for the session so the next track does not
/// need the extra visitor id call again.
fn visitor_cache() -> &'static Mutex<HashMap<&'static str, String>> {
    static CACHE: OnceLock<Mutex<HashMap<&'static str, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn fetch_visitor(
    client: &PlayerClient,
    cookies: Option<&str>,
) -> Result<String, String> {
    let mut headers: Vec<(&str, &str)> = vec![("X-Goog-Api-Format-Version", API_FORMAT_VERSION)];
    let cookie_header;
    if let Some(c) = cookies.filter(|c| !c.trim().is_empty()) {
        cookie_header = c.to_string();
        headers.push(("Cookie", &cookie_header));
    }
    let text = post_json(
        client.visitor_url(),
        client.user_agent,
        &headers,
        &client.visitor_body(),
        CALL_TIMEOUT_SECS,
    )?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| "YouTube sent a visitor id answer that is not JSON.".to_string())?;
    value
        .get("responseContext")
        .and_then(|r| r.get("visitorData"))
        .and_then(|v| v.as_str())
        .filter(|v| !v.trim().is_empty())
        .map(|s| s.to_string())
        .ok_or_else(|| "YouTube did not give a visitor id.".to_string())
}

fn visitor_for(
    client: &PlayerClient,
    fresh: bool,
    cookies: Option<&str>,
) -> Result<String, String> {
    if !fresh {
        if let Ok(map) = visitor_cache().lock() {
            if let Some(v) = map.get(client.key) {
                if !v.is_empty() {
                    return Ok(v.clone());
                }
            }
        }
    }
    let v = fetch_visitor(client, cookies)?;
    if let Ok(mut map) = visitor_cache().lock() {
        map.insert(client.key, v.clone());
    }
    Ok(v)
}

/// Ask one client for a direct audio URL and open it. Returns as soon as the
/// audio server sends the first byte.
fn try_client(
    client: &PlayerClient,
    video_id: &str,
    fresh_visitor: bool,
    stop: &AtomicBool,
    cookies: Option<&str>,
) -> Result<DirectStream, String> {
    if stop.load(Ordering::Relaxed) {
        return Err("skipped".to_string());
    }
    let visitor = visitor_for(client, fresh_visitor, cookies)?;
    if stop.load(Ordering::Relaxed) {
        return Err("skipped".to_string());
    }
    let cpn = generate_cpn();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let url = client.player_url(video_id, now_ms);
    let body = client.player_body(video_id, Some(&visitor), &cpn);
    let cookie_header;
    let mut headers: Vec<(&str, &str)> = vec![("X-Goog-Api-Format-Version", API_FORMAT_VERSION)];
    if let Some(c) = cookies.filter(|c| !c.trim().is_empty()) {
        cookie_header = c.to_string();
        headers.push(("Cookie", &cookie_header));
    }
    if !client.googleapis {
        headers.push(("X-Goog-Visitor-Id", &visitor));
        headers.push(("X-YouTube-Client-Name", client.number));
        headers.push(("X-YouTube-Client-Version", client.client_version));
        headers.push(("Origin", "https://www.youtube.com"));
        headers.push(("Referer", "https://www.youtube.com/"));
    }
    let text = post_json(
        &url,
        client.user_agent,
        &headers,
        &body,
        CALL_TIMEOUT_SECS,
    )?;
    let audio = parse_player_json(&text)?;
    if stop.load(Ordering::Relaxed) {
        return Err("skipped".to_string());
    }
    let total = if audio.content_length > 0 {
        Some(audio.content_length)
    } else {
        None
    };
    let video_id_owned = video_id.to_string();
    let cookies_owned = cookies.map(|c| c.to_string());
    let refresh = Arc::new(move || {
        let direct = open_direct_stream(&video_id_owned, cookies_owned.as_deref())?;
        let url = direct.stream.url().to_string();
        let total = direct.stream.total();
        Ok((url, total))
    });
    let stream = HttpStream::open(&audio.url, client.user_agent, total, cookies, Some(refresh))?;
    Ok(DirectStream {
        stream,
        duration_ms: audio.duration_ms,
    })
}

fn has_bot_check(reasons: &[String]) -> bool {
    reasons.iter().any(|r| {
        let text = r.to_lowercase();
        text.contains("not a bot") || text.contains("sign in")
    })
}

/// Ask all player clients at the same time and keep the first one that
/// returns audio. If every client gets a sign-in check, try one more round
/// with fresh visitor ids. Returns the combined reasons when all fail.
pub fn open_direct_stream(
    video_id: &str,
    cookies: Option<&str>,
) -> Result<DirectStream, String> {
    let mut last_reasons: Vec<String> = Vec::new();
    let cookies_owned = cookies.map(|c| c.to_string());
    for round in 0..ROUNDS {
        let fresh_visitor = round > 0;
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<(usize, Result<DirectStream, String>)>();
        for (idx, client) in PLAYER_CLIENTS.iter().enumerate() {
            let tx = tx.clone();
            let stop = Arc::clone(&stop);
            let client = *client;
            let video_id = video_id.to_string();
            let cookies = cookies_owned.clone();
            let _ = thread::Builder::new()
                .name(format!("yt-{}", client.key))
                .spawn(move || {
                    let result = try_client(
                        &client,
                        &video_id,
                        fresh_visitor,
                        &stop,
                        cookies.as_deref(),
                    );
                    let _ = tx.send((idx, result));
                });
        }
        drop(tx);

        let deadline = Instant::now() + ROUND_WAIT;
        let mut results: Vec<Option<Result<DirectStream, String>>> =
            (0..PLAYER_CLIENTS.len()).map(|_| None).collect();
        let mut received = 0usize;
        let mut winner: Option<DirectStream> = None;
        while received < PLAYER_CLIENTS.len() {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            match rx.recv_timeout(deadline - now) {
                Ok((idx, result)) => {
                    received += 1;
                    match result {
                        Ok(stream) => {
                            stop.store(true, Ordering::Relaxed);
                            winner = Some(stream);
                            break;
                        }
                        Err(err) => results[idx] = Some(Err(err)),
                    }
                }
                Err(_) => break,
            }
        }
        stop.store(true, Ordering::Relaxed);
        if let Some(stream) = winner {
            return Ok(stream);
        }

        let mut reasons = Vec::with_capacity(PLAYER_CLIENTS.len());
        for (idx, client) in PLAYER_CLIENTS.iter().enumerate() {
            let reason = match results[idx].take() {
                Some(Err(err)) if err != "skipped" => err,
                _ => "timed out".to_string(),
            };
            reasons.push(format!("{}: {reason}", client.key));
        }
        let bot_check = has_bot_check(&reasons);
        last_reasons = reasons;
        if !bot_check {
            break;
        }
    }
    Err(format!(
        "Direct YouTube audio failed. {}",
        last_reasons.join("; ")
    ))
}
