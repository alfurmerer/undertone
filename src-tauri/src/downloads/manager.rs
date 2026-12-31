//! Runs the download queue: a few transfers at a time, resumable, retried
//! when the network fails, then tagged and filed into the library.

use super::metadata::MetadataLookup;
use super::queue::{self, Download, Status, Transfer};
use crate::error::{Error, Result, blocking};
use crate::library::artwork::{ArtworkCache, decode};
use crate::library::tags::{self, CoverEdit, TagEdit};
use crate::library::{Database, scanner};
use crate::model::Track;
use crate::net::{Net, content_start};
use crate::providers::Registry;
use crate::providers::traits::DownloadOption;
use crate::settings::config::PreferredFormat;
use crate::settings::store::SettingsStore;
use crate::system::filesystem::{TemplateFields, render_template, unique_path};
use futures_util::StreamExt;
use parking_lot::Mutex;
use reqwest::{StatusCode, header};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

/// Ten hours of the best studio quality fit in this.
const MAX_FILE: u64 = 16 * 1024 * 1024 * 1024;
const RETRIES: u32 = 5;
const PROGRESS_EVERY: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DownloadNotice {
    /// The list or the state of an entry changed.
    Changed,
    #[serde(rename_all = "camelCase")]
    Progress { id: i64, received: u64, total: Option<u64>, bytes_per_sec: u64 },
    /// A file was added to the library.
    #[serde(rename_all = "camelCase")]
    Finished { id: i64, track_id: i64, title: String },
}

type Notify = Arc<dyn Fn(DownloadNotice) + Send + Sync>;

pub struct DownloadManager {
    db: Arc<Database>,
    net: Arc<Net>,
    registry: Arc<Registry>,
    settings: Arc<SettingsStore>,
    artwork: Arc<ArtworkCache>,
    lookup: Arc<MetadataLookup>,
    partial: PathBuf,
    /// Where music goes when the user has not chosen a folder.
    default_dir: PathBuf,
    runtime: Handle,
    notify: Notify,
    running: Mutex<HashMap<i64, CancellationToken>>,
}

pub struct Parts {
    pub db: Arc<Database>,
    pub net: Arc<Net>,
    pub registry: Arc<Registry>,
    pub settings: Arc<SettingsStore>,
    pub artwork: Arc<ArtworkCache>,
    pub lookup: Arc<MetadataLookup>,
    pub partial: PathBuf,
    pub default_dir: PathBuf,
    pub runtime: Handle,
    pub notify: Notify,
}

impl DownloadManager {
    pub fn new(p: Parts) -> Arc<Self> {
        Arc::new(Self {
            db: p.db,
            net: p.net,
            registry: p.registry,
            settings: p.settings,
            artwork: p.artwork,
            lookup: p.lookup,
            partial: p.partial,
            default_dir: p.default_dir,
            runtime: p.runtime,
            notify: p.notify,
            running: Mutex::default(),
        })
    }

    /// Picks up where the last session stopped.
    pub fn resume_session(self: &Arc<Self>) -> Result<()> {
        queue::move_all(&self.db, &[Status::Running], Status::Queued)?;
        self.sweep_partial()?;
        self.fill();
        Ok(())
    }

    /// Deletes leftovers of downloads that no longer exist.
    fn sweep_partial(&self) -> Result<()> {
        let known = queue::unfinished_ids(&self.db)?;
        for entry in std::fs::read_dir(&self.partial)?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let id = name.split('.').next().and_then(|n| n.parse::<i64>().ok());
            if id.is_some_and(|id| !known.contains(&id)) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        Ok(())
    }

    pub fn directory(&self) -> PathBuf {
        let chosen = self.settings.get().downloads.directory.clone();
        if chosen.as_os_str().is_empty() { self.default_dir.clone() } else { chosen }
    }

