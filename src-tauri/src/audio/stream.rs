//! Reading audio over HTTP.
//!
//! Finite files are fetched ahead of the reader into a temporary file, in
//! chunks, so seeking back never downloads twice and memory use stays flat.
//! Live streams go through a small bounded buffer instead.

use super::source::{Cancel, Locator, OpenSource, SourceOpener};
use crate::error::{Error, Result};
use crate::net::{Net, Reach, content_start};
use futures_util::StreamExt;
use parking_lot::{Condvar, Mutex};
use reqwest::{Response, StatusCode, header};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use symphonia::core::io::MediaSource;
use tokio::runtime::Handle;
use tokio::sync::Notify;

const CHUNK: u64 = 64 * 1024;
/// How far to fetch beyond the playhead: about two minutes at 320 kbit/s.
const READ_AHEAD: u64 = 5 * 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_RETRIES: u32 = 4;
/// Longer "files" are played as they arrive. No song comes near this, and a
/// false length must not make the app reserve memory for it.
const MAX_FILE: u64 = 8 * 1024 * 1024 * 1024;

/// Opens local files and HTTP streams.
pub struct DefaultOpener {
    net: Arc<Net>,
    runtime: Handle,
    temp_dir: PathBuf,
}

impl DefaultOpener {
    pub fn new(net: Arc<Net>, runtime: Handle, temp_dir: PathBuf) -> Self {
        Self { net, runtime, temp_dir }
    }
}

impl SourceOpener for DefaultOpener {
    fn open(&self, locator: &Locator) -> Result<OpenSource> {
        match locator {
            Locator::File(path) => {
                let file = File::open(path).map_err(|e| match e.kind() {
                    io::ErrorKind::NotFound => Error::NotFound(format!("The file {}", path.display())),
                    _ => Error::Io(e),
                })?;
                let hint = path.extension().and_then(|e| e.to_str()).map(str::to_owned);
                Ok(OpenSource { media: Box::new(file), hint, cancel: Arc::new(|| {}) })
            }
            Locator::Http { url, headers } => self.open_file(url, headers, Reach::Internet),
            Locator::Hls { url, headers } => super::hls::open(&self.net, &self.runtime, &self.temp_dir, url, headers),
            Locator::Live { url } => self.open_live(url, Reach::Internet),
            Locator::Own { url, live: true } => self.open_live(url, Reach::OwnNetwork),
            Locator::Own { url, live: false } => self.open_file(url, &[], Reach::OwnNetwork),
        }
    }
}

/// Picks a format hint from the response type, then from the address.
fn hint_for(response: &Response) -> Option<String> {
    let mime = response.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    let by_mime = match mime.split(';').next().unwrap_or("").trim() {
        "audio/mpeg" | "audio/mp3" => Some("mp3"),
        "audio/flac" | "audio/x-flac" => Some("flac"),
        "audio/ogg" | "application/ogg" => Some("ogg"),
        "audio/aac" | "audio/aacp" | "audio/x-aac" => Some("aac"),
        "audio/mp4" | "audio/x-m4a" | "video/mp4" => Some("m4a"),
        "audio/wav" | "audio/x-wav" | "audio/wave" => Some("wav"),
        _ => None,
    };
    by_mime.map(str::to_owned).or_else(|| {
        let name = response.url().path_segments()?.next_back()?.to_owned();
        name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).filter(|e| e.len() <= 4)
    })
}

// ---------------------------------------------------------------- finite files

struct Cache {
    file: File,
    have: Vec<bool>,
    len: u64,
    reader: u64,
    failed: Option<String>,
}

struct Shared {
    cache: Mutex<Cache>,
    arrived: Condvar,
    /// Tells the fetcher that the reader moved.
    moved: Notify,
    closed: AtomicBool,
}

impl Shared {
    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        // Taking the lock first means a reader is either not yet waiting, and
        // will see `closed`, or already waiting, and will get the wake-up.
        drop(self.cache.lock());
        self.arrived.notify_all();
        self.moved.notify_one();
    }
}

pub struct HttpFile {
    shared: Arc<Shared>,
    position: u64,
    len: u64,
}

impl Drop for HttpFile {
    fn drop(&mut self) {
        self.shared.close();
    }
}

