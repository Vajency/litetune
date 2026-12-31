//! Online playback: find yt-dlp, download audio to the cache and feed it to the player.
use super::*;
use crate::online::{download, OnlineResult};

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

    pub(super) fn start_online_playback(&mut self, id: &str) {
        self.cancel_online();
        self.seeking = None;
        let Some(track) = self.online.get(id).cloned() else {
            self.flash("That online track is no longer known. Search again.");
            return;
        };
        let Some(yt) = self.yt_dlp.clone() else {
            self.flash("yt-dlp was not found. Set its path in the Search tab.");
            return;
        };
        let dir = litetune_core::cache_dir();
        if let Some(path) = litetune_core::cached_audio(&dir, &track.video_id) {
            self.audio.load(id.to_string(), path, track.duration_ms);
            return;
        }
        self.audio.stop();
        self.online_pending = Some(id.to_string());
        self.flash("Loading audio from YouTube...");
        let slot = self.online_slot.clone();
        let (tx, rx) = mpsc::channel();
        self.online_rx = Some(rx);
        let id_owned = id.to_string();
        let video_id = track.video_id.clone();
        let url = track.url.clone();
        thread::spawn(move || {
            let result = download(&yt, &video_id, &url, &slot);
            let _ = match result {
                Ok(path) => tx.send(OnlineResult::Ready { id: id_owned, path }),
                Err(msg) => tx.send(OnlineResult::Failed { id: id_owned, msg }),
            };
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
                    OnlineResult::Ready { id, path }
                        if self.online_pending.as_deref() == Some(id.as_str()) =>
                    {
                        self.online_pending = None;
                        let duration = self.online.get(&id).map(|o| o.duration_ms).unwrap_or(0);
                        self.audio.load(id, path, duration);
                        self.flash("Playing from YouTube.");
                    }
                    OnlineResult::Failed { id, msg }
                        if self.online_pending.as_deref() == Some(id.as_str()) =>
                    {
                        self.online_pending = None;
                        self.flash(msg);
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
