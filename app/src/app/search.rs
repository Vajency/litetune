//! Online search view: find songs on YouTube Music, play them directly and
//! queue them.
use super::*;
use super::widgets::truncate;
use crate::online::music_search;

impl LiteTuneApp {
    pub(super) fn start_search(&mut self) {
        let query = self.search_query.trim().to_string();
        if query.is_empty() {
            self.flash("Type a song or artist to search for.");
            return;
        }
        self.searching = true;
        self.online_error = None;
        self.search_results.clear();
        let (tx, rx) = mpsc::channel();
        self.search_rx = Some(rx);
        let cookies = self.browser_cookies.clone();
        thread::spawn(move || {
            let result = match music_search(&query, cookies.as_deref()) {
                Ok(list) => Ok(list),
                Err(err) => Err(("Could not search YouTube Music.".to_string(), err)),
            };
            let _ = tx.send(result);
        });
    }

    pub(super) fn poll_search(&mut self) {
        let mut result = None;
        let mut disconnected = false;
        if let Some(rx) = &self.search_rx {
            match rx.try_recv() {
                Ok(r) => result = Some(r),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => disconnected = true,
            }
        }
        if let Some(res) = result {
            self.search_rx = None;
            self.searching = false;
            match res {
                Ok(list) => {
                    for t in &list {
                        self.online.insert(t.id.clone(), t.clone());
                    }
                    self.search_results = list;
                    self.online_error = None;
                }
                Err((title, detail)) => {
                    self.set_online_error(title, detail);
                }
            }
        } else if disconnected {
            self.search_rx = None;
            self.searching = false;
        }
    }

