//! Playing finished recordings that a server delivers in HLS segments.
//!
//! The segments of fragmented MP4, AAC or MP3 audio form one valid file when
//! joined, so they are written one after another to a temporary file. Normal
//! songs are fetched whole, which takes a second or two and makes seeking
//! work; long mixes start at once but cannot be rewound.

use super::source::{Cancel, OpenSource};
use crate::error::{Error, Result};
use crate::net::{Net, read_limited};
use futures_util::StreamExt;
use parking_lot::{Condvar, Mutex};
use reqwest::header;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use symphonia::core::io::MediaSource;
use tokio::runtime::Handle;
use url::Url;

const FETCH_WHOLE_BELOW_SECS: f64 = 25.0 * 60.0;
const PARALLEL: usize = 5;
const MAX_PLAYLIST: usize = 8 * 1024 * 1024;
const MAX_SEGMENT: usize = 64 * 1024 * 1024;
const MAX_TOTAL: u64 = 4 * 1024 * 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Debug, Clone, PartialEq)]
struct Segment {
    url: Url,
    /// First byte and length inside the file at `url`.
    range: Option<(u64, u64)>,
}

#[derive(Debug, PartialEq)]
enum Playlist {
    /// Points to the playlist to use.
    Master(Url),
    Media { segments: Vec<Segment>, seconds: f64, hint: Option<String> },
}

fn attribute<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let start = line.match_indices(name).find(|(i, _)| {
        // "URI" must not match inside another attribute's name.
        line[..*i].ends_with([',', ':']) && line[i + name.len()..].starts_with('=')
    })?;
    let value = &line[start.0 + name.len() + 1..];
    match value.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next(),
        None => value.split(',').next(),
    }
}

fn parse(text: &str, base: &Url) -> Result<Playlist> {
    let bad = |m: &str| Error::Audio(format!("the stream's playlist {m}"));
    let join = |uri: &str| base.join(uri).map_err(|_| bad("has a broken address"));
    if !text.trim_start().starts_with("#EXTM3U") {
        return Err(bad("could not be read"));
    }

    let mut variants: Vec<(u64, Url)> = Vec::new();
    let mut variant: Option<u64> = None;
    let (mut segments, mut seconds, mut hint) = (Vec::new(), 0.0, None);
    let mut range: Option<(u64, u64)> = None;
    let mut next_offset = 0u64;
    let mut ended = false;
    let parse_range = |s: &str, next: u64| -> Option<(u64, u64)> {
        let (len, at) = s.split_once('@').map_or((s, None), |(l, a)| (l, Some(a)));
        let (at, len) = (at.map_or(Some(next), |a| a.trim().parse().ok())?, len.trim().parse().ok()?);
        // The part has to have a first and a last byte.
        (len > 0 && u64::checked_add(at, len).is_some()).then_some((at, len))
    };

    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with("#EXT-X-MEDIA:") {
            if attribute(line, "TYPE") == Some("AUDIO")
                && let Some(uri) = attribute(line, "URI")
            {
                return Ok(Playlist::Master(join(uri)?));
            }
        } else if line.starts_with("#EXT-X-STREAM-INF:") {
            variant = Some(attribute(line, "BANDWIDTH").and_then(|b| b.parse().ok()).unwrap_or(0));
        } else if line.starts_with("#EXT-X-KEY:") {
            // Encrypted audio is protected on purpose; leave it alone.
            if attribute(line, "METHOD") != Some("NONE") {
                return Err(Error::NotAllowed("This track is protected and only plays on the provider's own site.".into()));
            }
        } else if line.starts_with("#EXT-X-MAP:") {
            let uri = attribute(line, "URI").ok_or_else(|| bad("has a broken address"))?;
            let range = attribute(line, "BYTERANGE").and_then(|r| parse_range(r, 0));
            next_offset = range.map_or(0, |(at, len)| at + len);
            segments.push(Segment { url: join(uri)?, range });
            hint = Some("m4a".to_owned());
        } else if let Some(info) = line.strip_prefix("#EXTINF:") {
            seconds += info.split(',').next().and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0);
        } else if let Some(r) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            range = parse_range(r, next_offset);
            next_offset = range.map_or(0, |(at, len)| at + len);
        } else if line == "#EXT-X-ENDLIST" {
            ended = true;
        } else if !line.starts_with('#') {
            let url = join(line)?;
            if let Some(bandwidth) = variant.take() {
                variants.push((bandwidth, url));
                continue;
            }
            if hint.is_none() {
                hint = url.path().rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase());
            }
            segments.push(Segment { url, range: range.take() });
        }
    }
    if let Some((_, url)) = variants.into_iter().max_by_key(|v| v.0) {
        return Ok(Playlist::Master(url));
    }
    if segments.is_empty() {
        return Err(bad("is empty"));
    }
    if !ended {
        return Err(Error::Audio("live HLS streams are not supported".into()));
    }
    if hint.as_deref() == Some("ts") {
        return Err(Error::Audio("this kind of HLS stream is not supported".into()));
    }
    Ok(Playlist::Media { segments, seconds, hint })
}