    /// Queues tracks and returns how many were added. Tracks that may not be
    /// downloaded, or already are in the queue, are left out.
    pub fn add(self: &Arc<Self>, tracks: &[Track], option_id: Option<&str>) -> Result<usize> {
        let allowed: Vec<&Track> = tracks.iter().filter(|t| t.downloadable).collect();
        if allowed.is_empty() {
            return Err(Error::NotAllowed("The source does not allow downloading this.".into()));
        }
        let mut added = 0;
        for track in allowed {
            added += queue::add(&self.db, track, option_id)?.is_some() as usize;
        }
        self.changed();
        self.fill();
        Ok(added)
    }

    pub fn pause(&self, id: i64) -> Result<()> {
        if queue::move_one(&self.db, id, &[Status::Queued, Status::Running], Status::Paused)? {
            self.stop(id);
        }
        self.changed();
        Ok(())
    }

    /// Continues a paused download or tries a failed one again.
    pub fn resume(self: &Arc<Self>, id: i64) -> Result<()> {
        queue::move_one(&self.db, id, &[Status::Paused, Status::Failed], Status::Queued)?;
        self.changed();
        self.fill();
        Ok(())
    }

    pub fn pause_all(&self) -> Result<()> {
        queue::move_all(&self.db, &[Status::Queued, Status::Running], Status::Paused)?;
        for token in self.running.lock().values() {
            token.cancel();
        }
        self.changed();
        Ok(())
    }

    pub fn resume_all(self: &Arc<Self>) -> Result<()> {
        queue::move_all(&self.db, &[Status::Paused, Status::Failed], Status::Queued)?;
        self.changed();
        self.fill();
        Ok(())
    }

    /// Takes an entry off the list. Finished files stay where they are.
    pub fn remove(&self, id: i64) -> Result<()> {
        queue::remove(&self.db, id)?;
        if !self.stop(id) {
            let _ = std::fs::remove_file(self.part_file(id));
        }
        self.changed();
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        queue::clear_history(&self.db)?;
        self.changed();
        Ok(())
    }

    fn stop(&self, id: i64) -> bool {
        self.running.lock().get(&id).inspect(|t| t.cancel()).is_some()
    }

    fn changed(&self) {
        (self.notify)(DownloadNotice::Changed);
    }

    fn part_file(&self, id: i64) -> PathBuf {
        self.partial.join(format!("{id}.part"))
    }

    /// Starts waiting downloads until the limit is reached.
    pub fn fill(self: &Arc<Self>) {
        if self.net.is_local_only() {
            return;
        }
        let limit = self.settings.get().downloads.max_concurrent;
        let mut running = self.running.lock();
        // Entries still winding down after a pause must not be started twice.
        let waiting = match queue::next(&self.db, limit + running.len()) {
            Ok(waiting) => waiting,
            Err(e) => return tracing::error!("download queue: {e}"),
        };
        let mut started = false;
        for download in waiting {
            if running.len() >= limit {
                break;
            }
            if running.contains_key(&download.id) {
                continue;
            }
            if let Err(e) = queue::set_status(&self.db, download.id, Status::Running, None) {
                return tracing::error!("download queue: {e}");
            }
            let token = CancellationToken::new();
            running.insert(download.id, token.clone());
            self.runtime.spawn(self.clone().run(download, token));
            started = true;
        }
        drop(running);
        if started {
            self.changed();
        }
    }

    async fn run(self: Arc<Self>, download: Download, token: CancellationToken) {
        let id = download.id;
        let outcome = tokio::select! {
            _ = token.cancelled() => None,
            result = self.transfer(&download) => Some(result),
        };
        let outcome = match outcome {
            // Filing is quick and must not stop halfway, so it ignores pauses.
            Some(Ok((option, extension))) => Some(self.file(&download, &option, &extension).await),
            Some(Err(e)) => Some(Err(e)),
            None => None,
        };
        self.running.lock().remove(&id);
        match outcome {
            Some(Ok(track_id)) => {
                (self.notify)(DownloadNotice::Finished { id, track_id, title: download.track.title.clone() });
            }
            Some(Err(e)) => {
                tracing::warn!("download {id} failed: {e}");
                let _ = queue::set_status(&self.db, id, Status::Failed, Some(&e.to_string()));
            }
            None => {
                // Paused, or removed from the list altogether.
                if matches!(queue::get(&self.db, id), Ok(None)) {
                    let _ = std::fs::remove_file(self.part_file(id));
                }
            }
        }
        self.changed();
        self.fill();
    }

