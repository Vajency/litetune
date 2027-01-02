//! Playback control: resolving local and online ids and driving the queue.
use super::*;

impl LiteTuneApp {
    /// Track info for a queue id: a local track or an online search result.
    pub(super) fn track_info(&self, id: &str) -> Option<Track> {
        self.lib
            .track_by_id(id)
            .cloned()
            .or_else(|| self.online.get(id).map(|o| o.as_track()))
    }

    pub(super) fn play_id(&mut self, id: &str) {
        if litetune_core::is_online_id(id) && !self.online_retrying {
            self.online_retry_left = 3;
        }
        if litetune_core::is_online_id(id) {
            self.start_online_playback(id);
            return;
        }
        if let Some(track) = self.lib.track_by_id(id) {
            let path = track.path.clone();
            let duration = track.duration_ms;
            self.cancel_online();
            self.audio.load(id.to_string(), path, duration);
            self.seeking = None;
            self.recent_played.push(id.to_string());
            let extra = self.recent_played.len().saturating_sub(RECENT_LIMIT);
            if extra > 0 {
                self.recent_played.drain(..extra);
            }
        }
    }

    pub(super) fn play_list(&mut self, ids: Vec<String>, start: usize) {
        if ids.is_empty() || start >= ids.len() {
            return;
        }
        let shuffle = self.queue.shuffle();
        self.queue.set_items(ids, Some(start), shuffle);
        if let Some(id) = self.queue.current_id().map(|s| s.to_string()) {
            self.play_id(&id);
        }
    }

    pub(super) fn toggle_pause(&mut self) {
        if self.online_pending.is_some() {
            return;
        }
        let status = self.audio.status();
        if status.track_id.is_some() {
            self.audio.toggle_pause();
        } else if let Some(id) = self.queue.current_id().map(|s| s.to_string()) {
            self.play_id(&id);
        } else if let Some(first) = self.view_ids.first().cloned() {
            self.play_list(self.view_ids.clone(), 0);
            let _ = first;
        }
    }

    pub(super) fn next_track(&mut self) {
        if let Some(id) = self.queue.advance(false) {
            self.play_id(&id);
        }
    }

    pub(super) fn prev_track(&mut self) {
        if let Some(id) = self.queue.previous() {
            self.play_id(&id);
        }
    }

    pub(super) fn stop_playback(&mut self) {
        self.cancel_online();
        self.audio.stop();
    }
}
