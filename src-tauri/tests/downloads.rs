//! The download manager against a real HTTP server on this machine that drops
//! connections, ignores ranges or sends error pages.

use async_trait::async_trait;
use parking_lot::Mutex;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use undertone_lib::audio::source::Locator;
use undertone_lib::downloads::manager::{DownloadManager, DownloadNotice, Parts};
use undertone_lib::downloads::metadata::MetadataLookup;
use undertone_lib::downloads::queue::{self, Status};
use undertone_lib::error::{Error, Result};
use undertone_lib::library::artwork::ArtworkCache;
use undertone_lib::library::{Database, tracks};
use undertone_lib::model::Track;
use undertone_lib::net::Net;
use undertone_lib::providers::Registry;
use undertone_lib::providers::traits::*;
use undertone_lib::settings::store::SettingsStore;

/// A one-second WAV file, padded with extra samples up to `size`.
fn wav(size: usize) -> Vec<u8> {
    let data = (size - 44) / 4 * 4;
    let mut out = Vec::with_capacity(size);
    out.extend(b"RIFF");
    out.extend((36 + data as u32).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    out.extend(44_100u32.to_le_bytes());
    out.extend(176_400u32.to_le_bytes());
    out.extend(b"\x04\0\x10\0data");
    out.extend((data as u32).to_le_bytes());
    out.extend((0..data).map(|i| (i * 7 % 251) as u8));
    out
}

#[derive(Clone, Copy)]
struct Behaviour {
    /// Cut each connection after this many body bytes.
    cut_after: usize,
    ranges: bool,
    /// Wait between blocks, to leave time for pausing.
    slow: bool,
}

struct Server {
    address: String,
    /// The `Range` header of every request.
    seen: Arc<Mutex<Vec<Option<String>>>>,
}

fn serve(body: Vec<u8>, behaviour: Behaviour) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/file", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (body, log) = (body.clone(), log.clone());
            std::thread::spawn(move || {
                let _ = answer(stream, &body, behaviour, &log);
            });
        }
    });
    Server { address, seen }
}