    /// Fetches the file into `<id>.part`, continuing an earlier attempt.
    async fn transfer(&self, download: &Download) -> Result<(DownloadOption, String)> {
        // Always asks the source again: permission can be withdrawn and
        // addresses expire.
        let provider = self.registry.get(&download.track.provider)?;
        let options = provider.downloads(&download.track).await?;
        let preferred = self.settings.get().downloads.preferred_format;
        let option = choose(&options, download.option_id.as_deref(), preferred)
            .ok_or_else(|| Error::NotAllowed("The source offers no file for this track.".into()))?
            .clone();

        let path = self.part_file(download.id);
        // A different format than last time cannot be continued.
        if !download.format.is_empty() && download.format != option.format {
            let _ = tokio::fs::remove_file(&path).await;
        }
        let mut failures = 0;
        let mut etag = download.etag.clone();
        loop {
            let before = file_len(&path).await;
            match self.attempt(download.id, &option, &path, &mut etag).await {
                Ok(()) => break,
                Err(e) if e.is_transient() => {
                    // Progress means the server is fine and the line is not.
                    failures = if file_len(&path).await > before { 1 } else { failures + 1 };
                    if failures > RETRIES {
                        return Err(e);
                    }
                    tracing::info!("download {} will retry: {e}", download.id);
                    tokio::time::sleep(Duration::from_millis(500 << failures)).await;
                }
                Err(e) => return Err(e),
            }
        }
        let extension = {
            let path = path.clone();
            let claimed = option.extension.clone();
            blocking(move || sniff(&path, &claimed)).await
        };
        match extension {
            Ok(extension) => Ok((option, extension)),
            Err(e) => {
                let _ = tokio::fs::remove_file(&path).await;
                Err(e)
            }
        }
    }

    async fn attempt(&self, id: i64, option: &DownloadOption, path: &Path, etag: &mut Option<String>) -> Result<()> {
        let mut have = file_len(path).await;
        let mut request = self.net.get_public(&option.url)?;
        if have > 0 {
            request = request.header(header::RANGE, format!("bytes={have}-"));
            if let Some(tag) = etag.as_deref() {
                // If the file changed on the server, start over instead of mixing two.
                request = request.header(header::IF_RANGE, tag);
            }
        }
        let response = request.send().await?;
        match response.status() {
            StatusCode::PARTIAL_CONTENT if content_start(&response) == Some(have) => {}
            StatusCode::RANGE_NOT_SATISFIABLE => {
                // Either all of it is here already or the file is another one.
                let complete = response
                    .headers()
                    .get(header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok()?.rsplit('/').next()?.parse::<u64>().ok())
                    == Some(have);
                if complete && have > 0 {
                    return Ok(());
                }
                tokio::fs::remove_file(path).await?;
                return Err(Error::Network("the file changed on the server".into()));
            }
            StatusCode::NOT_FOUND | StatusCode::GONE => return Err(Error::NotFound("The file".into())),
            StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => {
                return Err(Error::NotAllowed("The source refused this download.".into()));
            }
            s if s.is_success() => have = 0,
            s => return Err(Error::Network(format!("the server answered {s}"))),
        }

        let total = response.content_length().map(|n| n + have).filter(|n| *n > 0).or(option.size);
        *etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            // Weak tags do not promise identical bytes.
            .filter(|t| !t.starts_with("W/"))
            .map(str::to_owned);
        let exact = response.content_length().is_some();
        let info = |received| Transfer {
            format: &option.format,
            lossless: option.lossless,
            received,
            total,
            etag: etag.as_deref(),
        };
        queue::set_transfer(&self.db, id, &info(have))?;

        let mut file = tokio::fs::OpenOptions::new().create(true).write(true).truncate(false).open(path).await?;
        file.set_len(have).await?;
        tokio::io::AsyncSeekExt::seek(&mut file, std::io::SeekFrom::End(0)).await?;
        let mut file = tokio::io::BufWriter::with_capacity(256 * 1024, file);

        let mut stream = response.bytes_stream();
        let (mut last, mut last_bytes) = (Instant::now(), have);
        let result: Result<()> = loop {
            match stream.next().await {
                Some(Ok(bytes)) => {
                    if let Err(e) = file.write_all(&bytes).await {
                        break Err(e.into());
                    }
                    have += bytes.len() as u64;
                    if have > MAX_FILE {
                        break Err(Error::Invalid("The file is far larger than any recording, so the download was stopped.".into()));
                    }
                    let since = last.elapsed();
                    if since >= PROGRESS_EVERY {
                        let speed = (have - last_bytes) as f64 / since.as_secs_f64();
                        (last, last_bytes) = (Instant::now(), have);
                        (self.notify)(DownloadNotice::Progress { id, received: have, total, bytes_per_sec: speed as u64 });
                    }
                }
                Some(Err(e)) => break Err(e.into()),
                None => break Ok(()),
            }
        };
        // Keep what arrived even after a failure; the next attempt continues there.
        file.flush().await?;
        queue::set_transfer(&self.db, id, &info(have))?;
        result?;
        match total {
            Some(total) if exact && have < total => Err(Error::Network("the connection ended early".into())),
            _ => Ok(()),
        }
    }

