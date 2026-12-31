//! Playlist management view.
use super::*;
use litetune_core::missing_to_text;

impl LiteTuneApp {
    pub(super) fn playlists_view(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_size();
        let mut new_clicked = false;
        let mut select: Option<String> = None;
        let mut import_clicked = false;
        let mut open_missing = false;
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(220.0, avail.y),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_playlist_name)
                                .hint_text("New playlist")
                                .desired_width(130.0),
                        );
                        if ui.button("Create").clicked() {
                            new_clicked = true;
                        }
                    });
                    ui.add_space(4.0);
                    if ui
                        .button("Import from Spotify")
                        .on_hover_text(
                            "Pick an Exportify CSV file or a Spotify data request JSON file. No login and no internet needed.",
                        )
                        .clicked()
                    {
                        import_clicked = true;
                    }
                    if !self.import_missing.is_empty()
                        && ui
                            .button(format!(
                                "Missing from Spotify import ({})",
                                self.import_missing.len()
                            ))
                            .clicked()
                    {
                        open_missing = true;
                    }
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .id_salt("playlists_list")
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            for p in &self.lib.playlists {
                                let selected =
                                    self.selected_playlist.as_deref() == Some(p.id.as_str());
                                let resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("{}  ({})", p.name, p.tracks.len()))
                                            .color(if selected { ACCENT } else { TEXT })
                                            .size(13.0),
                                    )
                                    .truncate()
                                    .sense(Sense::click()),
                                );
                                if resp.clicked() {
                                    select = Some(p.id.clone());
                                }
                            }
                        });
                },
            );
            ui.separator();
            ui.vertical(|ui| {
                let Some(pid) = self.selected_playlist.clone() else {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Select a playlist, or create one on the left.")
                            .color(MUTED),
                    );
                    return;
                };
                let Some(pl) = self.lib.playlist(&pid).cloned() else {
                    return;
                };

                let mut delete = false;
                let mut start_rename = false;
                let mut play_all = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&pl.name).strong().size(16.0).color(TEXT));
                    ui.label(
                        RichText::new(format!("{} tracks", pl.tracks.len()))
                            .color(MUTED)
                            .size(12.0),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Delete").clicked() {
                            delete = true;
                        }
                        if ui.button("Rename").clicked() {
                            start_rename = true;
                        }
                        if ui.button("Play all").clicked() {
                            play_all = true;
                        }
                    });
                });

                if let Some((rid, text)) = &mut self.renaming {
                    if *rid == pid {
                        ui.add_space(4.0);
                        let mut save_name = false;
                        let mut cancel = false;
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(text)
                                    .desired_width(200.0)
                                    .hint_text("Playlist name"),
                            );
                            if ui.button("Save").clicked() {
                                save_name = true;
                            }
                            if ui.button("Cancel").clicked() {
                                cancel = true;
                            }
                        });
                        if save_name {
                            let new_name = text.clone();
                            self.lib.rename_playlist(&pid, &new_name);
                            self.renaming = None;
                            self.save();
                            self.view_dirty = true;
                        } else if cancel {
                            self.renaming = None;
                        }
                    }
                }

                ui.add_space(6.0);
                if self.view_ids.is_empty() {
                    ui.label(
                        RichText::new(
                            "This playlist is empty. Right-click a track and choose \"Add to playlist\".",
                        )
                        .color(MUTED),
                    );
                } else {
                    self.track_list(ui, Some(&pid));
                }

                if delete {
                    self.lib.delete_playlist(&pid);
                    self.selected_playlist = None;
                    self.renaming = None;
                    self.save();
                    self.view_dirty = true;
                } else if start_rename {
                    self.renaming = Some((pid.clone(), pl.name.clone()));
                } else if play_all {
                    self.play_list(self.view_ids.clone(), 0);
                }
            });
        });

        if new_clicked {
            let name = self.new_playlist_name.clone();
            let id = self.lib.create_playlist(&name);
            self.new_playlist_name.clear();
            self.selected_playlist = Some(id);
            self.save();
            self.view_dirty = true;
        }
        if let Some(pid) = select {
            self.selected_playlist = Some(pid);
            self.renaming = None;
            self.view_dirty = true;
        }
        if open_missing {
            self.show_missing = true;
        }
        if import_clicked {
            self.import_from_spotify();
        }
        if self.show_missing {
            self.missing_window(ui);
        }
    }

    /// Window with the tracks that a Spotify import could not find locally.
    fn missing_window(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut open = true;
        let mut copy = false;
        let mut clear = false;
        let count = self.import_missing.len();
        egui::Window::new("Missing from Spotify import")
            .open(&mut open)
            .resizable(true)
            .collapsible(false)
            .default_size([440.0, 340.0])
            .show(&ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{count} imported rows did not match a track in your library."
                    ))
                    .color(MUTED)
                    .size(12.0),
                );
                ui.horizontal(|ui| {
                    if ui.button("Copy list").clicked() {
                        copy = true;
                    }
                    if ui.button("Clear list").clicked() {
                        clear = true;
                    }
                });
                ui.separator();
                if count == 0 {
                    ui.label(RichText::new("The list is empty.").color(MUTED));
                    return;
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        for row in &self.import_missing {
                            let line = if row.album.is_empty() {
                                format!("{} - {}", row.artist, row.title)
                            } else {
                                format!("{} - {} ({})", row.artist, row.title, row.album)
                            };
                            ui.add(egui::Label::new(RichText::new(line).size(12.5).color(TEXT)));
                        }
                    });
            });
        if copy {
            ctx.copy_text(missing_to_text(&self.import_missing));
            self.flash("Missing list copied to the clipboard.");
        }
        if clear {
            self.import_missing.clear();
        }
        if !open {
            self.show_missing = false;
        }
    }
}
