//! Library, album, artist and queue views.
use super::*;
use super::widgets::{group_row, track_row};

impl LiteTuneApp {
    pub(super) fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top_bar")
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(12, 7)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("LiteTune").strong().size(18.0).color(ACCENT));
                    ui.add_space(6.0);
                    for tab in [Tab::Tracks, Tab::Albums, Tab::Artists, Tab::Playlists, Tab::Search] {
                        if ui.selectable_label(self.tab == tab, tab.label()).clicked() {
                            self.tab = tab;
                            self.view_dirty = true;
                        }
                    }
                    if self.scanning {
                        ui.spinner();
                        ui.label(RichText::new("Scanning...").color(MUTED).size(12.0));
                    }
                    if let Some((msg, at)) = &self.message {
                        if at.elapsed() < Duration::from_secs(5) {
                            ui.label(RichText::new(msg).color(MUTED).size(12.0));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Add folder").clicked() {
                            self.pick_folder();
                        }
                        if ui
                            .add_enabled(!self.scanning, egui::Button::new("Rescan"))
                            .clicked()
                        {
                            self.start_scan();
                        }
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search)
                                .desired_width(170.0)
                                .hint_text("Search"),
                        );
                        if resp.changed() {
                            self.view_dirty = true;
                        }
                    });
                });
            });
    }

    pub(super) fn central(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(10)))
            .show(ui, |ui| {
                if self.tab == Tab::Search {
                    self.search_view(ui);
                    return;
                }
                if self.lib.folders.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(80.0);
                        ui.label(RichText::new("No music folders yet").strong().size(20.0).color(TEXT));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Click \"Add folder\" and choose a folder with MP3, FLAC, WAV, OGG or M4A files.",
                            )
                            .color(MUTED)
                            .size(13.0),
                        );
                        ui.add_space(12.0);
                        if ui.button("Add folder").clicked() {
                            self.pick_folder();
                        }
                    });
                    return;
                }
                match self.tab {
                    Tab::Tracks => self.tracks_view(ui),
                    Tab::Albums => self.albums_view(ui),
                    Tab::Artists => self.artists_view(ui),
                    Tab::Playlists => self.playlists_view(ui),
                    Tab::Search => self.search_view(ui),
                }
            });
    }

    fn tracks_view(&mut self, ui: &mut egui::Ui) {
        if self.lib.tracks.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.label(RichText::new("No tracks found").strong().size(20.0).color(TEXT));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "LiteTune found no supported files in your folders. Supported: mp3, flac, wav, ogg, m4a.",
                    )
                    .color(MUTED)
                    .size(13.0),
                );
            });
            return;
        }
        self.track_list_toolbar(ui, None);
        if self.view_ids.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new("No tracks match your search.").color(MUTED));
            return;
        }
        self.track_list(ui, None);
    }

    fn track_list_toolbar(&mut self, ui: &mut egui::Ui, heading: Option<&str>) {
        ui.horizontal(|ui| {
            match heading {
                Some(h) => {
                    ui.heading(RichText::new(h).size(17.0).color(TEXT));
                }
                None => {
                    ui.label(
                        RichText::new(format!("{} tracks", self.view_ids.len()))
                            .color(MUTED)
                            .size(12.0),
                    );
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Play all").clicked() {
                    self.play_list(self.view_ids.clone(), 0);
                }
                let arrow = if self.sort_asc { "Asc" } else { "Desc" };
                if ui.button(arrow).clicked() {
                    self.sort_asc = !self.sort_asc;
                    self.view_dirty = true;
                }
                egui::ComboBox::from_id_salt("sort_box")
                    .selected_text(format!("Sort: {}", self.sort.label()))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for key in [
                            SortKey::Title,
                            SortKey::Artist,
                            SortKey::Album,
                            SortKey::Duration,
                        ] {
                            if ui
                                .selectable_label(self.sort == key, key.label())
                                .clicked()
                            {
                                self.sort = key;
                                self.view_dirty = true;
                            }
                        }
                    });
            });
        });
        ui.add_space(4.0);
        let avail = ui.available_width();
        let painter = ui.painter().clone();
        let rect = ui.allocate_exact_size(Vec2::new(avail, 20.0), Sense::hover()).0;
        painter.text(
            egui::pos2(rect.left() + 40.0, rect.center().y),
            Align2::LEFT_CENTER,
            "Title",
            FontId::proportional(11.0),
            MUTED,
        );
        if avail > 420.0 {
            painter.text(
                egui::pos2(rect.left() + avail * 0.44, rect.center().y),
                Align2::LEFT_CENTER,
                "Artist",
                FontId::proportional(11.0),
                MUTED,
            );
            painter.text(
                egui::pos2(rect.left() + avail * 0.66, rect.center().y),
                Align2::LEFT_CENTER,
                "Album",
                FontId::proportional(11.0),
                MUTED,
            );
        }
        painter.text(
            egui::pos2(rect.right() - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "Length",
            FontId::proportional(11.0),
            MUTED,
        );
    }

    pub(super) fn track_list(&mut self, ui: &mut egui::Ui, playlist_ctx: Option<&str>) {
        let current: Option<String> = self.queue.current_id().map(|s| s.to_string());
        let mut action: Option<(RowAction, usize)> = None;
        let total = self.view_ids.len();
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show_rows(ui, ROW_H, total, |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    if action.is_some() {
                        break;
                    }
                    let Some(track) = self.lib.track_by_id(&self.view_ids[i]) else {
                        continue;
                    };
                    if let Some(a) = track_row(
                        ui,
                        i,
                        track,
                        current.as_deref(),
                        &self.lib.playlists,
                        playlist_ctx,
                    ) {
                        action = Some((a, i));
                    }
                }
            });
        if let Some((a, i)) = action {
            self.apply_row_action(a, i);
        }
    }

    fn albums_view(&mut self, ui: &mut egui::Ui) {
        if let Some((album, artist)) = self.selected_album.clone() {
            ui.horizontal(|ui| {
                if ui.button("< Albums").clicked() {
                    self.selected_album = None;
                    self.view_dirty = true;
                }
                ui.label(RichText::new(&album).strong().size(16.0).color(TEXT));
                ui.label(RichText::new(&artist).color(MUTED).size(12.0));
            });
            ui.add_space(6.0);
            self.track_list_toolbar(ui, None);
            self.track_list(ui, None);
            return;
        }
        if self.albums_cache.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new("No albums to show.").color(MUTED));
            return;
        }
        ui.label(
            RichText::new(format!("{} albums", self.albums_cache.len()))
                .color(MUTED)
                .size(12.0),
        );
        ui.add_space(4.0);
        let mut open: Option<(String, String)> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for group in &self.albums_cache {
                    if group_row(
                        ui,
                        &group.album,
                        &format!("{}  -  {} tracks", group.artist, group.track_count),
                    )
                    .clicked()
                    {
                        open = Some((group.album.clone(), group.artist.clone()));
                    }
                }
            });
        if let Some(sel) = open {
            self.selected_album = Some(sel);
            self.view_dirty = true;
        }
    }

    fn artists_view(&mut self, ui: &mut egui::Ui) {
        if let Some(artist) = self.selected_artist.clone() {
            ui.horizontal(|ui| {
                if ui.button("< Artists").clicked() {
                    self.selected_artist = None;
                    self.view_dirty = true;
                }
                ui.label(RichText::new(&artist).strong().size(16.0).color(TEXT));
            });
            ui.add_space(6.0);
            self.track_list_toolbar(ui, None);
            self.track_list(ui, None);
            return;
        }
        if self.artists_cache.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new("No artists to show.").color(MUTED));
            return;
        }
        ui.label(
            RichText::new(format!("{} artists", self.artists_cache.len()))
                .color(MUTED)
                .size(12.0),
        );
        ui.add_space(4.0);
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for group in &self.artists_cache {
                    if group_row(
                        ui,
                        &group.artist,
                        &format!("{} tracks  -  {} albums", group.track_count, group.album_count),
                    )
                    .clicked()
                    {
                        open = Some(group.artist.clone());
                    }
                }
            });
        if let Some(artist) = open {
            self.selected_artist = Some(artist);
            self.view_dirty = true;
        }
    }
}
