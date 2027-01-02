//! Autoplay: keep playing after the queue ends.
use super::*;

impl LiteTuneApp {
    pub(super) fn on_track_ended(&mut self, id: &str) {
        if self.queue.current_id() != Some(id) {
            return;
        }
        // Online track that ended well before its duration: retry once with a
        // fresh stream URL instead of skipping to the next track.
        if litetune_core::is_online_id(id) {
            let duration = self.track_info(id).map(|t| t.duration_ms).unwrap_or(0);
            let pos = self.audio.status().position_ms;
            if duration > 0 && pos + 10_000 < duration && self.online_retry_left > 0 {
                self.online_retry_left -= 1;
                self.online_retrying = true;
                self.play_id(id);
                self.online_retrying = false;
                if pos > 0 {
                    self.seeking = Some(pos);
                }
                return;
            }
        }
        if let Some(next) = self.queue.advance(true) {
            self.play_id(&next);
            return;
        }
        // Autoplay only follows local tracks.
        if self.lib.autoplay && !litetune_core::is_online_id(id) {
            self.autoplay_fill(id);
        }
    }

    /// Queue ran out with autoplay on: add fitting tracks and keep playing.
    fn autoplay_fill(&mut self, last_id: &str) {
        self.autoplay_seed = self
            .autoplay_seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let ids = pick_autoplay(
            &self.lib.tracks,
            Some(last_id),
            &self.recent_played,
            AUTOPLAY_BATCH,
            self.autoplay_seed ^ now,
        );
        if ids.is_empty() {
            return;
        }
        if let Some(next) = self.queue.extend(&ids) {
            self.play_id(&next);
        }
    }
}
