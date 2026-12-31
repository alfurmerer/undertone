//! Reading and writing tags (ID3, FLAC/Vorbis comments, MP4 atoms).

use super::tracks::ScannedFile;
use crate::error::{Error, Result};
use crate::model::{LOCAL, ReplayGain, Track};
use crate::system::filesystem::read_file;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{FileType, TaggedFile};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag};
use serde::{Deserialize, Serialize};
use std::path::Path;

fn open(path: &Path, read_cover: bool) -> Result<TaggedFile> {
    let options = ParseOptions::new().read_cover_art(read_cover);
    Probe::open(path)
        .map_err(|e| Error::Tags(e.to_string()))?
        .options(options)
        .guess_file_type()?
        .read()
        .map_err(|e| Error::Tags(e.to_string()))
}

fn best_tag(file: &TaggedFile) -> Option<&Tag> {
    file.primary_tag().filter(|t| !t.is_empty()).or_else(|| file.first_tag())
}

fn codec_name(file: &TaggedFile) -> &'static str {
    match file.file_type() {
        FileType::Flac => "FLAC",
        FileType::Mpeg => "MP3",
        FileType::Wav => "WAV",
        FileType::Aiff => "AIFF",
        FileType::Aac => "AAC",
        FileType::Opus => "Opus",
        FileType::Vorbis => "Vorbis",
        // Only lossless audio in an MP4 container has a bit depth.
        FileType::Mp4 if file.properties().bit_depth().is_some_and(|b| b > 0) => "ALAC",
        FileType::Mp4 => "AAC",
        _ => "",
    }
}

/// Reads everything except cover art. Files with unreadable tags still get an
/// entry named after the file, so nothing silently goes missing.
pub fn read(path: &Path) -> ScannedFile {
    let mut track = nameless(path);
    let mut replay_gain = ReplayGain::default();

    match open(path, false) {
        Ok(file) => {
            let p = file.properties();
            track.duration_ms = Some(p.duration().as_millis() as i64).filter(|&d| d > 0);
            track.bitrate_kbps = p.audio_bitrate().or(p.overall_bitrate()).filter(|&b| b > 0);
            track.sample_rate = p.sample_rate();
            track.bit_depth = p.bit_depth().map(u32::from).filter(|&b| b > 0);
            track.channels = p.channels().map(u32::from);
            track.codec = codec_name(&file).into();
            if let Some(tag) = best_tag(&file) {
                fill_from_tag(&mut track, tag);
                replay_gain = read_replay_gain(tag);
            }
        }
        Err(e) => tracing::warn!(path = %path.display(), "tags not readable: {e}"),
    }

    fill_from_name(&mut track, path);
    ScannedFile { track, replay_gain, ..Default::default() }
}

/// What the name alone tells about a file.
pub fn unread(path: &Path) -> ScannedFile {
    let mut track = nameless(path);
    fill_from_name(&mut track, path);
    ScannedFile { track, ..Default::default() }
}

fn nameless(path: &Path) -> Track {
    Track {
        provider: LOCAL.into(),
        provider_ref: path.to_string_lossy().into_owned(),
        in_library: true,
        ..Default::default()
    }
}

fn fill_from_name(track: &mut Track, path: &Path) {
    if track.title.is_empty() {
        let (number, title) = title_from_file_name(path);
        track.title = title;
        track.track_no = track.track_no.or(number);
    }
    if track.codec.is_empty() {
        track.codec =
            path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_uppercase();
    }
}

/// Whether the file names its own title, rather than `read` making one up.
pub fn has_title(path: &Path) -> bool {
    open(path, false).is_ok_and(|f| best_tag(&f).and_then(|t| t.title()).is_some_and(|t| !t.trim().is_empty()))
}

fn fill_from_tag(track: &mut Track, tag: &Tag) {
    let text = |key: ItemKey| tag.get_string(key).unwrap_or("").trim().to_owned();
    track.title = tag.title().map(|s| s.trim().to_owned()).unwrap_or_default();
    track.artist = tag.artist().map(|s| s.trim().to_owned()).unwrap_or_default();
    track.album = tag.album().map(|s| s.trim().to_owned()).unwrap_or_default();
    track.album_artist = text(ItemKey::AlbumArtist);
    track.genre = tag.genre().map(|s| s.trim().to_owned()).unwrap_or_default();
    track.track_no = tag.track().filter(|&n| n > 0);
    track.disc_no = tag.disk().filter(|&n| n > 0);
    track.year = [ItemKey::RecordingDate, ItemKey::Year, ItemKey::ReleaseDate, ItemKey::OriginalReleaseDate]
        .into_iter()
        .find_map(|key| tag.get_string(key).and_then(parse_year));
}