impl DefaultOpener {
    fn open_file(&self, url: &str, headers: &[(String, String)], reach: Reach) -> Result<OpenSource> {
        let fetch = Fetch { net: self.net.clone(), reach, url: url.to_owned(), headers: headers.to_vec() };
        let response = self.runtime.block_on(fetch.request(0))?;
        let hint = hint_for(&response);
        let Some(len) = total_length(&response).filter(|&n| n <= MAX_FILE) else {
            // No length: play it as it arrives, without seeking.
            return self.wrap_live(response, hint, url.to_owned(), reach, false);
        };

        let shared = Arc::new(Shared {
            cache: Mutex::new(Cache {
                file: tempfile::tempfile_in(&self.temp_dir)?,
                have: vec![false; len.div_ceil(CHUNK) as usize],
                len,
                reader: 0,
                failed: None,
            }),
            arrived: Condvar::new(),
            moved: Notify::new(),
            closed: AtomicBool::new(false),
        });
        self.runtime.spawn(fetch.run(shared.clone(), response));
        let cancel: Cancel = {
            let shared = shared.clone();
            Arc::new(move || shared.close())
        };
        Ok(OpenSource { media: Box::new(HttpFile { shared, position: 0, len }), hint, cancel })
    }
}

fn total_length(response: &Response) -> Option<u64> {
    if response.status() == StatusCode::PARTIAL_CONTENT {
        // "bytes 0-1023/146515"
        let range = response.headers().get(header::CONTENT_RANGE)?.to_str().ok()?;
        return range.rsplit('/').next()?.parse().ok();
    }
    response.headers().get(header::CONTENT_LENGTH)?.to_str().ok()?.parse().ok().filter(|&n| n > 0)
}

struct Fetch {
    net: Arc<Net>,
    reach: Reach,
    url: String,
    headers: Vec<(String, String)>,
}

impl Fetch {
    async fn request(&self, from: u64) -> Result<Response> {
        let mut request = self.net.get_within(self.reach, &self.url)?.header(header::RANGE, format!("bytes={from}-"));
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        Ok(request.send().await?.error_for_status()?)
    }

    async fn run(self, shared: Arc<Shared>, first: Response) {
        let mut position = 0u64;
        let mut stream = Some(first.bytes_stream());
        let mut retries = 0;
        // Whether the server can start in the middle of the file.
        let mut ranges = true;
        // Bytes received but not yet enough for a whole chunk.
        let mut pending: Vec<u8> = Vec::with_capacity(CHUNK as usize * 2);

        while !shared.closed.load(Ordering::SeqCst) {
            // Decide what is needed next.
            let wanted = {
                let c = shared.cache.lock();
                let limit = (c.reader + READ_AHEAD).min(c.len);
                let first = c.reader / CHUNK;
                (first..limit.div_ceil(CHUNK)).find(|&i| !c.have[i as usize])
            };
            let Some(wanted) = wanted else {
                // Everything within reach is here; sleep until the reader moves.
                shared.moved.notified().await;
                continue;
            };

            let wanted_at = wanted * CHUNK;
            let here = position + pending.len() as u64;
            // Reading on is cheaper than reconnecting for short gaps, and the
            // only way when the server always starts at the beginning.
            let near = stream.is_some() && wanted_at >= position && (!ranges || wanted_at <= here + 8 * CHUNK);
            if !near {
                pending.clear();
                match self.request(wanted_at).await {
                    Ok(r) => {
                        // A server that ignores ranges starts over from zero.
                        position = if r.status() == StatusCode::PARTIAL_CONTENT {
                            if content_start(&r).is_some_and(|at| at != wanted_at) {
                                return fail(&shared, "the server sent another part of the file".into());
                            }
                            wanted_at
                        } else {
                            ranges = false;
                            0
                        };
                        stream = Some(r.bytes_stream());
                    }
                    Err(e) => {
                        retries += 1;
                        if retries > MAX_RETRIES || !e.is_transient() {
                            fail(&shared, e.to_string());
                            return;
                        }
                        tokio::time::sleep(Duration::from_millis(400 << retries)).await;
                        continue;
                    }
                }
            }

            let received = match &mut stream {
                Some(s) => s.next().await,
                None => continue,
            };
            match received {
                Some(Ok(bytes)) => {
                    pending.extend_from_slice(&bytes);
                    match store(&shared, &mut position, &mut pending) {
                        // Only new parts count as progress, or a server that
                        // always stops early would be asked for ever.
                        Some(new) if new > 0 => retries = 0,
                        Some(_) => {}
                        None => return,
                    }
                }
                // Lost connection or early end: reconnect from the gap.
                Some(Err(_)) | None => {
                    stream = None;
                    retries += 1;
                    if retries > MAX_RETRIES {
                        fail(&shared, "the connection kept dropping".into());
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(200 << retries)).await;
                }
            }
        }
    }
}

