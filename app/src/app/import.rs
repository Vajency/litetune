//! Spotify import: build playlists from an export file.
use super::*;
use litetune_core::{match_rows, parse_import};

impl LiteTuneApp {
    /// Read a Spotify export file (Exportify CSV or data request JSON) and
    /// build playlists from the rows that match local tracks.
    pub(super) fn import_from_spotify(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Choose a Spotify export file")
            .add_filter("Spotify export (CSV, JSON)", &["csv", "json"])
            .pick_file()
        else {
            return;
        };
        let lists = match parse_import(&path) {
            Ok(lists) => lists,
            Err(err) => {
                self.flash(err);
                return;
            }
        };
        let mut matched_total = 0usize;
        let mut missing_total = 0usize;
        let mut last_playlist: Option<String> = None;
        let mut imported = 0usize;
        for list in lists {
            if list.rows.is_empty() {
                continue;
            }
            let outcome = match_rows(&list.rows, &self.lib.tracks);
            let pid = self.lib.create_playlist(&list.name);
            for id in &outcome.matched_ids {
                self.lib.add_to_playlist(&pid, id);
            }
            matched_total += outcome.matched_ids.len();
            missing_total += outcome.missing.len();
            self.import_missing.extend(outcome.missing);
            last_playlist = Some(pid);
            imported += 1;
        }
        if imported == 0 {
            self.flash("The file has no tracks to import.");
            return;
        }
        let mut seen = std::collections::HashSet::new();
        self.import_missing.retain(|r| {
            seen.insert((
                r.title.to_lowercase(),
                r.artist.to_lowercase(),
                r.album.to_lowercase(),
            ))
        });
        self.tab = Tab::Playlists;
        self.selected_playlist = last_playlist;
        self.renaming = None;
        self.view_dirty = true;
        self.save();
        self.flash(format!(
            "Spotify import: {matched_total} tracks added, {missing_total} not found."
        ));
    }
}