fn parse_year(date: &str) -> Option<i32> {
    date.trim().get(..4)?.parse().ok().filter(|y| (1000..=9999).contains(y))
}

fn read_replay_gain(tag: &Tag) -> ReplayGain {
    let number = |key: ItemKey| {
        let text = tag.get_string(key)?.trim();
        let digits = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
        digits.parse::<f32>().ok().filter(|v| v.is_finite())
    };
    ReplayGain {
        track_gain: number(ItemKey::ReplayGainTrackGain),
        track_peak: number(ItemKey::ReplayGainTrackPeak),
        album_gain: number(ItemKey::ReplayGainAlbumGain),
        album_peak: number(ItemKey::ReplayGainAlbumPeak),
    }
}

/// `03 - Some Song.flac` gives `(Some(3), "Some Song")`.
fn title_from_file_name(path: &Path) -> (Option<u32>, String) {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled");
    let digits = stem.chars().take_while(char::is_ascii_digit).count();
    if (1..=3).contains(&digits) {
        let rest = stem[digits..].trim_start_matches([' ', '-', '.', '_']);
        if !rest.is_empty() && rest.len() < stem.len() - digits {
            return (stem[..digits].parse().ok(), rest.to_owned());
        }
    }
    (None, stem.to_owned())
}

/// The front cover, or else the first embedded picture.
pub fn read_cover(path: &Path) -> Option<Vec<u8>> {
    let file = open(path, true).ok()?;
    let pictures = || file.tags().iter().flat_map(|t| t.pictures());
    pictures()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures().next())
        .map(|p| p.data().to_vec())
}

const MAX_LYRICS: u64 = 1024 * 1024;

/// Lyrics stored in the file, or in an `.lrc` or `.txt` file beside it.
pub fn read_lyrics(path: &Path) -> Option<String> {
    for ext in ["lrc", "txt"] {
        if let Ok(bytes) = read_file(&path.with_extension(ext), MAX_LYRICS) {
            return Some(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_owned()).filter(|t| !t.trim().is_empty());
        }
    }
    let file = open(path, false).ok()?;
    file.tags()
        .iter()
        .find_map(|t| t.get_string(ItemKey::Lyrics).or_else(|| t.get_string(ItemKey::UnsyncLyrics)))
        .map(str::to_owned)
        .filter(|t| !t.trim().is_empty())
}

/// New tag values from the metadata editor. `None` leaves a field alone and
/// an empty string or zero clears it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TagEdit {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub release_date: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
}

pub enum CoverEdit {
    Keep,
    Remove,
    Replace(Vec<u8>),
}

/// Like `write`, but never leaves a damaged file behind and does not disturb
/// a player that has the file open: the edit happens on a copy, which then
/// takes the original's place.
pub fn write_replacing(path: &Path, edit: &TagEdit, cover: CoverEdit) -> Result<()> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let dir = path.parent().ok_or_else(|| Error::Invalid("That file has no folder.".into()))?;
    let copy = tempfile::Builder::new()
        .prefix(".undertone-")
        .suffix(&format!(".{ext}"))
        .tempfile_in(dir)?
        .into_temp_path();
    std::fs::copy(path, &copy)?;
    write(&copy, edit, cover)?;
    copy.persist(path).map_err(|e| Error::Io(e.error))
}

