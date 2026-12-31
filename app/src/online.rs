//! yt-dlp process helpers: run a command with a timeout, kill it on demand,
//! search YouTube and download audio to the cache folder.
use litetune_core::{cache_dir, cached_audio, parse_search_json, prune_cache, OnlineTrack, MAX_CACHE_BYTES};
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

pub enum OnlineResult {
    Ready { id: String, path: PathBuf },
    Failed { id: String, msg: String },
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
    let line = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    short(line)
}

/// Run a command and return its stdout. Kills it after `timeout` or when
/// `slot.kill()` is called. The child process is stored in `slot` while it runs.
pub fn run_command(mut cmd: Command, timeout: Duration, slot: &ChildSlot) -> Result<String, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window flashes up.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| short(&format!("Could not start yt-dlp: {e}")))?;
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
    let status = loop {
        {
            let Ok(mut g) = slot.0.lock() else {
                return Err("yt-dlp state is locked.".to_string());
            };
            match g.as_mut() {
                None => return Err("Cancelled.".to_string()),
                Some(c) => match c.try_wait() {
                    Ok(Some(st)) => {
                        *g = None;
                        break st;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        *g = None;
                        return Err(short(&format!("yt-dlp failed: {e}")));
                    }
                },
            }
        }
        if started.elapsed() > timeout {
            slot.kill();
            return Err("yt-dlp took too long and was stopped.".to_string());
        }
        thread::sleep(Duration::from_millis(40));
    };
    let out = out_reader.join().unwrap_or_default();
    let err = err_reader.join().unwrap_or_default();
    if status.success() {
        Ok(out)
    } else {
        let last = last_line(&err);
        Err(if last.is_empty() {
            "yt-dlp failed.".to_string()
        } else {
            format!("yt-dlp: {last}")
        })
    }
}

/// Search YouTube for 20 tracks. Fast: no video is opened, only the list page.
pub fn search(yt_dlp: &Path, query: &str, slot: &ChildSlot) -> Result<Vec<OnlineTrack>, String> {
    let mut cmd = Command::new(yt_dlp);
    cmd.arg("-J")
        .arg("--flat-playlist")
        .arg("--no-warnings")
        .arg("--socket-timeout")
        .arg("15")
        .arg(format!("ytsearch20:{query}"));
    let out = run_command(cmd, Duration::from_secs(25), slot)?;
    parse_search_json(&out)
}

/// Download the best audio only for a video into the cache folder.
pub fn download(yt_dlp: &Path, video_id: &str, url: &str, slot: &ChildSlot) -> Result<PathBuf, String> {
    let dir = cache_dir();
    std::fs::create_dir_all(&dir).map_err(|e| short(&format!("Cannot make the cache folder: {e}")))?;
    let mut cmd = Command::new(yt_dlp);
    let out_tpl = dir.join(format!("{video_id}.%(ext)s"));
    cmd.arg("-f")
        .arg("bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio")
        .arg("--no-playlist")
        .arg("--no-warnings")
        .arg("--no-progress")
        .arg("--socket-timeout")
        .arg("15")
        .arg("-o")
        .arg(&out_tpl)
        .arg(url);
    run_command(cmd, Duration::from_secs(120), slot)?;
    let Some(path) = cached_audio(&dir, video_id) else {
        return Err("yt-dlp finished but no audio file was found.".to_string());
    };
    prune_cache(&dir, MAX_CACHE_BYTES);
    if path.is_file() {
        Ok(path)
    } else {
        Err("The audio file was removed from the cache.".to_string())
    }
}
