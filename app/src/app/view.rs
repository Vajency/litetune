//! Cached view list for the current tab, search and sort.
use super::*;

impl LiteTuneApp {
    pub(super) fn compute_view_key(&self) -> String {
        format!(
            "{:?}\u{1}{}\u{1}{:?}\u{1}{}\u{1}{:?}\u{1}{:?}\u{1}{:?}\u{1}{}",
            self.tab,
            self.search.to_lowercase(),
            self.sort,
            self.sort_asc,
            self.selected_album,
            self.selected_artist,
            self.selected_playlist,
            self.lib.tracks.len()
        )
    }

    pub(super) fn refresh_view_if_needed(&mut self) {
        let key = self.compute_view_key();
        if !self.view_dirty && key == self.view_key {
            return;
        }
        self.view_ids.clear();
        match self.tab {
            Tab::Tracks => {
                let mut tracks: Vec<&Track> = self
                    .lib
                    .tracks
                    .iter()
                    .filter(|t| matches_query(&[&t.title, &t.artist, &t.album], &self.search))
                    .collect();
                sort_tracks(&mut tracks, self.sort, self.sort_asc);
                self.view_ids = tracks.iter().map(|t| t.id.clone()).collect();
            }
            Tab::Albums => {
                if let Some((album, artist)) = self.selected_album.clone() {
                    self.view_ids = self
                        .lib
                        .album_tracks(&album, &artist)
                        .iter()
                        .map(|t| t.id.clone())
                        .collect();
                }
                self.albums_cache = self
                    .lib
                    .albums()
                    .into_iter()
                    .filter(|g| matches_query(&[&g.album, &g.artist], &self.search))
                    .collect();
            }
            Tab::Artists => {
                if let Some(artist) = self.selected_artist.clone() {
                    self.view_ids = self
                        .lib
                        .artist_tracks(&artist)
                        .iter()
                        .map(|t| t.id.clone())
                        .collect();
                }
                self.artists_cache = self
                    .lib
                    .artists()
                    .into_iter()
                    .filter(|g| matches_query(&[&g.artist], &self.search))
                    .collect();
            }
            Tab::Search => {}
            Tab::Playlists => {
                if let Some(pid) = self.selected_playlist.clone() {
                    self.view_ids = if self.lib.playlist(&pid).is_some() {
                        self.lib
                            .playlist_tracks(&pid)
                            .iter()
                            .map(|t| t.id.clone())
                            .collect()
                    } else {
                        self.selected_playlist = None;
                        Vec::new()
                    };
                }
            }
        }
        self.view_key = key;
        self.view_dirty = false;
    }
}