    /// Completes the tags, moves the file into place and adds it to the library.
    async fn file(&self, download: &Download, option: &DownloadOption, extension: &str) -> Result<i64> {
        let settings = self.settings.get();
        let part = self.part_file(download.id);
        // Tag libraries recognise files by extension.
        let staged = part.with_file_name(format!("{}.{extension}", download.id));
        tokio::fs::rename(&part, &staged).await?;

        let existing = {
            let staged = staged.clone();
            blocking(move || {
                let tags = tags::read(&staged).track;
                // `read` falls back to the file name, which here is only a number.
                Ok((tags, tags::read_cover(&staged).is_some(), tags::has_title(&staged)))
            })
            .await?
        };
        let (tagged, has_cover, has_title) = existing;
        let wanted = &download.track;
        let pick = |have: &str, offer: &str| (have.is_empty() && !offer.is_empty()).then(|| offer.to_owned());
        let mut edit = TagEdit {
            title: if has_title { None } else { Some(wanted.title.clone()) },
            artist: pick(&tagged.artist, &wanted.artist),
            album: pick(&tagged.album, &wanted.album),
            album_artist: pick(&tagged.album_artist, &wanted.album_artist),
            genre: pick(&tagged.genre, &wanted.genre),
            release_date: tagged.year.or(wanted.year).filter(|_| tagged.year.is_none()).map(|y| y.to_string()),
            track_no: wanted.track_no.filter(|_| tagged.track_no.is_none()),
            disc_no: wanted.disc_no.filter(|_| tagged.disc_no.is_none()),
        };

        let mut cover_url = wanted.art.clone().filter(|u| u.starts_with("https://"));
        if settings.downloads.fetch_metadata && tagged.album.is_empty() && edit.album.is_none() {
            let title = edit.title.as_deref().unwrap_or(&tagged.title);
            let artist = edit.artist.as_deref().unwrap_or(&tagged.artist);
            let duration = tagged.duration_ms.or(wanted.duration_ms);
            // The lookup is a bonus; the download succeeds without it.
            if let Ok(Some(m)) = self.lookup.confident(title, artist, duration).await {
                edit.album = Some(m.album);
                edit.album_artist = pick(&tagged.album_artist, &m.album_artist);
                edit.track_no = edit.track_no.or(m.track_no.filter(|_| tagged.track_no.is_none()));
                if tagged.genre.is_empty() && edit.genre.is_none() {
                    edit.genre = Some(m.genre).filter(|g| !g.is_empty());
                }
                if tagged.year.is_none() && !m.release_date.is_empty() {
                    edit.release_date = Some(m.release_date);
                }
                cover_url = cover_url.or(Some(m.cover_url));
            }
        }
        let mut cover = CoverEdit::Keep;
        if settings.downloads.embed_artwork
            && !has_cover
            && let Some(url) = cover_url
            && let Ok(Some(picture)) = self.lookup.picture(&url).await
        {
            // So is the cover.
            match as_jpeg_or_png(picture) {
                Ok(picture) => cover = CoverEdit::Replace(picture),
                Err(e) => tracing::warn!("cover skipped: {e}"),
            }
        }

        let directory = self.directory();
        let (db, artwork) = (self.db.clone(), self.artwork.clone());
        let (id, format, lossless) = (download.id, option.format.clone(), option.lossless);
        let result = {
            let staged = staged.clone();
            let extension = extension.to_owned();
            let template = settings.downloads.template.clone();
            blocking(move || {
                // Music whose tags cannot be written is still worth keeping.
                if let Err(e) = tags::write(&staged, &edit, cover) {
                    tracing::warn!("download {id}: {e}");
                }
                let t = tags::read(&staged).track;
                let fields = TemplateFields {
                    artist: t.artist,
                    album_artist: t.album_artist,
                    album: t.album,
                    title: edit.title.filter(|_| !has_title).unwrap_or(t.title),
                    track: t.track_no,
                    disc: t.disc_no,
                    year: t.year,
                    genre: t.genre,
                };
                let mut name = render_template(&template, &fields).into_os_string();
                name.push(format!(".{extension}"));
                let target = unique_path(directory.join(name));
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                move_file(&staged, &target)?;
                let size = std::fs::metadata(&target)?.len();
                let track_id = scanner::add_file(&db, &artwork, &target)?;
                // Trust the bytes over the source's label.
                let (format, lossless) = match claimed_matches(&format, &extension) {
                    true => (format, lossless),
                    false => (t.codec.clone(), matches!(t.codec.as_str(), "FLAC" | "WAV" | "ALAC" | "AIFF")),
                };
                queue::finish(&db, id, &target.to_string_lossy(), &format, lossless, size)?;
                Ok(track_id)
            })
            .await
        };
        if result.is_err() {
            // Back to its old name, so that a retry does not fetch it again.
            let _ = tokio::fs::rename(&staged, &part).await;
        }
        result
    }
}