fn fail(shared: &Shared, message: String) {
    shared.cache.lock().failed = Some(message);
    shared.arrived.notify_all();
}

/// Moves complete chunks from `pending` into the file and returns how many of
/// them were missing, or nothing if the file cannot be written.
fn store(shared: &Shared, position: &mut u64, pending: &mut Vec<u8>) -> Option<usize> {
    let mut c = shared.cache.lock();
    let (mut used, mut new) = (0usize, 0);
    loop {
        let at = *position + used as u64;
        let size = CHUNK.min(c.len.saturating_sub(at)) as usize;
        if size == 0 {
            // More than the file is long; nobody asked for it.
            used = pending.len();
            break;
        }
        if pending.len() - used < size {
            break;
        }
        let written = c
            .file
            .seek(SeekFrom::Start(at))
            .and_then(|_| c.file.write_all(&pending[used..used + size]));
        if let Err(e) = written {
            c.failed = Some(format!("no room for the stream buffer: {e}"));
            shared.arrived.notify_all();
            return None;
        }
        new += !std::mem::replace(&mut c.have[(at / CHUNK) as usize], true) as usize;
        used += size;
    }
    if used > 0 {
        pending.drain(..used);
        *position += used as u64;
        shared.arrived.notify_all();
    }
    Some(new)
}

impl Read for HttpFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let index = (self.position / CHUNK) as usize;
        let mut c = self.shared.cache.lock();
        c.reader = self.position;
        self.shared.moved.notify_one();
        while !c.have[index] {
            if self.shared.closed.load(Ordering::SeqCst) {
                return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "stream closed"));
            }
            if let Some(message) = &c.failed {
                return Err(io::Error::other(message.clone()));
            }
            if self.shared.arrived.wait_for(&mut c, READ_TIMEOUT).timed_out() {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the stream stopped responding"));
            }
        }
        let chunk_end = ((index as u64 + 1) * CHUNK).min(self.len);
        let n = buf.len().min((chunk_end - self.position) as usize);
        c.file.seek(SeekFrom::Start(self.position))?;
        c.file.read_exact(&mut buf[..n])?;
        self.position += n as u64;
        Ok(n)
    }
}

impl Seek for HttpFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
            SeekFrom::Current(n) => self.position.checked_add_signed(n),
        };
        self.position = target.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"))?;
        Ok(self.position)
    }
}

impl MediaSource for HttpFile {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

// ---------------------------------------------------------------- live streams

struct LiveStream {
    // Crossbeam receivers are Sync, which MediaSource requires.
    blocks: crossbeam_channel::Receiver<io::Result<bytes::Bytes>>,
    current: bytes::Bytes,
    closed: Arc<AtomicBool>,
}

impl Drop for LiveStream {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

impl DefaultOpener {
    fn open_live(&self, url: &str, reach: Reach) -> Result<OpenSource> {
        let request = self.net.get_within(reach, url)?;
        let response =
            self.runtime.block_on(async { Ok::<_, Error>(request.send().await?.error_for_status()?) })?;
        let hint = hint_for(&response);
        self.wrap_live(response, hint, url.to_owned(), reach, true)
    }

    fn wrap_live(
        &self,
        response: Response,
        hint: Option<String>,
        url: String,
        reach: Reach,
        reconnect: bool,
    ) -> Result<OpenSource> {
        let (tx, rx) = crossbeam_channel::bounded::<io::Result<bytes::Bytes>>(64);
        let closed = Arc::new(AtomicBool::new(false));
        let (net, done, wake) = (self.net.clone(), closed.clone(), tx.clone());
        self.runtime.spawn(async move {
            let mut stream = response.bytes_stream();
            let mut retries = 0;
            while !done.load(Ordering::SeqCst) {
                match stream.next().await {
                    Some(Ok(bytes)) => {
                        retries = 0;
                        let mut item = Ok(bytes);
                        // The buffer is full when playback is ahead of time;
                        // waiting here slows the server down.
                        while let Err(e) = tx.try_send(item) {
                            if e.is_disconnected() || done.load(Ordering::SeqCst) {
                                return;
                            }
                            item = e.into_inner();
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                    }
                    None if !reconnect => return,
                    _ => {
                        retries += 1;
                        if !reconnect || retries > MAX_RETRIES {
                            let _ = tx.try_send(Err(io::Error::other("the station stopped sending")));
                            return;
                        }
                        tokio::time::sleep(Duration::from_millis(300 << retries)).await;
                        if let Ok(request) = net.get_within(reach, &url)
                            && let Ok(r) = request.send().await
                            && r.status().is_success()
                        {
                            stream = r.bytes_stream();
                        }
                    }
                }
            }
        });
        let cancel: Cancel = {
            let closed = closed.clone();
            Arc::new(move || {
                closed.store(true, Ordering::SeqCst);
                let _ = wake.try_send(Err(io::Error::new(io::ErrorKind::ConnectionAborted, "stream closed")));
            })
        };
        let media = LiveStream { blocks: rx, current: bytes::Bytes::new(), closed };
        Ok(OpenSource { media: Box::new(media), hint, cancel })
    }
}

impl Read for LiveStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.current.is_empty() {
            if self.closed.load(Ordering::SeqCst) {
                return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "stream closed"));
            }
            match self.blocks.recv_timeout(READ_TIMEOUT) {
                Ok(block) => self.current = block?,
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return Ok(0),
                Err(_) => return Err(io::Error::new(io::ErrorKind::TimedOut, "the stream stopped responding")),
            }
        }
        let n = buf.len().min(self.current.len());
        buf[..n].copy_from_slice(&self.current.split_to(n));
        Ok(n)
    }
}