    pub(super) fn search_view(&mut self, ui: &mut egui::Ui) {
        // Search box.
        let mut go = false;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .desired_width(360.0)
                    .hint_text("Search YouTube Music"),
            );
            if ui.button("Search").clicked()
                || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                go = true;
            }
            if self.searching {
                ui.spinner();
                ui.label(RichText::new("Searching...").color(MUTED).size(12.0));
            }
            if self.online_pending.is_some() {
                ui.spinner();
                ui.label(RichText::new("Starting...").color(MUTED).size(12.0));
            }
        });
        if go {
            self.start_search();
        }

        // Optional: read YouTube cookies from installed browsers.
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let mut use_cookies = self.lib.youtube_use_browser_cookies;
            if ui
                .checkbox(&mut use_cookies, "use my browser's YouTube cookies")
                .changed()
            {
                self.lib.youtube_use_browser_cookies = use_cookies;
                if use_cookies {
                    match crate::cookies::read_youtube_cookies() {
                        Ok(c) => {
                            self.browser_cookies = Some(c);
                            self.flash("YouTube cookies loaded.");
                        }
                        Err(err) => {
                            self.browser_cookies = None;
                            self.lib.youtube_use_browser_cookies = false;
                            self.set_online_error("Could not read browser cookies.", err);
                        }
                    }
                } else {
                    self.browser_cookies = None;
                }
                self.save();
            }
            ui.label(
                RichText::new("only reads youtube.com cookies from Chrome, Edge, Firefox or Brave")
                    .color(MUTED)
                    .size(11.0),
            );
        });

        // Last error: stays until the user clicks it away or starts a new search.
        if let Some((title, detail)) = self.online_error.clone() {
            ui.add_space(6.0);
            let mut dismiss = false;
            Frame::new()
                .fill(PANEL)
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    let resp = ui.add(
                        egui::Label::new(
                            RichText::new(format!("{title}  (click to close)"))
                                .color(Color32::from_rgb(230, 140, 120))
                                .size(13.0),
                        )
                        .sense(Sense::click()),
                    );
                    if resp.clicked() {
                        dismiss = true;
                    }
                    if !detail.trim().is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Details:").color(MUTED).size(11.5));
                        egui::ScrollArea::vertical()
                            .id_salt("online_error_detail")
                            .max_height(150.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(detail.trim())
                                            .color(MUTED)
                                            .size(11.0)
                                            .monospace(),
                                    )
                                    .wrap(),
                                );
                            });
                        if ui.small_button("Close message").clicked() {
                            dismiss = true;
                        }
                    }
                });
            if dismiss {
                self.online_error = None;
            }
            ui.add_space(4.0);
        }

        if self.search_results.is_empty() {
            if !self.searching && self.online_error.is_none() {
                ui.add_space(20.0);
                ui.label(
                    RichText::new("Type a song or artist and press Search.").color(MUTED),
                );
            }
            return;
        }

        ui.add_space(6.0);
        let mut play_all = false;
        ui.horizontal(|ui| {
            if ui.button("Play all").clicked() {
                play_all = true;
            }
            ui.label(
                RichText::new("Double-click a row to play. Direct streaming from YouTube Music is unofficial and needs an internet connection.")
                    .color(MUTED)
                    .size(11.0),
            );
        });
        ui.add_space(4.0);

        let current = self.queue.current_id().map(|s| s.to_string());
        let pending = self.online_pending.clone();
        let total = self.search_results.len();
        let mut play: Option<usize> = None;
        let mut queue_add: Option<usize> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show_rows(ui, ROW_H, total, |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for i in range {
                    let t = &self.search_results[i];
                    let avail = ui.available_width();
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(avail, ROW_H - 2.0), Sense::click());
                    let is_current = current.as_deref() == Some(t.id.as_str());
                    let is_pending = pending.as_deref() == Some(t.id.as_str());
                    let bg = if is_current || is_pending {
                        ROW_PLAYING
                    } else if resp.hovered() {
                        PANEL_HI
                    } else {
                        Color32::TRANSPARENT
                    };
                    let painter = ui.painter();
                    painter.rect_filled(rect, CornerRadius::same(4), bg);
                    let y = rect.center().y;
                    let left = rect.left();
                    let right = rect.right();
                    let btn_w = 104.0;
                    let text_right = right - btn_w - 10.0;
                    let chan_x = left + avail * 0.50;
                    painter.text(
                        egui::pos2(left + 10.0, y),
                        Align2::LEFT_CENTER,
                        truncate(&t.title, (chan_x - left - 20.0).max(60.0), 13.0),
                        FontId::proportional(13.0),
                        if is_current || is_pending { ACCENT } else { TEXT },
                    );
                    painter.text(
                        egui::pos2(chan_x, y),
                        Align2::LEFT_CENTER,
                        truncate(&t.artist, (text_right - chan_x - 55.0).max(40.0), 12.0),
                        FontId::proportional(12.0),
                        MUTED,
                    );
                    painter.text(
                        egui::pos2(text_right - 6.0, y),
                        Align2::RIGHT_CENTER,
                        if t.duration_ms > 0 {
                            format_time(t.duration_ms)
                        } else {
                            "--:--".to_string()
                        },
                        FontId::proportional(12.0),
                        MUTED,
                    );
                    let btn_rect = egui::Rect::from_center_size(
                        egui::pos2(right - btn_w * 0.5 - 2.0, y),
                        Vec2::new(btn_w, 22.0),
                    );
                    let btn = ui.put(btn_rect, egui::Button::new(RichText::new("Add to queue").size(11.5)));
                    if btn.clicked() {
                        queue_add = Some(i);
                    }
                    if resp.double_clicked() {
                        play = Some(i);
                    }
                }
            });

        if play_all {
            let ids: Vec<String> = self.search_results.iter().map(|t| t.id.clone()).collect();
            self.play_list(ids, 0);
        } else if let Some(i) = play {
            let ids: Vec<String> = self.search_results.iter().map(|t| t.id.clone()).collect();
            self.play_list(ids, i);
        } else if let Some(i) = queue_add {
            if let Some(id) = self.search_results.get(i).map(|t| t.id.clone()) {
                let start = self.queue.append(&[id]);
                self.flash("Added to queue.");
                if let Some(start) = start {
                    self.play_id(&start);
                }
            }
        }
    }
}
