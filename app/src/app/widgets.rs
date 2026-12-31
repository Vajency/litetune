//! Theme, media keys and small painted widgets.
use super::*;

// ---------- free helpers ----------

pub(super) fn setup_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(12, 12, 14);
    visuals.faint_bg_color = PANEL_HI;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = Color32::from_rgb(38, 92, 68);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(48, 48, 56));
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(44, 44, 52);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(44, 44, 52);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(58, 58, 68);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(58, 58, 68);
    visuals.widgets.active.bg_fill = Color32::from_rgb(70, 70, 82);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(70, 70, 82);
    for w in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(4);
    }

    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(9.0, 4.0);
        style.spacing.interact_size.y = 26.0;
        style.spacing.scroll.bar_width = 8.0;
        style.text_styles.insert(
            egui::TextStyle::Body,
            FontId::proportional(13.0),
        );
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(11.0));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, FontId::proportional(18.0));
    });
}

pub(super) fn setup_hotkeys() -> (Option<GlobalHotKeyManager>, Vec<(u32, HotkeyAction)>) {
    let manager = match GlobalHotKeyManager::new() {
        Ok(m) => m,
        Err(_) => return (None, Vec::new()),
    };
    let mut ids = Vec::new();
    let wanted = [
        (Code::MediaPlayPause, HotkeyAction::PlayPause),
        (Code::MediaTrackNext, HotkeyAction::Next),
        (Code::MediaTrackPrevious, HotkeyAction::Prev),
        (Code::MediaStop, HotkeyAction::Stop),
    ];
    for (code, action) in wanted {
        let hotkey = HotKey::new(None, code);
        if manager.register(hotkey).is_ok() {
            ids.push((hotkey.id(), action));
        }
    }
    (Some(manager), ids)
}

pub(super) fn sort_tracks(tracks: &mut [&Track], key: SortKey, asc: bool) {
    let lower = |s: &str| s.to_lowercase();
    tracks.sort_by(|a, b| {
        let ord = match key {
            SortKey::Title => lower(&a.title)
                .cmp(&lower(&b.title))
                .then_with(|| lower(&a.artist).cmp(&lower(&b.artist))),
            SortKey::Artist => lower(&a.artist)
                .cmp(&lower(&b.artist))
                .then_with(|| lower(&a.album).cmp(&lower(&b.album)))
                .then_with(|| {
                    a.track_no
                        .unwrap_or(u32::MAX)
                        .cmp(&b.track_no.unwrap_or(u32::MAX))
                }),
            SortKey::Album => lower(&a.album)
                .cmp(&lower(&b.album))
                .then_with(|| {
                    a.track_no
                        .unwrap_or(u32::MAX)
                        .cmp(&b.track_no.unwrap_or(u32::MAX))
                })
                .then_with(|| lower(&a.title).cmp(&lower(&b.title))),
            SortKey::Duration => a.duration_ms.cmp(&b.duration_ms),
        };
        if asc {
            ord
        } else {
            ord.reverse()
        }
    });
}

/// One clickable track row. Returns the requested action (from a click or the
/// right-click menu); the caller applies it after the list loop.
pub(super) fn track_row(
    ui: &mut egui::Ui,
    row: usize,
    track: &Track,
    current_id: Option<&str>,
    playlists: &[litetune_core::Playlist],
    playlist_ctx: Option<&str>,
) -> Option<RowAction> {
    let avail = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, ROW_H - 2.0), Sense::click());
    let is_current = current_id == Some(track.id.as_str());

    let bg = if is_current {
        ROW_PLAYING
    } else if resp.hovered() {
        PANEL_HI
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    if is_current {
        let bar = egui::Rect::from_min_size(rect.min + Vec2::new(0.0, 4.0), Vec2::new(3.0, rect.height() - 8.0));
        painter.rect_filled(bar, CornerRadius::same(1), ACCENT);
    }

    let y = rect.center().y;
    let left = rect.left();
    let right = rect.right();
    let show_extra = avail > 420.0;
    let artist_x = left + avail * 0.44;
    let album_x = left + avail * 0.66;
    let title_max = if show_extra { avail * 0.42 - 44.0 } else { avail - 100.0 };

    painter.text(
        egui::pos2(left + 26.0, y),
        Align2::RIGHT_CENTER,
        format!("{}", row + 1),
        FontId::proportional(11.0),
        if is_current { ACCENT } else { MUTED },
    );
    painter.text(
        egui::pos2(left + 36.0, y),
        Align2::LEFT_CENTER,
        truncate(&track.title, title_max, 13.0),
        FontId::proportional(13.0),
        if is_current { ACCENT } else { TEXT },
    );
    if show_extra {
        painter.text(
            egui::pos2(artist_x, y),
            Align2::LEFT_CENTER,
            truncate(&track.artist, avail * 0.21, 12.0),
            FontId::proportional(12.0),
            MUTED,
        );
        painter.text(
            egui::pos2(album_x, y),
            Align2::LEFT_CENTER,
            truncate(&track.album, avail * 0.24, 12.0),
            FontId::proportional(12.0),
            MUTED,
        );
    }
    painter.text(
        egui::pos2(right - 8.0, y),
        Align2::RIGHT_CENTER,
        format_time(track.duration_ms),
        FontId::proportional(12.0),
        MUTED,
    );

    let mut action: Option<RowAction> = None;
    if resp.clicked() {
        action = Some(RowAction::Play);
    } else if resp.secondary_clicked() {
        action = None;
    }

    resp.context_menu(|ui| {
        ui.set_min_width(170.0);
        if ui.button("Play").clicked() {
            action = Some(RowAction::Play);
            ui.close();
        }
        if ui.button("Play next").clicked() {
            action = Some(RowAction::PlayNext);
            ui.close();
        }
        if ui.button("Add to queue").clicked() {
            action = Some(RowAction::AddToQueue);
            ui.close();
        }
        ui.separator();
        ui.menu_button("Add to playlist", |ui| {
            for p in playlists {
                if ui.button(&p.name).clicked() {
                    action = Some(RowAction::AddToPlaylist(p.id.clone()));
                    ui.close();
                }
            }
            if !playlists.is_empty() {
                ui.separator();
            }
            if ui.button("New playlist").clicked() {
                action = Some(RowAction::NewPlaylist);
                ui.close();
            }
        });
        if let Some(pid) = playlist_ctx {
            ui.separator();
            if ui.button("Remove from playlist").clicked() {
                action = Some(RowAction::RemoveFromPlaylist(pid.to_string()));
                ui.close();
            }
        }
    });

    action
}

pub(super) fn group_row(ui: &mut egui::Ui, title: &str, subtitle: &str) -> egui::Response {
    let avail = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, ROW_H), Sense::click());
    let bg = if resp.hovered() {
        PANEL_HI
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    painter.text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        truncate(title, avail * 0.45, 13.0),
        FontId::proportional(13.0),
        TEXT,
    );
    painter.text(
        egui::pos2(rect.left() + avail * 0.5, rect.center().y),
        Align2::LEFT_CENTER,
        truncate(subtitle, avail * 0.45, 12.0),
        FontId::proportional(12.0),
        MUTED,
    );
    resp
}

/// Rough text width estimate for truncation with the default proportional font.
pub(super) fn truncate(text: &str, max_width: f32, font_size: f32) -> String {
    let approx_char = font_size * 0.56;
    let max_chars = (max_width / approx_char).max(4.0) as usize;
    let count = text.chars().count();
    if count <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