async fn file_len(path: &Path) -> u64 {
    tokio::fs::metadata(path).await.map_or(0, |m| m.len())
}

/// The format to fetch. Lossless means a real lossless file from the source;
/// nothing is ever converted.
fn choose<'a>(
    options: &'a [DownloadOption],
    wanted: Option<&str>,
    preferred: PreferredFormat,
) -> Option<&'a DownloadOption> {
    if let Some(option) = wanted.and_then(|id| options.iter().find(|o| o.id == id)) {
        return Some(option);
    }
    let bitrate = |o: &DownloadOption| o.bitrate_kbps.unwrap_or(0);
    let best_lossy = || options.iter().filter(|o| !o.lossless).max_by_key(|o| bitrate(o));
    let by_format = |name: &str| options.iter().filter(|o| o.format == name).max_by_key(|o| bitrate(o));
    match preferred {
        PreferredFormat::Lossless => by_format("FLAC").or_else(|| options.iter().find(|o| o.lossless)).or_else(best_lossy),
        PreferredFormat::Mp3 => by_format("MP3").or_else(best_lossy),
        PreferredFormat::Ogg => by_format("Vorbis").or_else(|| by_format("Opus")).or_else(best_lossy),
        PreferredFormat::Smallest => options.iter().min_by_key(|o| (o.lossless, o.size.unwrap_or(u64::MAX), bitrate(o))),
    }
    .or(options.first())
}

