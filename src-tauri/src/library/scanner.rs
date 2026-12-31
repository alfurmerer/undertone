//! Finds new, changed and deleted files in the library folders.
//!
//! Files whose size and modification time are unchanged are skipped without
//! being opened, so a repeat scan costs little more than listing folders.

use super::artwork::{ArtworkCache, folder_cover};
use super::database::{Database, name_key};
use super::tags;
use super::tracks::{self, ScannedFile};
use crate::error::{Error, Result};
use crate::system::filesystem::{is_audio_file, read_file};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

/// Rows written per transaction: few enough that the UI never waits long.
const BATCH: usize = 200;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    /// Library folders that could not be reached, e.g. an unplugged drive.
    pub offline: Vec<PathBuf>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
}

struct Found {
    path: PathBuf,
    size: i64,
    mtime: i64,
    is_new: bool,
}

/// Covers already found in this scan, by folder and album, so that only one
/// file per album has its embedded picture read.
type CoverMemo = Mutex<HashMap<(PathBuf, String), Option<String>>>;

pub fn scan(
    db: &Database,
    art: &ArtworkCache,
    roots: &[PathBuf],
    cancel: &AtomicBool,
    progress: &(dyn Fn(ScanProgress) + Sync),
) -> Result<ScanReport> {
    let mut report = ScanReport::default();
    let mut work = Vec::new();
    let mut gone = Vec::new();

    for root in roots {
        if !root.is_dir() {
            // Keep the tracks: the drive may simply be unplugged.
            report.offline.push(root.clone());
            continue;
        }
        let mut known: HashMap<String, (i64, i64)> =
            tracks::known_files(db, root)?.into_iter().map(|(p, s, m)| (p, (s, m))).collect();
        let mut unreadable = false;
        for entry in walkdir::WalkDir::new(root).follow_links(true) {
            if cancel.load(Ordering::Relaxed) {
                report.cancelled = true;
                return Ok(report);
            }
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    tracing::warn!("skipped while scanning: {e}");
                    unreadable = true;
                    continue;
                }
            };
            if !entry.file_type().is_file() || !is_audio_file(entry.path()) {
                continue;
            }
            let Ok((size, mtime)) = file_stamp(entry.path()) else { continue };
            let previous = known.remove(entry.path().to_string_lossy().as_ref());
            if previous != Some((size, mtime)) {
                work.push(Found { path: entry.into_path(), size, mtime, is_new: previous.is_none() });
            }
        }
        // If part of the tree could not be listed, a file we did not see may
        // still exist, so only remove those that are certainly missing.
        gone.extend(known.into_keys().filter(|p| !unreadable || !Path::new(p).exists()));
    }

    let total = work.len();
    progress(ScanProgress { done: 0, total });
    read_and_store(db, art, &work, cancel, progress)?;
    report.cancelled = cancel.load(Ordering::Relaxed);
    if !report.cancelled {
        report.added = work.iter().filter(|f| f.is_new).count();
        report.updated = total - report.added;
        if !gone.is_empty() {
            report.removed = db.write(|tx| tracks::remove_local(tx, &gone))?;
        }
    }
    if total > 500 {
        db.optimize();
    }
    Ok(report)
}