struct Progress {
    file: File,
    written: u64,
    done: bool,
    failed: Option<String>,
}

struct Shared {
    progress: Mutex<Progress>,
    arrived: Condvar,
    closed: AtomicBool,
}

pub fn open(
    net: &Arc<Net>,
    runtime: &Handle,
    temp_dir: &Path,
    url: &str,
    headers: &[(String, String)],
) -> Result<OpenSource> {
    let (segments, seconds, hint) = runtime.block_on(async {
        let mut url = Url::parse(url).map_err(|_| Error::Audio("the stream has a broken address".into()))?;
        let origin = url.origin();
        for _ in 0..3 {
            let mut request = net.get(url.as_str())?;
            // Credentials only go to the server they were meant for.
            if url.origin() == origin {
                for (name, value) in headers {
                    request = request.header(name, value);
                }
            }
            let response = request.send().await?.error_for_status()?;
            let base = response.url().clone();
            match parse(&String::from_utf8_lossy(&read_limited(response, MAX_PLAYLIST).await?), &base)? {
                Playlist::Master(next) => url = next,
                Playlist::Media { segments, seconds, hint } => return Ok((segments, seconds, hint)),
            }
        }
        Err(Error::Audio("the stream's playlist only leads to other playlists".into()))
    })?;

    let shared = Arc::new(Shared {
        progress: Mutex::new(Progress {
            file: tempfile::tempfile_in(temp_dir)?,
            written: 0,
            done: false,
            failed: None,
        }),
        arrived: Condvar::new(),
        closed: AtomicBool::new(false),
    });
    let whole = seconds < FETCH_WHOLE_BELOW_SECS;
    let fetch = fetch(net.clone(), segments, shared.clone());
    if whole {
        runtime.block_on(fetch);
        let mut p = shared.progress.lock();
        if let Some(message) = p.failed.take() {
            return Err(Error::Network(message));
        }
        let mut file = p.file.try_clone()?;
        file.seek(SeekFrom::Start(0))?;
        return Ok(OpenSource { media: Box::new(file), hint, cancel: Arc::new(|| {}) });
    }
    runtime.spawn(fetch);
    let cancel: Cancel = {
        let shared = shared.clone();
        Arc::new(move || {
            shared.closed.store(true, Ordering::SeqCst);
            drop(shared.progress.lock());
            shared.arrived.notify_all();
        })
    };
    Ok(OpenSource { media: Box::new(Growing { shared, position: 0 }), hint, cancel })
}

async fn fetch_segment(net: Arc<Net>, segment: Segment) -> Result<Vec<u8>> {
    let mut attempt = 0;
    loop {
        let result = async {
            let mut request = net.get(segment.url.as_str())?;
            if let Some((at, len)) = segment.range {
                request = request.header(header::RANGE, format!("bytes={at}-{}", at + len - 1));
            }
            read_limited(request.send().await?.error_for_status()?, MAX_SEGMENT).await
        }
        .await;
        match result {
            Err(e) if e.is_transient() && attempt < 3 => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(250 << attempt)).await;
            }
            other => return other,
        }
    }
}