fn answer(mut s: TcpStream, body: &[u8], b: Behaviour, log: &Mutex<Vec<Option<String>>>) -> std::io::Result<()> {
    let mut head = Vec::new();
    let mut byte = [0u8];
    while !head.ends_with(b"\r\n\r\n") {
        s.read_exact(&mut byte)?;
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).to_lowercase();
    let range = head.lines().find_map(|l| l.strip_prefix("range: ")).map(str::to_owned);
    log.lock().push(range.clone());
    let start = range
        .filter(|_| b.ranges)
        .and_then(|r| r.strip_prefix("bytes=")?.trim_end_matches('-').parse::<usize>().ok());
    let from = start.unwrap_or(0).min(body.len());
    let status = match start {
        Some(_) => format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{}", body.len() - 1, body.len()),
        None => "200 OK".to_owned(),
    };
    write!(s, "HTTP/1.1 {status}\r\nETag: \"v1\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len() - from)?;
    for block in body[from..(from + b.cut_after).min(body.len())].chunks(16 * 1024) {
        s.write_all(block)?;
        if b.slow {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    s.flush()
}

static INFO: ProviderInfo = ProviderInfo {
    id: "test",
    name: "Test source",
    description: "",
    homepage: "",
    capabilities: Capabilities { search: &[], playback: "full", downloads: true, discover: false, albums: false },
    credentials: &[],
    setup_url: None,
    enabled_by_default: true,
    terms: &[],
    offline: false,
};

struct Source {
    url: Mutex<Option<String>>,
}

#[async_trait]
impl Provider for Source {
    fn info(&self) -> &'static ProviderInfo {
        &INFO
    }
    async fn search(&self, _: &SearchRequest) -> Result<SearchResults> {
        Ok(SearchResults::default())
    }
    async fn resolve(&self, _: &Track) -> Result<Locator> {
        unreachable!()
    }
    async fn downloads(&self, _: &Track) -> Result<Vec<DownloadOption>> {
        let url = self.url.lock().clone().ok_or_else(|| Error::NotAllowed("Not permitted.".into()))?;
        Ok(vec![DownloadOption {
            id: "wav".into(),
            format: "WAV".into(),
            extension: "wav".into(),
            lossless: true,
            bitrate_kbps: None,
            size: None,
            url,
        }])
    }
}

struct Setup {
    dir: tempfile::TempDir,
    runtime: tokio::runtime::Runtime,
    db: Arc<Database>,
    manager: Arc<DownloadManager>,
    source: Arc<Source>,
    notices: Arc<Mutex<Vec<DownloadNotice>>>,
}

fn setup(url: Option<&str>) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let db = Arc::new(Database::open(&dir.path().join("t.db")).unwrap());
    let net = Arc::new(Net::default());
    net.allow_local_addresses();
    let settings = Arc::new(SettingsStore::load(dir.path().join("s.toml")));
    // Tests must not depend on the internet.
    settings.patch(serde_json::json!({ "downloads": { "fetchMetadata": false, "embedArtwork": false } })).unwrap();
    let source = Arc::new(Source { url: Mutex::new(url.map(str::to_owned)) });
    let registry = Arc::new(Registry::with_providers(vec![source.clone()], db.clone(), net.clone()));
    let partial = dir.path().join("partial");
    let art = dir.path().join("art");
    std::fs::create_dir_all(&partial).unwrap();
    std::fs::create_dir_all(&art).unwrap();
    let notices = Arc::new(Mutex::new(Vec::new()));
    let log = notices.clone();
    let manager = DownloadManager::new(Parts {
        db: db.clone(),
        net: net.clone(),
        registry,
        settings,
        artwork: Arc::new(ArtworkCache::new(art)),
        lookup: Arc::new(MetadataLookup::new(net)),
        partial,
        default_dir: dir.path().join("Music"),
        runtime: runtime.handle().clone(),
        notify: Arc::new(move |n| log.lock().push(n)),
    });
    Setup { dir, runtime, db, manager, source, notices }
}

fn track() -> Track {
    Track {
        provider: "test".into(),
        provider_ref: "1".into(),
        title: "Song: One".into(),
        artist: "Band".into(),
        album: "Album".into(),
        track_no: Some(3),
        downloadable: true,
        ..Default::default()
    }
}

impl Setup {
    fn wait(&self, id: i64, wanted: Status) -> queue::Download {
        let start = Instant::now();
        loop {
            let d = queue::get(&self.db, id).unwrap().unwrap();
            if d.status == wanted {
                return d;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "still {:?}: {:?}", d.status, d.error);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn partial_files(&self) -> Vec<PathBuf> {
        std::fs::read_dir(self.dir.path().join("partial")).unwrap().flatten().map(|e| e.path()).collect()
    }
}

/// The samples, ignoring the tags added after them.
fn assert_same_audio(path: &std::path::Path, original: &[u8]) {
    let bytes = std::fs::read(path).unwrap();
    let at = bytes.windows(4).position(|w| w == b"data").unwrap();
    assert!(bytes[at + 8..].starts_with(&original[44..]), "the audio was changed");
}

#[test]
fn a_dropped_connection_continues_where_it_stopped() {
    let body = wav(900_000);
    let server = serve(body.clone(), Behaviour { cut_after: 400_000, ranges: true, slow: false });
    let s = setup(Some(&server.address));
    assert_eq!(s.manager.add(&[track()], None).unwrap(), 1);
    let done = s.wait(1, Status::Done);

    let path = done.path.unwrap();
    assert!(path.ends_with("Music/Band/Album/03 - Song_ One.wav"), "{}", path.display());
    assert_same_audio(&path, &body);
    assert!(done.lossless);
    let ranges = server.seen.lock().clone();
    assert_eq!(ranges.len(), 3);
    assert_eq!(ranges[0], None);
    assert!(ranges[1].is_some() && ranges[2].is_some(), "{ranges:?}");
    assert!(s.partial_files().is_empty());

    // It is now a normal library track with its tags filled in.
    let id = s.notices.lock().iter().find_map(|n| match n {
        DownloadNotice::Finished { track_id, .. } => Some(*track_id),
        _ => None,
    });
    let t = tracks::get(&s.db, id.unwrap()).unwrap().unwrap();
    assert_eq!((t.title.as_str(), t.artist.as_str(), t.track_no), ("Song: One", "Band", Some(3)));
    assert!(t.in_library);
}

#[test]
fn servers_without_ranges_start_over_cleanly() {
    let body = wav(300_000);
    let server = serve(body.clone(), Behaviour { cut_after: 200_000, ranges: false, slow: false });
    let s = setup(Some(&server.address));
    s.manager.add(&[track()], None).unwrap();
    // It can never finish; what matters is that no mixed-up file appears.
    std::thread::sleep(Duration::from_millis(2500));
    assert!(!s.dir.path().join("Music").exists());
    s.manager.remove(1).unwrap();
}

#[test]
fn pausing_keeps_the_data_and_resuming_uses_it() {
    let body = wav(3_000_000);
    let server = serve(body.clone(), Behaviour { cut_after: usize::MAX / 2, ranges: true, slow: true });
    let s = setup(Some(&server.address));
    s.manager.add(&[track()], None).unwrap();
    while !s.notices.lock().iter().any(|n| matches!(n, DownloadNotice::Progress { .. })) {
        std::thread::sleep(Duration::from_millis(5));
    }
    s.manager.pause(1).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    let kept = std::fs::metadata(&s.partial_files()[0]).unwrap().len();
    assert!(kept > 0 && kept < body.len() as u64, "{kept}");
    assert_eq!(server.seen.lock().len(), 1);

    s.manager.resume(1).unwrap();
    let done = s.wait(1, Status::Done);
    assert_same_audio(&done.path.unwrap(), &body);
    assert_eq!(server.seen.lock()[1].as_deref(), Some(format!("bytes={kept}-").as_str()));
}

#[test]
fn removing_a_running_download_deletes_its_data() {
    let server = serve(wav(3_000_000), Behaviour { cut_after: usize::MAX / 2, ranges: true, slow: true });
    let s = setup(Some(&server.address));
    s.manager.add(&[track()], None).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    s.manager.remove(1).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(s.partial_files().is_empty());
    assert!(queue::get(&s.db, 1).unwrap().is_none());
}

#[test]
fn error_pages_are_not_saved_as_music() {
    let server = serve(b"<html>Please log in</html>".to_vec(), Behaviour { cut_after: 9999, ranges: true, slow: false });
    let s = setup(Some(&server.address));
    s.manager.add(&[track()], None).unwrap();
    let failed = s.wait(1, Status::Failed);
    assert!(failed.error.unwrap().contains("not music"));
    assert!(s.partial_files().is_empty());
    // A second try works once the server behaves.
    let good = wav(50_000);
    *s.source.url.lock() =
        Some(serve(good, Behaviour { cut_after: 99_999_999, ranges: true, slow: false }).address);
    s.manager.resume(1).unwrap();
    s.wait(1, Status::Done);
}

#[test]
fn nothing_is_downloaded_without_permission() {
    let s = setup(None);
    let mut t = track();
    t.downloadable = false;
    assert!(matches!(s.manager.add(&[t], None), Err(Error::NotAllowed(_))));
    // Permission is asked again at the moment of downloading.
    s.manager.add(&[track()], None).unwrap();
    assert_eq!(s.wait(1, Status::Failed).error.as_deref(), Some("Not permitted."));
}

#[test]
fn an_interrupted_session_continues() {
    let body = wav(100_000);
    let server = serve(body.clone(), Behaviour { cut_after: usize::MAX / 2, ranges: true, slow: false });
    let s = setup(Some(&server.address));
    // As a crash would leave it: marked running, with half a file.
    queue::add(&s.db, &track(), None).unwrap();
    queue::set_status(&s.db, 1, Status::Running, None).unwrap();
    std::fs::write(s.dir.path().join("partial/1.part"), &body[..40_000]).unwrap();
    std::fs::write(s.dir.path().join("partial/99.part"), b"orphan").unwrap();
    s.manager.resume_session().unwrap();
    let done = s.wait(1, Status::Done);
    assert_same_audio(&done.path.unwrap(), &body);
    assert_eq!(server.seen.lock()[0].as_deref(), Some("bytes=40000-"));
    assert!(s.partial_files().is_empty());
    drop(s.runtime);
}