/// Reads tags on a few threads and writes rows from this one.
fn read_and_store(
    db: &Database,
    art: &ArtworkCache,
    work: &[Found],
    cancel: &AtomicBool,
    progress: &(dyn Fn(ScanProgress) + Sync),
) -> Result<()> {
    if work.is_empty() {
        return Ok(());
    }
    // Half the cores, so playback and the UI keep theirs.
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 6));
    let next = AtomicUsize::new(0);
    let covers = CoverMemo::default();
    let (tx, rx) = crossbeam_channel::bounded::<ScannedFile>(BATCH);

    std::thread::scope(|scope| {
        // Owned here, so that a failed write drops it and frees the readers,
        // which would otherwise wait for room for ever.
        let rx = rx;
        for _ in 0..threads {
            let (tx, next, covers) = (tx.clone(), &next, &covers);
            scope.spawn(move || {
                while !cancel.load(Ordering::Relaxed) {
                    let Some(found) = work.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                    let mut file = read_safely(art, covers, &found.path);
                    file.size = found.size;
                    file.mtime = found.mtime;
                    if tx.send(file).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);

        let mut done = 0;
        let mut batch = Vec::with_capacity(BATCH);
        loop {
            let received = rx.recv();
            let finished = received.is_err();
            batch.extend(received);
            if batch.len() >= BATCH || (finished && !batch.is_empty()) {
                db.write(|t| batch.iter().try_for_each(|f| tracks::upsert_local(t, f).map(drop)))?;
                done += batch.len();
                batch.clear();
                progress(ScanProgress { done, total: work.len() });
            }
            if finished {
                return Ok(());
            }
        }
    })
}

const MAX_COVER: u64 = 40 * 1024 * 1024;

/// Reads one file. A damaged file that crashes a tag parser is listed by its
/// name; it must not end the scan or keep later ones from starting.
fn read_safely(art: &ArtworkCache, covers: &CoverMemo, path: &Path) -> ScannedFile {
    let read = || {
        let mut file = tags::read(path);
        file.track.art = cover_for(art, covers, path, &file);
        file
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_or_else(|_| {
        tracing::warn!(path = %path.display(), "the tags of this file could not be read");
        tags::unread(path)
    })
}

fn cover_for(art: &ArtworkCache, memo: &CoverMemo, path: &Path, file: &ScannedFile) -> Option<String> {
    let dir = path.parent().unwrap_or(Path::new("")).to_owned();
    // Loose singles share a folder but not a cover, so they are never pooled.
    let key = (!file.track.album.is_empty()).then(|| (dir.clone(), name_key(&file.track.album)));
    if let Some(known) = key.as_ref().and_then(|k| memo.lock().get(k).cloned()) {
        return known;
    }
    let bytes = tags::read_cover(path)
        .or_else(|| key.as_ref().and_then(|_| read_file(&folder_cover(&dir)?, MAX_COVER).ok()));
    let stored = bytes.and_then(|b| {
        art.store(&b).map_err(|e| tracing::warn!(path = %path.display(), "cover skipped: {e}")).ok()
    });
    if let Some(key) = key {
        memo.lock().insert(key, stored.clone());
    }
    stored
}

fn file_stamp(path: &Path) -> Result<(i64, i64)> {
    let meta = std::fs::metadata(path)?;
    let mtime = meta
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Invalid("file date is before 1970".into()))?;
    Ok((meta.len() as i64, mtime.as_millis() as i64))
}

/// Adds or refreshes one file straight away, e.g. after a download or edit.
pub fn add_file(db: &Database, art: &ArtworkCache, path: &Path) -> Result<i64> {
    let mut file = read_safely(art, &CoverMemo::default(), path);
    (file.size, file.mtime) = file_stamp(path)?;
    db.write(|tx| {
        let id = tracks::upsert_local(tx, &file)?;
        tracks::prune(tx)?;
        Ok(id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::database::test_support::database;
    use crate::library::tags::test_support::{png, sine_wav};
    use crate::library::tags::{CoverEdit, TagEdit};
    use crate::library::tracks::TrackQuery;

    fn run(db: &Database, art: &ArtworkCache, root: &Path) -> ScanReport {
        scan(db, art, &[root.to_owned()], &AtomicBool::new(false), &|_| {}).unwrap()
    }

    fn all(db: &Database) -> Vec<crate::model::Track> {
        tracks::list(db, &TrackQuery { limit: 100, ..Default::default() }).unwrap().items
    }

    #[test]
    fn scan_adds_updates_and_removes() {
        let (dir, db) = database();
        let music = dir.path().join("music");
        let cache = dir.path().join("art");
        std::fs::create_dir_all(music.join("sub")).unwrap();
        std::fs::create_dir_all(&cache).unwrap();
        let art = ArtworkCache::new(cache);
        let (a, b) = (music.join("01 - One.wav"), music.join("sub").join("Two.wav"));
        sine_wav(&a, 0.2, 8000, 440.0);
        sine_wav(&b, 0.2, 8000, 440.0);
        std::fs::write(music.join("notes.txt"), "not music").unwrap();

        let r = run(&db, &art, &music);
        assert_eq!((r.added, r.updated, r.removed), (2, 0, 0));
        let r = run(&db, &art, &music);
        assert_eq!((r.added, r.updated, r.removed), (0, 0, 0));

        let edit = TagEdit { title: Some("Uno, longer".into()), album: Some("X".into()), ..Default::default() };
        tags::write(&a, &edit, CoverEdit::Replace(png([0, 90, 200]))).unwrap();
        std::fs::remove_file(&b).unwrap();
        let r = run(&db, &art, &music);
        assert_eq!((r.added, r.updated, r.removed), (0, 1, 1));
        let left = all(&db);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].title, "Uno, longer");
        assert!(left[0].art.is_some());
    }

    #[test]
    fn an_unplugged_drive_does_not_empty_the_library() {
        let (dir, db) = database();
        let music = dir.path().join("music");
        std::fs::create_dir_all(&music).unwrap();
        sine_wav(&music.join("a.wav"), 0.1, 8000, 440.0);
        let art = ArtworkCache::new(dir.path().into());
        run(&db, &art, &music);
        std::fs::rename(&music, dir.path().join("elsewhere")).unwrap();
        let r = run(&db, &art, &music);
        assert_eq!((r.removed, r.offline.len()), (0, 1));
        assert_eq!(all(&db).len(), 1);
    }

    #[test]
    fn cancelling_stops_early() {
        let (dir, db) = database();
        sine_wav(&dir.path().join("a.wav"), 0.1, 8000, 440.0);
        let art = ArtworkCache::new(dir.path().into());
        let r = scan(&db, &art, &[dir.path().into()], &AtomicBool::new(true), &|_| {}).unwrap();
        assert!(r.cancelled);
        assert!(all(&db).is_empty());
    }
}
