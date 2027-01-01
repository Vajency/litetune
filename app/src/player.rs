//! Audio playback thread. Owns the output device and a single rodio player.
//! The UI talks to it with commands and reads a shared status snapshot.

use crate::stream::ReadSeek;
use rodio::{Decoder, DeviceSinkBuilder, Player, Source};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub enum Cmd {
    Load {
        id: String,
        path: PathBuf,
        duration_ms: u64,
    },
    /// Direct online stream (HTTP Range reader), decoded the same way as a file.
    LoadStream {
        id: String,
        reader: Box<dyn ReadSeek>,
        duration_ms: u64,
    },
    TogglePause,
    Stop,
    Seek(u64),
    SetVolume(f32),
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub track_id: Option<String>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub playing: bool,
}

pub enum Event {
    /// The current track reached its end by itself.
    Ended(String),
    Error(String),
    /// A direct online stream could not be decoded.
    StreamFailed(String),
}

pub struct Audio {
    tx: Sender<Cmd>,
    status: Arc<Mutex<Status>>,
    events: Receiver<Event>,
}

impl Audio {
    pub fn new(volume: f32) -> Self {
        let (tx, rx) = mpsc::channel::<Cmd>();
        let (ev_tx, ev_rx) = mpsc::channel::<Event>();
        let status = Arc::new(Mutex::new(Status::default()));
        let thread_status = Arc::clone(&status);
        thread::Builder::new()
            .name("litetune-audio".into())
            .spawn(move || audio_thread(rx, ev_tx, thread_status, volume))
            .expect("failed to start audio thread");
        Self {
            tx,
            status,
            events: ev_rx,
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn events(&self) -> &Receiver<Event> {
        &self.events
    }

    fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn load(&self, id: String, path: PathBuf, duration_ms: u64) {
        self.send(Cmd::Load {
            id,
            path,
            duration_ms,
        });
    }

    pub fn load_stream(&self, id: String, reader: Box<dyn ReadSeek>, duration_ms: u64) {
        self.send(Cmd::LoadStream {
            id,
            reader,
            duration_ms,
        });
    }

    pub fn toggle_pause(&self) {
        self.send(Cmd::TogglePause);
    }

    pub fn stop(&self) {
        self.send(Cmd::Stop);
    }

    pub fn seek(&self, ms: u64) {
        self.send(Cmd::Seek(ms));
    }

    pub fn set_volume(&self, volume: f32) {
        self.send(Cmd::SetVolume(volume));
    }
}

struct State {
    loaded_id: Option<String>,
    ended_sent: bool,
    empty_since: Option<Instant>,
    duration_ms: u64,
    volume: f32,
}

fn audio_thread(
    rx: Receiver<Cmd>,
    ev_tx: Sender<Event>,
    status: Arc<Mutex<Status>>,
    volume: f32,
) {
    // The device sink must stay alive for as long as audio plays.
    let sink = match DeviceSinkBuilder::open_default_sink() {
        Ok(sink) => sink,
        Err(err) => {
            let _ = ev_tx.send(Event::Error(format!(
                "No audio output device found ({err}). Connect speakers or headphones and restart."
            )));
            return;
        }
    };
    let player = Player::connect_new(sink.mixer());
    let mut state = State {
        loaded_id: None,
        ended_sent: true,
        empty_since: None,
        duration_ms: 0,
        volume: volume.clamp(0.0, 1.0),
    };
    player.set_volume(state.volume);

    loop {
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(cmd) => {
                handle(cmd, &player, &mut state, &ev_tx);
                while let Ok(cmd) = rx.try_recv() {
                    handle(cmd, &player, &mut state, &ev_tx);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        if let Some(id) = &state.loaded_id {
            if !state.ended_sent {
                if player.empty() {
                    if state.empty_since.is_none() {
                        state.empty_since = Some(Instant::now());
                    }
                    if state.empty_since.map(|t| t.elapsed() >= Duration::from_millis(500)).unwrap_or(false) {
                        state.ended_sent = true;
                        state.empty_since = None;
                        let _ = ev_tx.send(Event::Ended(id.clone()));
                    }
                } else {
                    state.empty_since = None;
                }
            }
        }

        if let Ok(mut st) = status.lock() {
            st.track_id = state.loaded_id.clone();
            st.duration_ms = if state.loaded_id.is_some() {
                state.duration_ms
            } else {
                0
            };
            if state.loaded_id.is_some() {
                st.playing = !player.is_paused() && !player.empty();
                st.position_ms = player.get_pos().as_millis() as u64;
            } else {
                st.playing = false;
                st.position_ms = 0;
            }
        }
    }
    player.stop();
}

fn handle(cmd: Cmd, player: &Player, state: &mut State, ev_tx: &Sender<Event>) {
    match cmd {
        Cmd::Load {
            id,
            path,
            duration_ms,
        } => {
            player.stop();
            state.loaded_id = None;
            state.ended_sent = true;
            state.empty_since = None;
            state.duration_ms = 0;

            let file = match File::open(&path) {
                Ok(f) => f,
                Err(err) => {
                    let _ = ev_tx.send(Event::Error(format!(
                        "Cannot open {}: {err}",
                        path.display()
                    )));
                    return;
                }
            };
            start_decoder(
                BufReader::new(file),
                id,
                duration_ms,
                Some(path.display().to_string()),
                player,
                state,
                ev_tx,
            );
        }
        Cmd::LoadStream {
            id,
            reader,
            duration_ms,
        } => {
            player.stop();
            state.loaded_id = None;
            state.ended_sent = true;
            state.empty_since = None;
            state.duration_ms = 0;
            start_decoder(
                SharedReader(Mutex::new(reader)),
                id,
                duration_ms,
                None,
                player,
                state,
                ev_tx,
            );
        }
        Cmd::TogglePause => {
            if state.loaded_id.is_some() {
                if player.is_paused() {
                    player.play();
                } else {
                    player.pause();
                }
            }
        }
        Cmd::Stop => {
            player.stop();
            state.loaded_id = None;
            state.ended_sent = true;
            state.empty_since = None;
            state.duration_ms = 0;
        }
        Cmd::Seek(ms) => {
            if state.loaded_id.is_some() {
                let _ = player.try_seek(Duration::from_millis(ms));
            }
        }
        Cmd::SetVolume(v) => {
            state.volume = v.clamp(0.0, 1.0);
            player.set_volume(state.volume);
        }
    }
}

/// Wraps the stream reader in a mutex so rodio's `Sync` bound is met.
struct SharedReader(Mutex<Box<dyn ReadSeek>>);

impl Read for SharedReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "audio stream lock failed"))?
            .read(buf)
    }
}

impl Seek for SharedReader {
    fn seek(&mut self, from: SeekFrom) -> std::io::Result<u64> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "audio stream lock failed"))?
            .seek(from)
    }
}

/// Decode a source and start playing it. With `label`: a local file; without
/// `label`: a direct online stream.
fn start_decoder<R: Read + Seek + Send + Sync + 'static>(
    reader: R,
    id: String,
    duration_ms: u64,
    label: Option<String>,
    player: &Player,
    state: &mut State,
    ev_tx: &Sender<Event>,
) {
    let decoder = match Decoder::new(reader) {
        Ok(d) => d,
        Err(err) => {
            if label.is_some() {
                let _ = ev_tx.send(Event::Error(format!(
                    "Cannot play {}: {err}",
                    label.unwrap_or_default()
                )));
            } else {
                let _ = ev_tx.send(Event::StreamFailed(id));
            }
            return;
        }
    };
    let total = decoder
        .total_duration()
        .map(|d| d.as_millis() as u64)
        .filter(|ms| *ms > 0)
        .unwrap_or(duration_ms);

    player.set_volume(state.volume);
    player.append(decoder);
    player.play();
    state.loaded_id = Some(id);
    state.ended_sent = false;
    state.duration_ms = total;
}
