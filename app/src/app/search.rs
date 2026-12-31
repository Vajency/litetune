//! Online search view: find songs on YouTube with yt-dlp and queue them.
use super::*;
use super::widgets::truncate;
use crate::online::search as run_search;

impl LiteTuneApp {
    pub(super) fn start_search(&mut self) {
        let query = self.search_query.trim().to_string();
        if query.is_empty() {
            self.flash("Type a song or artist to search for.");
            return;
        }
        let Some(yt) = self.yt_dlp.clone() else {
            self.flash("yt-dlp was not found. See the Search tab.");
            return;
        };
        self.search_slot.kill();
        self.searching = true;
        self.search_error = None;
        self.search_results.clear();
        let slot = self.search_slot.clone();
        let (tx, rx) = mpsc::channel();
        self.search_rx = Some(rx);
        thread::spawn(move || {
            let res = run_search(&yt, &query, &slot);
            let _ = tx.send(res);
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
                    self.search_error = None;
                }
                Err(msg) => {
                    if msg != "Cancelled." {
                        self.search_error = Some(msg);
                    }
                }
            }
        } else if disconnected {
            self.search_rx = None;
            self.searching = false;
        }
    }

    pub(super) fn search_view(&mut self, ui: &mut egui::Ui) {
        // yt-dlp status and settings.
        ui.horizontal(|ui| {
            match &self.yt_dlp {
                Some(p) => {
                    ui.label(
                        RichText::new(format!("yt-dlp: {}", p.display()))
                            .color(MUTED)
                            .size(12.0),
                    );
                }
                None => {
                    ui.label(RichText::new("yt-dlp was not found.").color(TEXT).size(13.0));
                }
            }
            if ui.button("yt-dlp settings").clicked() {
                self.show_ytdlp_settings = !self.show_ytdlp_settings;
            }
        });
        if self.show_ytdlp_settings {
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Path to yt-dlp.exe. Leave it empty to look next to litetune.exe and on PATH.",
                )
                .color(MUTED)
                .size(12.0),
            );
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.ytdlp_path_edit)
                        .desired_width(360.0)
                        .hint_text("C:\\Tools\\yt-dlp.exe"),
                );
                if ui.button("Browse").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .set_title("Choose yt-dlp.exe")
                        .pick_file()
                    {
                        self.ytdlp_path_edit = p.display().to_string();
                    }
                }
                if ui.button("Save").clicked() {
                    self.lib.yt_dlp_path = self.ytdlp_path_edit.trim().to_string();
                    self.save();
                    self.refresh_ytdlp();
                    if self.yt_dlp.is_none() {
                        self.flash("yt-dlp was not found at that path.");
                    } else {
                        self.flash("yt-dlp path saved.");
                    }
                }
            });
            ui.add_space(4.0);
            ui.separator();
        }

        if self.yt_dlp.is_none() {
            ui.add_space(10.0);
            ui.label(
                RichText::new("Online search needs yt-dlp. It is a free tool that downloads audio from YouTube.")
                    .color(TEXT)
                    .size(13.0),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("1. Download yt-dlp.exe from the releases page:")
                    .color(MUTED)
                    .size(13.0),
            );
            ui.label(RichText::new(format!("   {YT_DLP_URL}")).color(ACCENT).size(13.0));
            ui.label(
                RichText::new("2. Put yt-dlp.exe next to litetune.exe, or set its path in yt-dlp settings.")
                    .color(MUTED)
                    .size(13.0),
            );
            ui.label(RichText::new("3. Click \"Check again\".").color(MUTED).size(13.0));
            ui.add_space(8.0);
            if ui.button("Check again").clicked() {
                self.refresh_ytdlp();
                if self.yt_dlp.is_none() {
                    self.flash("yt-dlp was still not found.");
                }
            }
            return;
        }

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
        });
        if go {
            self.start_search();
        }

        if let Some(err) = self.search_error.clone() {
            ui.add_space(4.0);
            ui.label(
                RichText::new(err)
                    .color(Color32::from_rgb(230, 140, 120))
                    .size(13.0),
            );
        }
        if self.search_results.is_empty() {
            if !self.searching && self.search_error.is_none() {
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
                RichText::new("Double-click a row to play. Online search is unofficial and needs an internet connection.")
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
