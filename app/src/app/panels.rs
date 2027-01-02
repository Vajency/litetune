//! Queue side panel and now playing bar.
use super::*;

impl LiteTuneApp {
    pub(super) fn queue_panel(&mut self, ui: &mut egui::Ui) {
        let mut jump: Option<usize> = None;
        let mut remove: Option<usize> = None;
        let mut clear = false;
        let current_idx = self.queue.current_index();

        egui::Panel::right("queue_panel")
            .resizable(false)
            .exact_size(250.0)
            .frame(Frame::new().fill(PANEL).inner_margin(Margin::same(10)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Queue").strong().size(15.0).color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            clear = true;
                        }
                    });
                });
                ui.add_space(4.0);
                if self.queue.is_empty() {
                    ui.label(
                        RichText::new("The queue is empty. Play a track or use \"Add to queue\".")
                            .color(MUTED)
                            .size(12.0),
                    );
                    return;
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for (i, id) in self.queue.items().iter().enumerate() {
                            let title = self
                                .track_info(id)
                                .map(|t| t.title.clone())
                                .unwrap_or_else(|| "Missing track".to_string());
                            let is_current = current_idx == Some(i);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("x").clicked() {
                                    remove = Some(i);
                                }
                                let resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(title)
                                            .color(if is_current { ACCENT } else { TEXT })
                                            .size(13.0),
                                    )
                                    .truncate()
                                    .sense(Sense::click()),
                                );
                                if resp.clicked() {
                                    jump = Some(i);
                                }
                            });
                        }
                    });
            });

        if clear {
            self.audio.stop();
            self.queue.clear();
        } else if let Some(i) = remove {
            let was_current = self.queue.current_index() == Some(i);
            if was_current {
                self.audio.stop();
            }
            self.queue.remove(i);
            if was_current {
                if let Some(id) = self.queue.advance(false) {
                    self.play_id(&id);
                }
            }
        } else if let Some(i) = jump {
            if let Some(id) = self.queue.jump_to(i) {
                self.play_id(&id);
            }
        }
    }

    pub(super) fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let status = self.audio.status();
        let current_track = status.track_id.as_ref().and_then(|id| self.track_info(id));
        if let Some(track) = &current_track {
            self.ensure_cover(&ctx, &track.id);
        }

        let mut nav: Option<Nav> = None;
        let mut toggle_queue = false;

        egui::Panel::bottom("now_playing")
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(12, 8)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Album art
                    if let Some((_, tex)) = &self.cover {
                        ui.add(egui::Image::new((tex.id(), Vec2::new(56.0, 56.0))));
                    } else {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(56.0, 56.0), Sense::hover());
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(4), PANEL_HI);
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            "No art",
                            FontId::proportional(11.0),
                            MUTED,
                        );
                    }

                    // Track info
                    ui.allocate_ui_with_layout(
                        Vec2::new(215.0, 56.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.add_space(7.0);
                            match &current_track {
                                Some(t) => {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&t.title)
                                                .strong()
                                                .size(14.0)
                                                .color(TEXT),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!("{} - {}", t.artist, t.album))
                                                .size(12.0)
                                                .color(MUTED),
                                        )
                                        .truncate(),
                                    );
                                    if let Some((title, _)) = &self.online_error {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(title)
                                                    .size(11.0)
                                                    .color(Color32::from_rgb(230, 140, 120)),
                                            )
                                            .truncate(),
                                        );
                                    } else if let Some((msg, at)) = &self.message {
                                        if at.elapsed() < Duration::from_secs(8) {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(msg)
                                                        .size(11.0)
                                                        .color(MUTED),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    }
                                }
                                None => {
                                    ui.label(RichText::new("Nothing playing").color(MUTED));
                                    ui.label(
                                        RichText::new("Pick a track to start")
                                            .size(11.0)
                                            .color(MUTED),
                                    );
                                }
                            }
                        },
                    );

                    ui.separator();

                    // Controls + seek
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(self.queue.shuffle(), "Shuffle")
                                .clicked()
                            {
                                nav = Some(Nav::Shuffle);
                            }
                            if ui.button("Prev").clicked() {
                                nav = Some(Nav::Prev);
                            }
                            let play_label = if status.playing { "Pause" } else { "Play" };
                            if ui
                                .add(egui::Button::new(
                                    RichText::new(play_label).strong().color(Color32::BLACK),
                                ))
                                .clicked()
                            {
                                nav = Some(Nav::PlayPause);
                            }
                            if ui.button("Next").clicked() {
                                nav = Some(Nav::Next);
                            }
                            let repeat_label = match self.queue.repeat() {
                                Repeat::Off => "Repeat: Off",
                                Repeat::All => "Repeat: All",
                                Repeat::One => "Repeat: One",
                            };
                            if ui
                                .selectable_label(
                                    self.queue.repeat() != Repeat::Off,
                                    repeat_label,
                                )
                                .clicked()
                            {
                                nav = Some(Nav::Repeat);
                            }
                            if ui
                                .selectable_label(self.lib.autoplay, "Autoplay")
                                .on_hover_text(
                                    "Keep playing after the queue ends: same artist, then album, then genre, then the rest of the library.",
                                )
                                .clicked()
                            {
                                nav = Some(Nav::Autoplay);
                            }
                        });

                        let fallback_dur = current_track
                            .as_ref()
                            .map(|t| t.duration_ms)
                            .unwrap_or(0);
                        let dur_ms = if status.duration_ms > 0 {
                            status.duration_ms
                        } else {
                            fallback_dur
                        };
                        let shown_pos = self.seeking.unwrap_or(status.position_ms).min(dur_ms);
                        let mut pos_secs = shown_pos as f32 / 1000.0;
                        let dur_secs = (dur_ms as f32 / 1000.0).max(0.001);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format_time(shown_pos))
                                    .monospace()
                                    .size(11.0)
                                    .color(MUTED),
                            );
                            let slider_w = (ui.available_width() - 60.0).max(80.0);
                            ui.spacing_mut().slider_width = slider_w;
                            let resp = ui.add_enabled(
                                dur_ms > 0,
                                egui::Slider::new(&mut pos_secs, 0.0..=dur_secs)
                                    .show_value(false),
                            );
                            if resp.changed() || resp.dragged() {
                                self.seeking = Some((pos_secs * 1000.0) as u64);
                            }
                            if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                                let target = self
                                    .seeking
                                    .take()
                                    .unwrap_or((pos_secs * 1000.0) as u64);
                                self.audio.seek(target);
                            }
                            ui.label(
                                RichText::new(format_time(dur_ms))
                                    .monospace()
                                    .size(11.0)
                                    .color(MUTED),
                            );
                        });
                    });

                    // Volume + queue toggle
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .selectable_label(
                                self.show_queue,
                                format!("Queue ({})", self.queue.len()),
                            )
                            .clicked()
                        {
                            toggle_queue = true;
                        }
                        ui.add_space(6.0);
                        let mut vol = self.volume;
                        ui.spacing_mut().slider_width = 90.0;
                        let resp = ui.add(
                            egui::Slider::new(&mut vol, 0.0..=1.0)
                                .show_value(false)
                                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                        );
                        if resp.changed() {
                            self.volume = vol;
                            self.lib.volume = vol;
                            self.audio.set_volume(vol);
                        }
                        if resp.drag_stopped() || resp.lost_focus() {
                            self.save();
                        }
                        ui.label(RichText::new("Vol").color(MUTED).size(12.0));
                    });
                });
            });

        if toggle_queue {
            self.show_queue = !self.show_queue;
        }
        match nav {
            Some(Nav::PlayPause) => self.toggle_pause(),
            Some(Nav::Next) => self.next_track(),
            Some(Nav::Prev) => self.prev_track(),
            Some(Nav::Shuffle) => {
                let on = !self.queue.shuffle();
                self.queue.set_shuffle(on);
            }
            Some(Nav::Repeat) => {
                let next = match self.queue.repeat() {
                    Repeat::Off => Repeat::All,
                    Repeat::All => Repeat::One,
                    Repeat::One => Repeat::Off,
                };
                self.queue.set_repeat(next);
            }
            Some(Nav::Autoplay) => {
                self.lib.autoplay = !self.lib.autoplay;
                self.save();
            }
            None => {}
        }
    }
}