/// Checks that audio arrived, not an error page, and names its real type.
fn sniff(path: &Path, claimed: &str) -> Result<String> {
    use std::io::Read;
    let mut head = Vec::with_capacity(512);
    std::fs::File::open(path)?.take(512).read_to_end(&mut head)?;
    let kind = match head.as_slice() {
        [b'f', b'L', b'a', b'C', ..] => "flac",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => "wav",
        [b'O', b'g', b'g', b'S', ..] if head.windows(8).any(|w| w == b"OpusHead") => "opus",
        [b'O', b'g', b'g', b'S', ..] => "ogg",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "m4a",
        [b'I', b'D', b'3', ..] if matches!(claimed, "flac" | "aac") => claimed,
        [b'I', b'D', b'3', ..] => "mp3",
        [0xFF, b, ..] if b & 0xF6 == 0xF0 => "aac",
        [0xFF, b, ..] if b & 0xE0 == 0xE0 => "mp3",
        // Some MP3 files start with padding; trust the source unless it is text.
        [0, ..] if claimed == "mp3" => "mp3",
        _ => {
            return Err(Error::Invalid("The server sent something that is not music. Try again later.".into()));
        }
    };
    Ok(kind.to_owned())
}

fn claimed_matches(format: &str, extension: &str) -> bool {
    matches!(
        (format, extension),
        ("FLAC", "flac") | ("WAV", "wav") | ("MP3", "mp3") | ("Vorbis", "ogg") | ("Opus", "opus") | ("AAC", "m4a" | "aac")
    )
}

/// Tags can only hold JPEG and PNG pictures.
fn as_jpeg_or_png(bytes: Vec<u8>) -> Result<Vec<u8>> {
    use image::ImageFormat;
    if matches!(image::guess_format(&bytes), Ok(ImageFormat::Jpeg | ImageFormat::Png)) {
        return Ok(bytes);
    }
    let picture = decode(&bytes)?.to_rgb8();
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, ImageFormat::Jpeg).map_err(|e| Error::Internal(e.to_string()))?;
    Ok(out.into_inner())
}

/// A rename where possible; a copy when the music folder is on another drive.
fn move_file(from: &Path, to: &Path) -> Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if let Err(e) = std::fs::copy(from, to) {
        let _ = std::fs::remove_file(to);
        return Err(e.into());
    }
    std::fs::remove_file(from)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(format: &str, lossless: bool, kbps: u32, size: u64) -> DownloadOption {
        DownloadOption {
            id: format!("{format}{kbps}"),
            format: format.into(),
            extension: String::new(),
            lossless,
            bitrate_kbps: Some(kbps),
            size: Some(size),
            url: String::new(),
        }
    }

    #[test]
    fn formats_follow_the_preference() {
        let all = [option("WAV", true, 1411, 90), option("FLAC", true, 800, 50), option("MP3", false, 64, 5), option("MP3", false, 320, 20), option("Vorbis", false, 96, 9)];
        let id = |p| choose(&all, None, p).unwrap().id.clone();
        assert_eq!(id(PreferredFormat::Lossless), "FLAC800");
        assert_eq!(id(PreferredFormat::Mp3), "MP3320");
        assert_eq!(id(PreferredFormat::Ogg), "Vorbis96");
        assert_eq!(id(PreferredFormat::Smallest), "MP364");
        assert_eq!(choose(&all, Some("WAV1411"), PreferredFormat::Mp3).unwrap().id, "WAV1411");
        // Without a lossless file the best lossy one is used, as what it is.
        assert_eq!(choose(&all[2..], None, PreferredFormat::Lossless).unwrap().id, "MP3320");
    }

    #[test]
    fn the_real_file_type_is_detected() {
        let dir = tempfile::tempdir().unwrap();
        let check = |bytes: &[u8], claimed: &str| {
            let p = dir.path().join("x");
            std::fs::write(&p, bytes).unwrap();
            sniff(&p, claimed).ok()
        };
        assert_eq!(check(b"fLaC....", "mp3").as_deref(), Some("flac"));
        assert_eq!(check(b"ID3\x04....", "mp3").as_deref(), Some("mp3"));
        assert_eq!(check(&[0xFF, 0xFB, 0x90, 0], "flac").as_deref(), Some("mp3"));
        assert_eq!(check(&[0xFF, 0xF1, 0x50, 0], "aac").as_deref(), Some("aac"));
        assert_eq!(check(b"<!DOCTYPE html>", "mp3"), None);
        assert_eq!(check(b"{\"error\":1}", "mp3"), None);
    }
}