impl Seek for LiveStream {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "live streams cannot be rewound"))
    }
}

impl MediaSource for LiveStream {
    fn is_seekable(&self) -> bool {
        false
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    /// A server for one file. `ranges` decides whether it can start in the
    /// middle, and `most` how many bytes it sends before hanging up.
    fn serve(body: Vec<u8>, ranges: bool, most: usize) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a.wav", listener.local_addr().unwrap());
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                count.fetch_add(1, Ordering::SeqCst);
                let body = body.clone();
                std::thread::spawn(move || {
                    let mut from = 0;
                    for line in BufReader::new(&stream).lines().map_while(|l| l.ok()) {
                        if let Some(at) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                            from = at.trim_end_matches('-').parse().unwrap();
                        }
                        if line.is_empty() {
                            break;
                        }
                    }
                    let head = if ranges {
                        format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{}", body.len() - 1, body.len())
                    } else {
                        from = 0;
                        "200 OK".into()
                    };
                    let left = &body[from..];
                    let mut out = &stream;
                    let _ = write!(out, "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", left.len());
                    let _ = out.write_all(&left[..left.len().min(most)]);
                });
            }
        });
        (url, asked)
    }

    fn open(url: &str) -> (tokio::runtime::Runtime, tempfile::TempDir, OpenSource) {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let opener = DefaultOpener::new(Arc::new(Net::default()), runtime.handle().clone(), dir.path().into());
        // Any other kind may not reach a server on this computer.
        assert!(opener.open(&Locator::Http { url: url.into(), headers: Vec::new() }).is_err());
        assert!(opener.open(&Locator::Hls { url: url.into(), headers: Vec::new() }).is_err());
        assert!(opener.open(&Locator::Live { url: url.into() }).is_err());
        let source = opener.open(&Locator::Own { url: url.into(), live: false }).unwrap();
        (runtime, dir, source)
    }

    fn song(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i / 977) as u8).collect()
    }

    #[test]
    fn jumping_ahead_works_when_the_server_only_starts_at_the_beginning() {
        let body = song(12 * 1024 * 1024);
        let (url, asked) = serve(body.clone(), false, usize::MAX);
        let (_runtime, _dir, mut source) = open(&url);
        for at in [11 * 1024 * 1024 + 5, 300, 9 * 1024 * 1024] {
            let mut got = [0; 4000];
            source.media.seek(SeekFrom::Start(at as u64)).unwrap();
            source.media.read_exact(&mut got).unwrap();
            assert_eq!(got[..], body[at..at + 4000]);
        }
        assert!(asked.load(Ordering::SeqCst) <= 3, "asked {asked:?} times");
    }

    #[test]
    fn a_server_that_always_hangs_up_is_given_up_on() {
        let (url, asked) = serve(song(1024 * 1024), true, 1000);
        let (_runtime, _dir, mut source) = open(&url);
        assert!(source.media.read(&mut [0; 100]).is_err());
        assert!(asked.load(Ordering::SeqCst) <= MAX_RETRIES as usize + 2);
    }

    #[test]
    fn dropped_connections_continue_where_they_stopped() {
        let body = song(1024 * 1024);
        let (url, _) = serve(body.clone(), true, 200_000);
        let (_runtime, _dir, mut source) = open(&url);
        let mut got = Vec::new();
        source.media.read_to_end(&mut got).unwrap();
        assert!(got == body);
        assert!(source.media.seek(SeekFrom::Current(i64::MIN)).is_err());
    }
}
