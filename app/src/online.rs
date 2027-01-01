//! Online helpers: direct YouTube Music calls over HTTP, plus yt-dlp as the
//! fallback downloader and search fallback.
use crate::stream::HttpStream;
use litetune_core::{
    cache_dir, cached_audio, parse_music_search_json, parse_player_json, parse_search_json,
    prune_cache,
    search_body, OnlineTrack, MAX_CACHE_BYTES, PLAYER_CLIENTS, WEB_REMIX_UA,
    YT_MUSIC_SEARCH_API, YT_PLAYER_API,
};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const YT_DLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases";

/// Shared handle so the UI can kill a running yt-dlp process.
#[derive(Clone, Default)]
pub struct ChildSlot(Arc<Mutex<Option<Child>>>);

impl ChildSlot {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn kill(&self) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

/// Result of the background work for one online track.
pub enum OnlineResult {
    /// Direct stream is open and ready to decode.
    Stream {
        id: String,
        stream: HttpStream,
        duration_ms: u64,
    },
    /// yt-dlp downloaded the audio to the cache folder.
    Ready { id: String, path: PathBuf },
    /// Both paths failed. `title` is one plain line; `detail` holds the full
    /// reasons, including the full yt-dlp stderr text.
    Failed {
        id: String,
        title: String,
        detail: String,
    },
}

/// A failed yt-dlp run: a short line plus the full stderr text.
#[derive(Clone, Debug, Default)]
pub struct CmdFail {
    pub summary: String,
    pub detail: String,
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

fn last_line(text: &str) -> String {
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn cap_text(text: &str, max_chars: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push_str("\n...");
    out
}

fn post_json(
    url: &str,
    user_agent: &str,
    headers: &[(&str, &str)],
    body: &str,
    timeout: Duration,
) -> Result<String, String> {
    // minreq keeps header name case. YouTube answers HTTP 403 to lowercase
    // header names (for example on googlevideo), so that matters here.
    let mut req = minreq::post(url)
        .with_header("Content-Type", "application/json")
        .with_header("User-Agent", user_agent)
        .with_header("Accept", "application/json")
        .with_body(body.as_bytes().to_vec())
        .with_timeout(timeout.as_secs().max(1));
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
pub fn music_search(query: &str) -> Result<Vec<OnlineTrack>, String> {
    let text = post_json(
        YT_MUSIC_SEARCH_API,
        WEB_REMIX_UA,
        &[],
        &search_body(query),
        Duration::from_secs(12),
    )?;
    parse_music_search_json(&text)
}

/// Result of the direct InnerTube player call.
pub struct DirectStream {
    pub stream: HttpStream,
    pub duration_ms: u64,
}

/// Ask YouTube for a direct audio URL and open it. Tries each player client in
/// `PLAYER_CLIENTS` until one returns a plain audio URL that answers with data.
/// Returns the combined reasons when every client fails.
pub fn open_direct_stream(video_id: &str) -> Result<DirectStream, String> {
    let mut reasons: Vec<String> = Vec::new();
    for client in PLAYER_CLIENTS {
        let body = client.player_body(video_id, None);
        let headers = [
            ("X-YouTube-Client-Name", client.number),
            ("X-YouTube-Client-Version", client.client_version),
        ];
        let text = match post_json(
            YT_PLAYER_API,
            client.user_agent,
            &headers,
            &body,
            Duration::from_secs(12),
        ) {
            Ok(text) => text,
            Err(err) => {
                reasons.push(format!("{client_name}: {err}", client_name = client.key));
                continue;
            }
        };
        let audio = match parse_player_json(&text) {
            Ok(audio) => audio,
            Err(reason) => {
                reasons.push(format!("{client_name}: {reason}", client_name = client.key));
                continue;
            }
        };
        let total = if audio.content_length > 0 {
            Some(audio.content_length)
        } else {
            None
        };
        match HttpStream::open(&audio.url, client.user_agent, total) {
            Ok(stream) => {
                return Ok(DirectStream {
                    stream,
                    duration_ms: audio.duration_ms,
                });
            }
            Err(err) => {
                reasons.push(format!("{client_name}: {err}", client_name = client.key));
            }
        }
    }
    Err(format!(
        "Direct YouTube audio failed. {}",
        reasons.join("; ")
    ))
}

/// Run a command and return its stdout. Kills it after `timeout` or when
/// `slot.kill()` is called. The child process is stored in `slot` while it runs.
/// On failure the full stderr text is kept in `CmdFail::detail`.
pub fn run_command(mut cmd: Command, timeout: Duration, slot: &ChildSlot) -> Result<String, CmdFail> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window flashes up.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| CmdFail {
        summary: short(&format!("Could not start yt-dlp: {e}")),
        detail: String::new(),
    })?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    if let Ok(mut g) = slot.0.lock() {
        *g = Some(child);
    }
    let out_reader = thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut o) = stdout {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let err_reader = thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut e) = stderr {
            let _ = e.read_to_string(&mut s);
        }
        s
    });

    let started = Instant::now();
    let mut timed_out = false;
    let mut cancelled = false;
    let mut spawn_error: Option<String> = None;
    let status = loop {
        {
            let Ok(mut g) = slot.0.lock() else {
                spawn_error = Some("yt-dlp state is locked.".to_string());
                break None;
            };
            match g.as_mut() {
                None => {
                    cancelled = true;
                    break None;
                }
                Some(c) => match c.try_wait() {
                    Ok(Some(st)) => {
                        *g = None;
                        break Some(st);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        *g = None;
                        spawn_error = Some(format!("yt-dlp failed: {e}"));
                        break None;
                    }
                },
            }
        }
        if started.elapsed() > timeout {
            slot.kill();
            timed_out = true;
            break None;
        }
        thread::sleep(Duration::from_millis(40));
    };
    // The child has exited or was killed, so both pipes close and these join.
    let out = out_reader.join().unwrap_or_default();
    let err = err_reader.join().unwrap_or_default();
    let detail = cap_text(&err, 8000);
    if cancelled {
        return Err(CmdFail {
            summary: "Cancelled.".to_string(),
            detail: String::new(),
        });
    }
    if let Some(message) = spawn_error {
        return Err(CmdFail {
            summary: short(&message),
            detail,
        });
    }
    if timed_out {
        return Err(CmdFail {
            summary: short(&format!("yt-dlp took too long and was stopped after {} s.", timeout.as_secs())),
            detail,
        });
    }
    if status.map(|s| s.success()).unwrap_or(false) {
        Ok(out)
    } else {
        let last = last_line(&err);
        Err(CmdFail {
            summary: if last.is_empty() {
                "yt-dlp failed.".to_string()
            } else {
                short(&format!("yt-dlp: {last}"))
            },
            detail: if detail.is_empty() {
                last
            } else {
                detail
            },
        })
    }
}

