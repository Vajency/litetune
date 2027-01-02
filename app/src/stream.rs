//! HTTP audio stream for direct YouTube playback.
//! Implements Read + Seek with bounded HTTP Range requests: the decoder starts
//! after a small first chunk, and a seek asks the server for the new byte range.
//!
//! Notes for the next reader:
//! - googlevideo answers HTTP 403 to open-ended ranges like `bytes=0-`, so
//!   every request asks for a bounded chunk (1 MiB).
//! - googlevideo answers HTTP 403 when header names are lowercase, so the HTTP
//!   client must keep the header name case (minreq does; ureq 3 does not).
//! - A dropped or expired connection is retried in place with a Range request
//!   from the current byte offset, so one bad chunk does not end the song.
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Reader that can be sent to the audio thread and decoded by rodio.
pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

/// Size of one HTTP Range request.
const CHUNK: u64 = 1024 * 1024;
/// Keep at most this much audio in memory. Older bytes are dropped, so a long
/// track does not use more RAM than this.
const KEEP_BYTES: usize = 4 * 1024 * 1024;
const TRIM_AT: usize = 8 * 1024 * 1024;

type UrlRefresh = Arc<dyn Fn() -> Result<(String, Option<u64>), String> + Send + Sync>;

pub struct HttpStream {
    url: String,
    user_agent: String,
    cookies: Option<String>,
    /// Current logical read position in the audio file.
    pos: u64,
    /// File offset of the first byte in `data`.
    base: u64,
    /// Contiguous bytes loaded from `base` onward.
    data: Vec<u8>,
    /// Open response body, positioned at `base + data.len()`.
    stream: Option<minreq::ResponseLazy>,
    total: Option<u64>,
    /// True once the end of the file has really been reached.
    finished: bool,
    /// True when the current chunk delivered at least one byte.
    got_data: bool,
    /// Fetches a fresh stream URL and size when the current URL expires.
    refresh: Option<UrlRefresh>,
    /// How many times the URL has already been refreshed for this song.
    refresh_attempts: u8,
}

impl HttpStream {
    /// Open a stream and read one byte, so connection or HTTP errors show up
    /// before the track starts. `total` is the file size when known.
    pub fn open(
        url: &str,
        user_agent: &str,
        total: Option<u64>,
        cookies: Option<&str>,
        refresh: Option<UrlRefresh>,
    ) -> Result<Self, String> {
        let mut stream = Self {
            url: url.to_string(),
            user_agent: user_agent.to_string(),
            cookies: cookies.map(|c| c.to_string()).filter(|c| !c.trim().is_empty()),
            pos: 0,
            base: 0,
            data: Vec::new(),
            stream: None,
            total: total.filter(|n| *n > 0),
            finished: false,
            got_data: false,
            refresh,
            refresh_attempts: 0,
        };
        stream.open_range(0)?;
        let mut probe = [0u8; 1];
        match stream.read(&mut probe) {
            Ok(1) => {
                stream.pos = 0;
                Ok(stream)
            }
            Ok(_) => Err("YouTube sent no audio data.".to_string()),
            Err(err) => Err(err.to_string()),
        }
    }

    /// The stream URL currently in use.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The file size when known.
    pub fn total(&self) -> Option<u64> {
        self.total
    }

    /// Send a GET with `Range: bytes=<start>-<end>` and keep the body reader.
    fn open_range(&mut self, start: u64) -> Result<(), String> {
        let mut refreshed_this_request = false;
        loop {
            if let Some(total) = self.total {
                if start >= total {
                    self.finished = true;
                    self.stream = None;
                    return Ok(());
                }
            }
            let end = match self.total {
                Some(total) => start.saturating_add(CHUNK - 1).min(total - 1),
                None => start.saturating_add(CHUNK - 1),
            };
            let mut req = minreq::get(&self.url)
                .with_header("User-Agent", &self.user_agent)
                .with_header("Range", format!("bytes={start}-{end}"))
                .with_header("Accept-Encoding", "identity")
                .with_timeout(20);
            if let Some(cookies) = &self.cookies {
                req = req.with_header("Cookie", cookies);
            }
            let mut resp = req
                .send_lazy()
                .map_err(|e| format!("Could not reach the YouTube audio server: {e}"))?;
            let status = resp.status_code;
            if status == 416 {
                self.finished = true;
                self.stream = None;
                return Ok(());
            }
            // An expired or gated URL comes back as HTTP 403. Try once with a
            // fresh URL before giving up.
            if status == 403 && !refreshed_this_request && self.refresh_attempts < 3 {
                if let Some(refresh) = self.refresh.clone() {
                    self.refresh_attempts += 1;
                    refreshed_this_request = true;
                    match refresh() {
                        Ok((new_url, new_total)) => {
                            self.url = new_url;
                            if let Some(total) = new_total.filter(|n| *n > 0) {
                                self.total = Some(total);
                            }
                            self.stream = None;
                            self.data.clear();
                            self.got_data = false;
                            continue;
                        }
                        Err(err) => return Err(err),
                    }
                }
            }
            if status != 200 && status != 206 {
                return Err(format!("The YouTube audio server answered HTTP {status}."));
            }
            if let Some(total) = resp
                .headers
                .get("content-range")
                .and_then(|v| v.rsplit('/').next())
                .and_then(|v| v.trim().parse::<u64>().ok())
            {
                self.total = Some(total);
            }
            // A 200 answer carries the whole (or remaining) body: its
            // content-length is a real file size, so remember it.
            if status == 200 {
                if let Some(cl) = resp
                    .headers
                    .get("content-length")
                    .and_then(|v| v.trim().parse::<u64>().ok())
                {
                    if self.total.is_none() {
                        self.total = Some(start.saturating_add(cl));
                    }
                }
            }
            if status == 200 && start > 0 {
                // Server ignored Range and sent the whole file from the start.
                let mut left = start;
                let mut sink = [0u8; 16 * 1024];
                while left > 0 {
                    let want = (left as usize).min(sink.len());
                    let n = resp
                        .read(&mut sink[..want])
                        .map_err(|e| format!("Could not skip in the audio stream: {e}"))?;
                    if n == 0 {
                        self.finished = true;
                        self.stream = None;
                        return Ok(());
                    }
                    left -= n as u64;
                }
            }
            if let Some(total) = self.total {
                if start >= total {
                    self.finished = true;
                    self.stream = None;
                    return Ok(());
                }
            }
            self.base = start;
            self.data.clear();
            self.stream = Some(resp);
            self.got_data = false;
            return Ok(());
        }
    }