async fn fetch(net: Arc<Net>, segments: Vec<Segment>, shared: Arc<Shared>) {
    let mut parts = futures_util::stream::iter(segments).map(|s| fetch_segment(net.clone(), s)).buffered(PARALLEL);
    while let Some(part) = parts.next().await {
        if shared.closed.load(Ordering::SeqCst) {
            return;
        }
        let mut p = shared.progress.lock();
        let written = p.written;
        let stored = part.and_then(|bytes| {
            if written + bytes.len() as u64 > MAX_TOTAL {
                return Err(Error::Audio("the recording is too long".into()));
            }
            p.file.seek(SeekFrom::Start(written))?;
            p.file.write_all(&bytes)?;
            Ok(bytes.len() as u64)
        });
        match stored {
            Ok(n) => p.written += n,
            Err(e) => {
                p.failed = Some(e.to_string());
                shared.arrived.notify_all();
                return;
            }
        }
        shared.arrived.notify_all();
    }
    shared.progress.lock().done = true;
    shared.arrived.notify_all();
}

/// Reads the temporary file while it is still being written.
struct Growing {
    shared: Arc<Shared>,
    position: u64,
}

impl Drop for Growing {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::SeqCst);
    }
}

impl Read for Growing {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut p = self.shared.progress.lock();
        while self.position >= p.written {
            if self.shared.closed.load(Ordering::SeqCst) {
                return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "stream closed"));
            }
            if p.done {
                return Ok(0);
            }
            if let Some(message) = &p.failed {
                return Err(io::Error::other(message.clone()));
            }
            if self.shared.arrived.wait_for(&mut p, READ_TIMEOUT).timed_out() {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the stream stopped responding"));
            }
        }
        let n = buf.len().min((p.written - self.position) as usize);
        p.file.seek(SeekFrom::Start(self.position))?;
        p.file.read_exact(&mut buf[..n])?;
        self.position += n as u64;
        Ok(n)
    }
}

impl Seek for Growing {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "this stream cannot be rewound"))
    }
}

impl MediaSource for Growing {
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

    fn base() -> Url {
        Url::parse("https://a.b/c/list.m3u8?token=1").unwrap()
    }

    #[test]
    fn media_playlists_list_their_parts() {
        let text = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\",BYTERANGE=\"616@0\"\n#EXTINF:5.5,\n#EXT-X-BYTERANGE:100@616\nmain.mp4\n#EXTINF:4.5,\n#EXT-X-BYTERANGE:50\nmain.mp4\n#EXT-X-ENDLIST";
        let Playlist::Media { segments, seconds, hint } = parse(text, &base()).unwrap() else { panic!() };
        assert_eq!(segments.iter().map(|s| s.range).collect::<Vec<_>>(), [Some((0, 616)), Some((616, 100)), Some((716, 50))]);
        assert_eq!((segments[1].url.as_str(), seconds, hint.as_deref()), ("https://a.b/c/main.mp4", 10.0, Some("m4a")));
    }

    #[test]
    fn the_best_variant_is_chosen() {
        let text = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=96000,CODECS=\"x\"\nlow.m3u8\n#EXT-X-STREAM-INF:AVERAGE-BANDWIDTH=1,BANDWIDTH=160000\nhigh.m3u8";
        assert_eq!(parse(text, &base()).unwrap(), Playlist::Master(Url::parse("https://a.b/c/high.m3u8").unwrap()));
    }

    #[test]
    fn protected_and_live_streams_are_refused() {
        let locked = "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"x\"\n#EXTINF:1,\na.mp4\n#EXT-X-ENDLIST";
        assert!(matches!(parse(locked, &base()), Err(Error::NotAllowed(_))));
        assert!(parse("#EXTM3U\n#EXTINF:1,\na.aac", &base()).is_err());
        assert!(parse("<html>", &base()).is_err());
    }

    #[test]
    fn impossible_ranges_are_ignored() {
        for range in ["0@5", "18446744073709551615@18446744073709551615", "-1@0", "x"] {
            let text = format!("#EXTM3U\n#EXTINF:1,\n#EXT-X-BYTERANGE:{range}\na.mp4\n#EXT-X-ENDLIST");
            let Playlist::Media { segments, .. } = parse(&text, &base()).unwrap() else { panic!() };
            assert_eq!(segments[0].range, None, "{range}");
        }
    }
}