pub fn write(path: &Path, edit: &TagEdit, cover: CoverEdit) -> Result<()> {
    if let Some(date) = edit.release_date.as_deref().filter(|d| !d.is_empty())
        && (parse_year(date).is_none() || !date.chars().all(|c| c.is_ascii_digit() || c == '-'))
    {
        return Err(Error::Invalid("Write the date as 2024 or 2024-05-31.".into()));
    }
    let mut file = open(path, true)?;
    let tag_type = file.primary_tag_type();
    if file.primary_tag().is_none() {
        // Start from whatever tag exists, so its other fields survive.
        let mut tag = file.first_tag().cloned().unwrap_or_else(|| Tag::new(tag_type));
        tag.re_map(tag_type);
        file.insert_tag(tag);
    }
    let tag = file
        .primary_tag_mut()
        .ok_or_else(|| Error::Tags("this file type cannot hold tags".into()))?;

    let mut set = |key: ItemKey, value: &Option<String>| {
        if let Some(value) = value {
            tag.remove_key(key);
            if !value.trim().is_empty() {
                tag.insert_text(key, value.trim().to_owned());
            }
        }
    };
    set(ItemKey::TrackTitle, &edit.title);
    set(ItemKey::TrackArtist, &edit.artist);
    set(ItemKey::AlbumTitle, &edit.album);
    set(ItemKey::AlbumArtist, &edit.album_artist);
    set(ItemKey::Genre, &edit.genre);
    if edit.release_date.is_some() {
        set(ItemKey::Year, &Some(String::new()));
        set(ItemKey::RecordingDate, &edit.release_date);
    }
    match edit.track_no {
        Some(0) => tag.remove_track(),
        Some(n) => tag.set_track(n),
        None => {}
    }
    match edit.disc_no {
        Some(0) => tag.remove_disk(),
        Some(n) => tag.set_disk(n),
        None => {}
    }

    if !matches!(cover, CoverEdit::Keep) {
        while !tag.pictures().is_empty() {
            tag.remove_picture(0);
        }
    }
    if let CoverEdit::Replace(data) = cover {
        let mime = match image::guess_format(&data) {
            Ok(image::ImageFormat::Png) => MimeType::Png,
            Ok(image::ImageFormat::Jpeg) => MimeType::Jpeg,
            _ => return Err(Error::Invalid("Choose a JPEG or PNG picture for the cover.".into())),
        };
        tag.push_picture(
            Picture::unchecked(data).pic_type(PictureType::CoverFront).mime_type(mime).build(),
        );
    }

    file.save_to_path(path, WriteOptions::default()).map_err(|e| Error::Tags(e.to_string()))
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::path::Path;

    /// Writes a sine wave as a 16-bit WAV file.
    pub fn sine_wav(path: &Path, seconds: f32, rate: u32, hz: f32) {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..(seconds * rate as f32) as u32 {
            let s = (i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin() * 0.5;
            for _ in 0..2 {
                w.write_sample((s * i16::MAX as f32) as i16).unwrap();
            }
        }
        w.finalize().unwrap();
    }

    pub fn png(rgb: [u8; 3]) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(64, 64, image::Rgb(rgb))
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_give_a_number_and_title() {
        let t = |s: &str| title_from_file_name(Path::new(s));
        assert_eq!(t("03 - Some Song.flac"), (Some(3), "Some Song".into()));
        assert_eq!(t("12. Next.mp3"), (Some(12), "Next".into()));
        assert_eq!(t("1979.mp3"), (None, "1979".into()));
        assert_eq!(t("99 Luftballons.mp3"), (Some(99), "Luftballons".into()));
        assert_eq!(t("7empest.mp3"), (None, "7empest".into()));
    }

    #[test]
    fn edits_survive_a_round_trip_and_clear_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("01 - x.wav");
        test_support::sine_wav(&path, 0.5, 44_100, 440.0);
        let edit = TagEdit {
            title: Some("Title é".into()),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            album_artist: Some("Various".into()),
            genre: Some("Ambient".into()),
            release_date: Some("2021-04-02".into()),
            track_no: Some(7),
            disc_no: Some(2),
        };
        write(&path, &edit, CoverEdit::Replace(test_support::png([200, 30, 30]))).unwrap();
        let t = read(&path).track;
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str()), ("Title é", "Artist", "Album"));
        assert_eq!((t.album_artist.as_str(), t.genre.as_str()), ("Various", "Ambient"));
        assert_eq!((t.year, t.track_no, t.disc_no), (Some(2021), Some(7), Some(2)));
        assert_eq!((t.codec.as_str(), t.sample_rate, t.bit_depth), ("WAV", Some(44_100), Some(16)));
        assert!(read_cover(&path).is_some());

        let clear = TagEdit { genre: Some(String::new()), track_no: Some(0), ..Default::default() };
        write(&path, &clear, CoverEdit::Remove).unwrap();
        let t = read(&path).track;
        assert_eq!((t.genre.as_str(), t.track_no, t.title.as_str()), ("", None, "Title é"));
        assert!(read_cover(&path).is_none());
    }

    #[test]
    fn bad_dates_and_pictures_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.wav");
        test_support::sine_wav(&path, 0.1, 8000, 440.0);
        let edit = TagEdit { release_date: Some("yesterday".into()), ..Default::default() };
        assert!(write(&path, &edit, CoverEdit::Keep).is_err());
        assert!(write(&path, &TagEdit::default(), CoverEdit::Replace(b"not a picture".to_vec())).is_err());
    }
}