    fn reopen(&mut self, start: u64) -> Result<(), String> {
        if let Some(total) = self.total {
            if start >= total {
                self.finished = true;
                self.stream = None;
                return Ok(());
            }
        }
        let mut last = String::from("The audio stream stopped.");
        for _ in 0..3 {
            match self.open_range(start) {
                Ok(()) => {
                    if self.finished || self.stream.is_some() {
                        return Ok(());
                    }
                }
                Err(err) => last = err,
            }
            thread::sleep(Duration::from_millis(200));
        }
        Err(last)
    }

    fn trim_memory(&mut self) {
        if self.data.len() > TRIM_AT {
            let drop = (self.data.len() - KEEP_BYTES).min((self.pos - self.base) as usize);
            if drop > 0 {
                self.data.drain(..drop);
                self.base += drop as u64;
            }
        }
    }
}

impl Read for HttpStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if self.finished {
                return Ok(0);
            }
            if let Some(total) = self.total {
                if self.pos >= total {
                    self.finished = true;
                    return Ok(0);
                }
            }
            let end = self.base + self.data.len() as u64;
            if self.pos < self.base || self.pos > end {
                match self.reopen(self.pos) {
                    Ok(()) => {
                        if self.finished {
                            return Ok(0);
                        }
                        continue;
                    }
                    Err(msg) => {
                        self.finished = true;
                        return Err(io::Error::new(io::ErrorKind::Other, msg));
                    }
                }
            }
            let offset = (self.pos - self.base) as usize;
            if offset < self.data.len() {
                let n = (self.data.len() - offset).min(buf.len());
                buf[..n].copy_from_slice(&self.data[offset..offset + n]);
                self.pos += n as u64;
                self.trim_memory();
                return Ok(n);
            }
            // Need more bytes from the open response.
            let Some(stream) = self.stream.as_mut() else {
                match self.reopen(self.pos) {
                    Ok(()) => {
                        if self.finished {
                            return Ok(0);
                        }
                        continue;
                    }
                    Err(msg) => {
                        self.finished = true;
                        return Err(io::Error::new(io::ErrorKind::Other, msg));
                    }
                }
            };
            let mut tmp = [0u8; 16 * 1024];
            let want = buf.len().min(tmp.len());
            match stream.read(&mut tmp[..want]) {
                Ok(0) => {
                    // This bounded chunk is done, or the connection closed.
                    self.stream = None;
                    if !self.got_data && self.total.is_none() {
                        // Nothing came back: try to reopen once before calling
                        // the song finished.
                        match self.reopen(self.pos) {
                            Ok(()) => {
                                if self.finished {
                                    return Ok(0);
                                }
                                continue;
                            }
                            Err(msg) => {
                                self.finished = true;
                                return Err(io::Error::new(io::ErrorKind::Other, msg));
                            }
                        }
                    }
                    self.got_data = false;
                    if let Some(total) = self.total {
                        if self.pos >= total {
                            self.finished = true;
                            return Ok(0);
                        }
                    }
                    match self.reopen(self.pos) {
                        Ok(()) => {
                            if self.finished {
                                return Ok(0);
                            }
                            continue;
                        }
                        Err(msg) => {
                            self.finished = true;
                            return Err(io::Error::new(io::ErrorKind::Other, msg));
                        }
                    }
                }
                Ok(n) => {
                    self.data.extend_from_slice(&tmp[..n]);
                    buf[..n].copy_from_slice(&tmp[..n]);
                    self.pos += n as u64;
                    self.got_data = true;
                    self.trim_memory();
                    return Ok(n);
                }
                Err(err) => {
                    self.stream = None;
                    match self.reopen(self.pos) {
                        Ok(()) => {
                            if self.finished {
                                return Ok(0);
                            }
                            continue;
                        }
                        Err(msg) => {
                            self.finished = true;
                            return Err(io::Error::new(
                                io::ErrorKind::Other,
                                format!("The audio stream stopped: {msg} ({err})"),
                            ));
                        }
                    }
                }
            }
        }
    }
}

impl Seek for HttpStream {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let target: i64 = match from {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::Current(delta) => self.pos as i64 + delta,
            SeekFrom::End(delta) => match self.total {
                Some(total) => total as i64 + delta,
                None => {
                    return Err(io::Error::new(
                        io::ErrorKind::Unsupported,
                        "The audio length is unknown.",
                    ))
                }
            },
        };
        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Cannot seek before the start of the track.",
            ));
        }
        self.pos = target as u64;
        // Drop buffered data that no longer matches the new position.
        if self.pos < self.base || self.pos > self.base + self.data.len() as u64 {
            self.data.clear();
            self.stream = None;
            self.got_data = false;
        }
        Ok(self.pos)
    }
}
