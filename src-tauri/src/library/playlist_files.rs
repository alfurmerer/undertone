//! Playlist import and export: M3U/M3U8, PLS and XSPF in, M3U8 and XSPF out.

use super::database::Database;
use super::{playlists, tracks};
use crate::error::{Error, Result};
use crate::model::{Availability, LOCAL, STREAM, Track};
use quick_xml::events::Event;
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub playlist_id: i64,
    pub name: String,
    pub added: usize,
    /// Entries that match nothing in the library.
    pub missing: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq)]
struct FileEntry {
    location: String,
    title: Option<String>,
}

pub fn export(db: &Database, id: i64, path: &Path) -> Result<usize> {
    let playlist = playlists::get(db, id)?;
    let list = tracks::get_many(db, &playlists::track_ids(db, id)?)?;
    let is = |ext: &str| path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext));
    let is_xspf = is("xspf");
    // Whatever was picked, only a playlist may be written over.
    if !is_xspf && !is("m3u8") && !is("m3u") {
        return Err(Error::Invalid("Save the playlist as an M3U8 or XSPF file.".into()));
    }
    let text = if is_xspf { to_xspf(&playlist.name, &list) } else { to_m3u8(&playlist.name, &list) };
    crate::system::filesystem::write_atomic(path, text.as_bytes())?;
    Ok(list.len())
}

/// Where another player can find the track: its file, or its web page.
fn location(t: &Track) -> Option<String> {
    if t.provider == LOCAL || t.provider == STREAM {
        Some(t.provider_ref.clone())
    } else {
        t.page_url.clone()
    }
}

fn to_m3u8(name: &str, list: &[Track]) -> String {
    let one_line = |s: &str| s.replace(['\r', '\n'], " ");
    let mut out = format!("#EXTM3U\n#PLAYLIST:{}\n", one_line(name));
    for t in list {
        if let Some(location) = location(t) {
            let secs = t.duration_ms.map_or(-1, |ms| ms / 1000);
            out += &format!("#EXTINF:{secs},{} - {}\n{location}\n", one_line(&t.artist), one_line(&t.title));
        }
    }
    out
}

fn to_xspf(name: &str, list: &[Track]) -> String {
    let esc = |s: &str| quick_xml::escape::escape(s).into_owned();
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<playlist version=\"1\" xmlns=\"http://xspf.org/ns/0/\">\n  <title>{}</title>\n  <trackList>\n",
        esc(name)
    );
    for t in list {
        let Some(location) = location(t) else { continue };
        let uri = url::Url::from_file_path(&location).map(String::from).unwrap_or(location);
        out += &format!(
            "    <track>\n      <location>{}</location>\n      <title>{}</title>\n      <creator>{}</creator>\n      <album>{}</album>\n",
            esc(&uri), esc(&t.title), esc(&t.artist), esc(&t.album)
        );
        if let Some(ms) = t.duration_ms {
            out += &format!("      <duration>{ms}</duration>\n");
        }
        out += "    </track>\n";
    }
    out + "  </trackList>\n</playlist>\n"
}

pub fn import(db: &Database, path: &Path) -> Result<ImportReport> {
    let bytes = crate::system::filesystem::read_file(path, 32 * 1024 * 1024)?;
    // M3U files predate UTF-8, so fall back to Latin-1 rather than failing.
    let text = match std::str::from_utf8(&bytes) {
        Ok(s) => s.trim_start_matches('\u{feff}').to_owned(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let entries = match ext.as_str() {
        "m3u" | "m3u8" => parse_m3u(&text),
        "pls" => parse_pls(&text),
        "xspf" => parse_xspf(&text)?,
        _ => return Err(Error::Invalid("Undertone can import M3U, M3U8, PLS and XSPF playlists.".into())),
    };
    if entries.is_empty() {
        return Err(Error::Invalid("That playlist file is empty.".into()));
    }

    let base = path.parent().unwrap_or(Path::new(""));
    let mut ids = Vec::new();
    let mut missing = Vec::new();
    let mut names = None;
    for entry in entries {
        match resolve(db, base, &entry, &mut names)? {
            Some(id) => ids.push(id),
            None => missing.push(entry.title.unwrap_or(entry.location)),
        }
    }
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported playlist").to_owned();
    let playlist_id = playlists::create(db, &name, "", None)?;
    playlists::add_tracks(db, playlist_id, &ids)?;
    Ok(ImportReport { playlist_id, name, added: ids.len(), missing })
}

/// Library files by name; nothing where several share one.
type Names = HashMap<String, Option<i64>>;

fn resolve(db: &Database, base: &Path, entry: &FileEntry, names: &mut Option<Names>) -> Result<Option<i64>> {
    if entry.location.starts_with("http://") || entry.location.starts_with("https://") {
        let track = Track {
            provider: STREAM.into(),
            provider_ref: entry.location.clone(),
            title: entry.title.clone().unwrap_or_else(|| entry.location.clone()),
            availability: Availability::Live,
            ..Default::default()
        };
        return Ok(tracks::ensure_ids(db, &[track])?.first().copied());
    }
    let path = url::Url::parse(&entry.location)
        .ok()
        .filter(|u| u.scheme() == "file")
        .and_then(|u| u.to_file_path().ok())
        .unwrap_or_else(|| PathBuf::from(&entry.location));
    let path: PathBuf = if path.is_absolute() { path } else { base.join(path) }.components().collect();
    db.read(|c| {
        let by_path = c
            .prepare_cached(
                "SELECT id FROM tracks WHERE provider = 'local' AND provider_ref = ? COLLATE NOCASE",
            )?
            .query_row([path.to_string_lossy()], |r| r.get(0))
            .optional()?;
        if by_path.is_some() {
            return Ok(by_path);
        }
        // The files may have moved since the export: match by file name when
        // exactly one library file has it.
        let Some(name) = path.file_name() else { return Ok(None) };
        if names.is_none() {
            let mut all: Names = HashMap::new();
            let mut files = c.prepare("SELECT id, provider_ref FROM tracks WHERE provider = 'local' AND in_library = 1")?;
            for row in files.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                let (id, path) = row?;
                if let Some(name) = Path::new(&path).file_name() {
                    all.entry(name.to_string_lossy().to_lowercase()).and_modify(|id| *id = None).or_insert(Some(id));
                }
            }
            *names = Some(all);
        }
        Ok(names.as_ref().and_then(|n| n.get(&name.to_string_lossy().to_lowercase()).copied().flatten()))
    })
}

fn parse_m3u(text: &str) -> Vec<FileEntry> {
    let mut out = Vec::new();
    let mut title = None;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            title = info.split_once(',').map(|(_, t)| t.trim().to_owned()).filter(|t| !t.is_empty());
        } else if !line.starts_with('#') {
            out.push(FileEntry { location: line.to_owned(), title: title.take() });
        }
    }
    out
}

