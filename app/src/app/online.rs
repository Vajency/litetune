//! Online playback: direct YouTube stream only, no downloads.
use super::*;
use crate::online::{open_direct_stream, short};

impl LiteTuneApp {
    /// Forget the pending online track. The worker thread finishes on its own
    /// and its result is ignored.
    pub(super) fn cancel_online(&mut self) {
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
        self.audio.stop();
        self.online_pending = Some(id.to_string());
        self.flash("Starting...");
        let (tx, rx) = mpsc::channel();
        self.online_rx = Some(rx);
        let id_owned = id.to_string();
        let video_id = track.video_id.clone();
        let cookies = self.browser_cookies.clone();
        thread::spawn(move || {
            let result = play_online(&id_owned, &video_id, cookies);
            let _ = tx.send(result);
        });
    }

    /// The direct stream could not be decoded. No fallback: show the error.
    pub(super) fn fallback_after_stream_error(&mut self, id: &str) {
        if !litetune_core::is_online_id(id) {
            return;
        }
        self.audio.stop();
        self.set_online_error(
            "YouTube did not return audio for this track.",
            "The audio stream could not be decoded.",
        );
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
                        if let Some(ms) = self.seeking.take() {
                            self.audio.seek(ms);
                        }
                        self.flash("Playing from YouTube.");
                    }
                    OnlineResult::Failed { id, title, detail }
                        if self.online_pending.as_deref() == Some(id.as_str()) =>
                    {
                        self.online_pending = None;
                        self.set_online_error(title, detail);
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

/// Worker: ask YouTube for a direct audio stream.
fn play_online(id: &str, video_id: &str, cookies: Option<String>) -> OnlineResult {
    match open_direct_stream(video_id, cookies.as_deref()) {
        Ok(direct) => OnlineResult::Stream {
            id: id.to_string(),
            stream: direct.stream,
            duration_ms: direct.duration_ms,
        },
        Err(detail) => {
            let lower = detail.to_lowercase();
            let title = if lower.contains("not a bot") || lower.contains("sign in") {
                "YouTube asked for a sign-in check and did not return audio."
            } else {
                "YouTube did not return audio for this track."
            };
            OnlineResult::Failed {
                id: id.to_string(),
                title: title.to_string(),
                detail,
            }
        }
    }
}
