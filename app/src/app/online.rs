//! Online playback: direct YouTube stream first, then yt-dlp as fallback.
use super::*;
use crate::online::{download, open_direct_stream, short, ChildSlot};
use std::path::Path;

impl LiteTuneApp {
    /// Look for yt-dlp again: setting, then next to the exe, then on PATH.
    pub(super) fn refresh_ytdlp(&mut self) {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let path_env = std::env::var_os("PATH");
        self.yt_dlp = find_yt_dlp(&self.lib.yt_dlp_path, exe_dir.as_deref(), path_env.as_deref());
    }

    /// Stop any running download and forget the pending online track.
    pub(super) fn cancel_online(&mut self) {
        self.online_slot.kill();
        self.online_pending = None;
        self.online_rx = None;
    }

    /// Show an online error in the Search tab until the user clicks it away.
    pub(super) fn set_online_error(&mut self, title: impl Into<String>, detail: impl Into<String>) {
        let title = title.into();
        self.flash(short(&title));
        self.online_error = Some((title, detail.into()));
    }

    pub(super) fn start_online_playback(&mut self, id: &str) {
        self.cancel_online();
        self.seeking = None;
        self.online_error = None;
        let Some(track) = self.online.get(id).cloned() else {
            self.set_online_error("That online track is no longer known. Search again.", "");
            return;
        };
        let dir = litetune_core::cache_dir();
        if let Some(path) = litetune_core::cached_audio(&dir, &track.video_id) {
            self.audio.load(id.to_string(), path, track.duration_ms);
            return;
        }
        self.audio.stop();
        self.online_pending = Some(id.to_string());
        self.flash("Connecting to YouTube...");
        let slot = self.online_slot.clone();
        let (tx, rx) = mpsc::channel();
        self.online_rx = Some(rx);
        let id_owned = id.to_string();
        let video_id = track.video_id.clone();
        let url = track.url.clone();
        let yt = self.yt_dlp.clone();
        thread::spawn(move || {
            let result = play_online(&id_owned, &video_id, &url, yt.as_deref(), &slot);
            let _ = tx.send(result);
        });
    }

    /// Direct stream could not be decoded (or stopped): try the yt-dlp download.
    pub(super) fn fallback_after_stream_error(&mut self, id: &str) {
        if !litetune_core::is_online_id(id) {
            return;
        }
        let Some(track) = self.online.get(id).cloned() else {
            return;
        };
        let Some(yt) = self.yt_dlp.clone() else {
            self.audio.stop();
            self.set_online_error(
                "YouTube did not return audio for this track.",
                "The stream could not be decoded, and yt-dlp is not set up as a fallback.",
            );
            return;
        };
        self.cancel_online();
        self.seeking = None;
        self.audio.stop();
        self.online_pending = Some(id.to_string());
        self.flash("Stream failed. Downloading with yt-dlp...");
        let slot = self.online_slot.clone();
        let (tx, rx) = mpsc::channel();
        self.online_rx = Some(rx);
        let id_owned = id.to_string();
        let video_id = track.video_id.clone();
        let url = track.url.clone();
        thread::spawn(move || {
            let result = download_fallback(
                &id_owned,
                &video_id,
                &url,
                &yt,
                &slot,
                "The direct stream could not be decoded.",
            );
            let _ = tx.send(result);
        });
    }

    pub(super) fn poll_online(&mut self) {
        let mut result = None;
        let mut disconnected = false;
        if let Some(rx) = &self.online_rx {
            match rx.try_recv() {
                Ok(r) => result = Some(r),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => disconnected = true,
            }
        }
        match result {
            Some(r) => {
                self.online_rx = None;
                match r {
                    OnlineResult::Stream {
                        id,
                        stream,
                        duration_ms,
                    } if self.online_pending.as_deref() == Some(id.as_str()) => {
                        self.online_pending = None;
                        let known = self.online.get(&id).map(|o| o.duration_ms).unwrap_or(0);
                        let duration = if duration_ms > 0 { duration_ms } else { known };
                        self.audio.load_stream(id, Box::new(stream), duration);
                        self.flash("Playing from YouTube.");
                    }
                    OnlineResult::Ready { id, path }
                        if self.online_pending.as_deref() == Some(id.as_str()) =>
                    {
                        self.online_pending = None;
                        let duration = self.online.get(&id).map(|o| o.duration_ms).unwrap_or(0);
                        self.audio.load(id, path, duration);
                        self.flash("Playing from YouTube.");
                    }
                    OnlineResult::Failed { id, title, detail }
                        if self.online_pending.as_deref() == Some(id.as_str()) =>
                    {
                        self.online_pending = None;
                        if title != "Cancelled." {
                            self.set_online_error(title, detail);
                        }
                    }
                    _ => {}
                }
            }
            None if disconnected => {
                self.online_rx = None;
                self.online_pending = None;
            }
            None => {}
        }
    }
}

/// Worker: open the direct stream, or fall back to a yt-dlp download.
fn play_online(
    id: &str,
    video_id: &str,
    url: &str,
    yt_dlp: Option<&Path>,
    slot: &ChildSlot,
) -> OnlineResult {
    match open_direct_stream(video_id) {
        Ok(direct) => OnlineResult::Stream {
            id: id.to_string(),
            stream: direct.stream,
            duration_ms: direct.duration_ms,
        },
        Err(direct_err) => match yt_dlp {
            Some(yt) => download_fallback(id, video_id, url, yt, slot, &direct_err),
            None => OnlineResult::Failed {
                id: id.to_string(),
                title: "YouTube did not return audio for this track.".to_string(),
                detail: format!(
                    "{direct_err}\n\nTo use yt-dlp as a fallback, set its path in the Search tab."
                ),
            },
        },
    }
}

fn download_fallback(
    id: &str,
    video_id: &str,
    url: &str,
    yt_dlp: &Path,
    slot: &ChildSlot,
    direct_err: &str,
) -> OnlineResult {
    match download(yt_dlp, video_id, url, slot) {
        Ok(path) => OnlineResult::Ready {
            id: id.to_string(),
            path,
        },
        Err(fail) => {
            if fail.summary == "Cancelled." {
                return OnlineResult::Failed {
                    id: id.to_string(),
                    title: "Cancelled.".to_string(),
                    detail: String::new(),
                };
            }
            let ytdlp_text = if fail.detail.trim().is_empty() {
                fail.summary.trim().to_string()
            } else {
                fail.detail.trim().to_string()
            };
            let detail = format!("{direct_err}\n\nFull yt-dlp error text:\n{ytdlp_text}");
            OnlineResult::Failed {
                id: id.to_string(),
                title: "YouTube did not return audio for this track.".to_string(),
                detail,
            }
        }
    }
}