/// Search YouTube with yt-dlp. Used when the direct YouTube Music search fails.
pub fn search(yt_dlp: &Path, query: &str, slot: &ChildSlot) -> Result<Vec<OnlineTrack>, CmdFail> {
    let mut cmd = Command::new(yt_dlp);
    cmd.arg("-J")
        .arg("--flat-playlist")
        .arg("--no-warnings")
        .arg("--socket-timeout")
        .arg("15")
        .arg(format!("ytsearch20:{query}"));
    let out = run_command(cmd, Duration::from_secs(25), slot)?;
    parse_search_json(&out).map_err(|msg| CmdFail {
        summary: msg,
        detail: String::new(),
    })
}

/// Download the best audio only for a video into the cache folder.
/// This is the fallback when direct streaming fails.
pub fn download(
    yt_dlp: &Path,
    video_id: &str,
    url: &str,
    slot: &ChildSlot,
) -> Result<PathBuf, CmdFail> {
    let dir = cache_dir();
    std::fs::create_dir_all(&dir).map_err(|e| CmdFail {
        summary: short(&format!("Cannot make the cache folder: {e}")),
        detail: String::new(),
    })?;
    let mut cmd = Command::new(yt_dlp);
    let out_tpl = dir.join(format!("{video_id}.%(ext)s"));
    cmd.arg("-f")
        .arg("bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio")
        // Clients that give direct audio without a JS runtime. Unknown client
        // names are ignored by yt-dlp, so this is safe on older versions too.
        .arg("--extractor-args")
        .arg("youtube:player_client=visionos,android_vr,ios")
        .arg("--no-playlist")
        .arg("--no-progress")
        .arg("--socket-timeout")
        .arg("15")
        .arg("-o")
        .arg(&out_tpl)
        .arg(url);
    run_command(cmd, Duration::from_secs(120), slot)?;
    let Some(path) = cached_audio(&dir, video_id) else {
        return Err(CmdFail {
            summary: "yt-dlp finished but no audio file was found.".to_string(),
            detail: String::new(),
        });
    };
    prune_cache(&dir, MAX_CACHE_BYTES);
    if path.is_file() {
        Ok(path)
    } else {
        Err(CmdFail {
            summary: "The audio file was removed from the cache.".to_string(),
            detail: String::new(),
        })
    }
}
