use crate::online::OnlineResult;
use crate::player::{Audio, Event};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense,
    Stroke, TextureHandle, TextureOptions, Vec2,
};
use global_hotkey::{
    hotkey::{Code, HotKey},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
use litetune_core::{
    format_time, load_library, matches_query, pick_autoplay, read_cover, save_library,
    scan_folders, AlbumGroup, ArtistGroup, ImportRow, Library, OnlineTrack, Queue, Repeat, Track,
    BATCH as AUTOPLAY_BATCH, RECENT_LIMIT,
};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

const BG: Color32 = Color32::from_rgb(17, 17, 19);
const PANEL: Color32 = Color32::from_rgb(26, 26, 30);
const PANEL_HI: Color32 = Color32::from_rgb(37, 37, 43);
const ROW_PLAYING: Color32 = Color32::from_rgb(31, 58, 46);
const TEXT: Color32 = Color32::from_rgb(232, 232, 236);
const MUTED: Color32 = Color32::from_rgb(146, 146, 158);
const ACCENT: Color32 = Color32::from_rgb(80, 200, 140);

const ROW_H: f32 = 28.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Tracks,
    Albums,
    Artists,
    Playlists,
    Search,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Tracks => "Tracks",
            Tab::Albums => "Albums",
            Tab::Artists => "Artists",
            Tab::Playlists => "Playlists",
            Tab::Search => "Search",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SortKey {
    Title,
    Artist,
    Album,
    Duration,
}

impl SortKey {
    fn label(self) -> &'static str {
        match self {
            SortKey::Title => "Title",
            SortKey::Artist => "Artist",
            SortKey::Album => "Album",
            SortKey::Duration => "Length",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HotkeyAction {
    PlayPause,
    Next,
    Prev,
    Stop,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Nav {
    PlayPause,
    Next,
    Prev,
    Shuffle,
    Repeat,
    Autoplay,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum RowAction {
    Play,
    PlayNext,
    AddToQueue,
    AddToPlaylist(String),
    NewPlaylist,
    RemoveFromPlaylist(String),
}

pub struct LiteTuneApp {
    lib: Library,
    queue: Queue,
    audio: Audio,
    volume: f32,

    tab: Tab,
    search: String,
    sort: SortKey,
    sort_asc: bool,

    selected_album: Option<(String, String)>,
    selected_artist: Option<String>,
    selected_playlist: Option<String>,
    new_playlist_name: String,
    renaming: Option<(String, String)>,

    // Cached list for the current view.
    view_ids: Vec<String>,
    view_key: String,
    view_dirty: bool,
    albums_cache: Vec<AlbumGroup>,
    artists_cache: Vec<ArtistGroup>,

    scanning: bool,
    scan_rx: Option<Receiver<Vec<Track>>>,

    cover: Option<(String, TextureHandle)>,
    cover_tried: Option<String>,

    seeking: Option<u64>,
    show_queue: bool,
    message: Option<(String, Instant)>,

    import_missing: Vec<ImportRow>,
    show_missing: bool,
    recent_played: Vec<String>,
    autoplay_seed: u64,

    // Online search and direct playback.
    browser_cookies: Option<String>,
    online: HashMap<String, OnlineTrack>,
    search_query: String,
    search_results: Vec<OnlineTrack>,
    searching: bool,
    /// Last online search or play error: one plain line plus full details.
    /// Stays in the Search tab until clicked away or until the next search/play
    /// starts.
    online_error: Option<(String, String)>,
    search_rx: Option<Receiver<Result<Vec<OnlineTrack>, (String, String)>>>,
    online_rx: Option<Receiver<OnlineResult>>,
    online_pending: Option<String>,
    /// Retries left for the online track now playing.
    online_retry_left: u8,
    /// True while a retry is being started, so play_id does not reset the counter.
    online_retrying: bool,

    _hotkeys: Option<GlobalHotKeyManager>,
    hotkey_ids: Vec<(u32, HotkeyAction)>,
}

mod autoplay;
mod import;
mod online;
mod panels;
mod playback;
mod playlists;
mod search;
mod ui;
mod view;
mod widgets;

use self::widgets::{setup_hotkeys, setup_theme, sort_tracks};

impl LiteTuneApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_theme(&cc.egui_ctx);
        let lib = load_library();
        let volume = if lib.volume.is_finite() {
            lib.volume.clamp(0.0, 1.0)
        } else {
            0.8
        };
        let audio = Audio::new(volume);
        let (hotkeys, hotkey_ids) = setup_hotkeys();
        let browser_cookies = if lib.youtube_use_browser_cookies {
            crate::cookies::read_youtube_cookies().ok()
        } else {
            None
        };
        let app = Self {
            lib,
            queue: Queue::new(),
            audio,
            volume,
            tab: Tab::Tracks,
            search: String::new(),
            sort: SortKey::Title,
            sort_asc: true,
            selected_album: None,
            selected_artist: None,
            selected_playlist: None,
            new_playlist_name: String::new(),
            renaming: None,
            view_ids: Vec::new(),
            view_key: String::new(),
            view_dirty: true,
            albums_cache: Vec::new(),
            artists_cache: Vec::new(),
            scanning: false,
            scan_rx: None,
            cover: None,
            cover_tried: None,
            seeking: None,
            show_queue: false,
            message: None,
            import_missing: Vec::new(),
            show_missing: false,
            recent_played: Vec::new(),
            autoplay_seed: 0x9E37_79B9_7F4A_7C15,
            browser_cookies: browser_cookies,
            online: HashMap::new(),
            search_query: String::new(),
            search_results: Vec::new(),
            searching: false,
            online_error: None,
            search_rx: None,
            online_rx: None,
            online_pending: None,
            online_retry_left: 3,
            online_retrying: false,
            _hotkeys: hotkeys,
            hotkey_ids,
        };
        app
    }

    fn flash(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), Instant::now()));
    }

    fn save(&mut self) {
        if save_library(&self.lib).is_err() {
            self.flash("Could not save library data.");
        }
    }

    // ---------- library / scanning ----------

    fn pick_folder(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Choose a music folder")
            .pick_folder()
        {
            if self.lib.add_folder(path) {
                self.save();
                self.start_scan();
            } else {
                self.flash("That folder is already in the library.");
            }
        }
    }

    fn start_scan(&mut self) {
        if self.lib.folders.is_empty() {
            self.flash("Add a music folder first.");
            return;
        }
        if self.scanning {
            return;
        }
        let folders = self.lib.folders.clone();
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        self.scanning = true;
        std::thread::spawn(move || {
            let tracks = scan_folders(&folders, &mut |_| {});
            let _ = tx.send(tracks);
        });
    }

    fn poll_scan(&mut self) {
        let mut result = None;
        let mut disconnected = false;
        if let Some(rx) = &self.scan_rx {
            match rx.try_recv() {
                Ok(tracks) => result = Some(tracks),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => disconnected = true,
            }
        }
        if let Some(tracks) = result {
            self.scan_rx = None;
            self.scanning = false;
            let count = tracks.len();
            self.lib.set_tracks(tracks);
            self.view_dirty = true;
            self.save();
            self.flash(format!("Library updated: {count} tracks."));
        } else if disconnected {
            self.scan_rx = None;
            self.scanning = false;
        }
    }

    fn poll_audio_events(&mut self) {
        loop {
            match self.audio.events().try_recv() {
                Ok(Event::Ended(id)) => self.on_track_ended(&id),
                Ok(Event::Error(msg)) => self.flash(msg),
                Ok(Event::StreamFailed(id)) => {
                    if litetune_core::is_online_id(&id) && self.online_retry_left > 0 {
                        self.online_retry_left -= 1;
                        let pos = self.audio.status().position_ms;
                        self.online_retrying = true;
                        self.play_id(&id);
                        self.online_retrying = false;
                        if pos > 0 {
                            self.seeking = Some(pos);
                        }
                    } else {
                        self.fallback_after_stream_error(&id);
                    }
                }
                Err(_) => break,
            }
        }
    }

    fn poll_hotkeys(&mut self) {
        let mut actions = Vec::new();
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state() != HotKeyState::Pressed {
                continue;
            }
            if let Some((_, action)) = self.hotkey_ids.iter().find(|(id, _)| *id == event.id()) {
                actions.push(*action);
            }
        }
        for action in actions {
            match action {
                HotkeyAction::PlayPause => self.toggle_pause(),
                HotkeyAction::Next => self.next_track(),
                HotkeyAction::Prev => self.prev_track(),
                HotkeyAction::Stop => self.stop_playback(),
            }
        }
    }

    fn apply_row_action(&mut self, action: RowAction, index: usize) {
        let Some(id) = self.view_ids.get(index).cloned() else {
            return;
        };
        match action {
            RowAction::Play => {
                let list = self.view_ids.clone();
                self.play_list(list, index);
            }
            RowAction::PlayNext => {
                if let Some(start) = self.queue.play_next(&id) {
                    self.play_id(&start);
                }
                self.flash("Added to queue (play next).");
            }
            RowAction::AddToQueue => {
                if let Some(start) = self.queue.append(&[id.clone()]) {
                    self.play_id(&start);
                }
                self.flash("Added to queue.");
            }
            RowAction::AddToPlaylist(pid) => {
                if self.lib.add_to_playlist(&pid, &id) {
                    self.save();
                    self.view_dirty = true;
                    self.flash("Added to playlist.");
                } else {
                    self.flash("Track is already in that playlist.");
                }
            }
            RowAction::NewPlaylist => {
                let pid = self.lib.create_playlist("New Playlist");
                self.lib.add_to_playlist(&pid, &id);
                self.selected_playlist = Some(pid.clone());
                self.renaming = Some((pid, "New Playlist".to_string()));
                self.save();
                self.view_dirty = true;
            }
            RowAction::RemoveFromPlaylist(pid) => {
                self.lib.remove_from_playlist(&pid, index);
                self.save();
                self.view_dirty = true;
            }
        }
    }

    fn ensure_cover(&mut self, ctx: &egui::Context, id: &str) {
        if self.cover.as_ref().map(|(i, _)| i == id).unwrap_or(false)
            || self.cover_tried.as_deref() == Some(id)
        {
            return;
        }
        self.cover_tried = Some(id.to_string());
        self.cover = None;
        let Some(track) = self.lib.track_by_id(id) else {
            return;
        };
        let Some(bytes) = read_cover(&track.path) else {
            return;
        };
        let Ok(img) = image::load_from_memory(&bytes) else {
            return;
        };
        let thumb = img.thumbnail(256, 256).to_rgba8();
        let size = [thumb.width() as usize, thumb.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, thumb.as_raw());
        let texture = ctx.load_texture(format!("cover-{id}"), color, TextureOptions::LINEAR);
        self.cover = Some((id.to_string(), texture));
    }
}

impl eframe::App for LiteTuneApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_hotkeys();
        self.poll_audio_events();
        self.poll_scan();
        self.poll_search();
        self.poll_online();
        self.refresh_view_if_needed();

        // Keyboard shortcuts when no text field has focus.
        if !ctx.egui_wants_keyboard_input() {
            let (space, next, prev) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::MediaTrackNext),
                    i.key_pressed(egui::Key::MediaTrackPrevious),
                )
            });
            if space {
                self.toggle_pause();
            }
            if next {
                self.next_track();
            }
            if prev {
                self.prev_track();
            }
        }

        self.top_bar(ui);
        self.bottom_bar(ui);
        if self.show_queue {
            self.queue_panel(ui);
        }
        self.central(ui);

        let playing = self.audio.status().playing
            || self.scanning
            || self.searching
            || self.online_pending.is_some();
        ctx.request_repaint_after(if playing {
            Duration::from_millis(100)
        } else {
            Duration::from_millis(500)
        });
    }
}