fn parse_pls(text: &str) -> Vec<FileEntry> {
    let mut out = std::collections::BTreeMap::<u32, FileEntry>::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().to_owned();
        if let Some(n) = key.strip_prefix("file").and_then(|n| n.parse().ok()) {
            out.entry(n).or_default().location = value;
        } else if let Some(n) = key.strip_prefix("title").and_then(|n| n.parse().ok()) {
            out.entry(n).or_default().title = Some(value);
        }
    }
    out.into_values().filter(|e| !e.location.is_empty()).collect()
}

fn parse_xspf(text: &str) -> Result<Vec<FileEntry>> {
    let bad = |e: quick_xml::Error| Error::Invalid(format!("That XSPF file is damaged: {e}"));
    let mut reader = quick_xml::Reader::from_str(text);
    let mut out = Vec::new();
    let mut current: Option<FileEntry> = None;
    let mut tag = String::new();
    let mut content = String::new();
    loop {
        match reader.read_event().map_err(bad)? {
            Event::Start(e) => {
                tag = e.local_name().as_ref().to_owned();
                content.clear();
                if tag == "track" {
                    current = Some(FileEntry::default());
                }
            }
            Event::Text(t) => content += &t,
            Event::GeneralRef(r) => content += &resolve_entity(&r),
            Event::End(e) => {
                let name = e.local_name();
                if let Some(entry) = &mut current {
                    match name.as_ref() {
                        "location" if tag == "location" => entry.location = content.trim().to_owned(),
                        "title" if tag == "title" => entry.title = Some(content.trim().to_owned()),
                        "track" => out.extend(current.take().filter(|e| !e.location.is_empty())),
                        _ => {}
                    }
                }
            }
            Event::Eof => return Ok(out),
            _ => {}
        }
    }
}

/// `&amp;`, `&#39;` and friends, which quick-xml reports as separate events.
pub fn resolve_entity(r: &quick_xml::events::BytesRef) -> String {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return c.to_string();
    }
    quick_xml::escape::resolve_predefined_entity(r).map(str::to_owned).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::database::test_support::database;
    use crate::library::tracks::test_support::{add, file};

    #[test]
    fn m3u_and_pls_are_read() {
        let m3u = "#EXTM3U\r\n#EXTINF:12,Me - Song\r\nsong.mp3\r\n\r\nother.flac\r\n";
        let entries = parse_m3u(m3u);
        assert_eq!(entries[0], FileEntry { location: "song.mp3".into(), title: Some("Me - Song".into()) });
        assert_eq!(entries[1].title, None);
        let pls = "[playlist]\nFile2=b.mp3\nFile1=http://radio/x\nTitle1=Radio\nNumberOfEntries=2";
        let entries = parse_pls(pls);
        assert_eq!(entries[0].title.as_deref(), Some("Radio"));
        assert_eq!(entries[1].location, "b.mp3");
    }

    #[test]
    fn exported_playlists_import_again() {
        let (dir, db) = database();
        let a = dir.path().join("Rock & Roll.flac").to_string_lossy().into_owned();
        let b = dir.path().join("ünï.mp3").to_string_lossy().into_owned();
        let ids = add(&db, &[file(&a, "Rock & Roll", "<X>", "Y", 1), file(&b, "Ünï", "Z", "W", 2)]);
        let list = playlists::create(&db, "Out", "", None).unwrap();
        playlists::add_tracks(&db, list, &ids).unwrap();
        for ext in ["m3u8", "xspf"] {
            let path = dir.path().join(format!("out.{ext}"));
            assert_eq!(export(&db, list, &path).unwrap(), 2);
            let report = import(&db, &path).unwrap();
            assert_eq!((report.added, report.missing.len()), (2, 0), "{ext}");
            assert_eq!(playlists::track_ids(&db, report.playlist_id).unwrap(), ids);
        }
    }

    #[test]
    fn moved_files_are_found_by_name_and_unknown_ones_reported() {
        let (dir, db) = database();
        let path = format!("D:{0}New{0}song.mp3", std::path::MAIN_SEPARATOR);
        add(&db, &[file(&path, "S", "A", "B", 1)]);
        let list = dir.path().join("old.m3u");
        std::fs::write(&list, "C:\\Old\\song.mp3\nC:\\Old\\nothing.mp3\n").unwrap();
        let report = import(&db, &list).unwrap();
        assert_eq!(report.added, 1);
        assert_eq!(report.missing.len(), 1);
    }
}
