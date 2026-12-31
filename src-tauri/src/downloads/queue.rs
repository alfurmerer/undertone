//! The download list as stored in the database.

use crate::error::{Error, Result};
use crate::library::Database;
use crate::model::{Page, Track, now_ms};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Queued,
    Running,
    Paused,
    Failed,
    Done,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Queued => "queued",
            Status::Running => "running",
            Status::Paused => "paused",
            Status::Failed => "failed",
            Status::Done => "done",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "running" => Status::Running,
            "paused" => Status::Paused,
            "failed" => Status::Failed,
            "done" => Status::Done,
            _ => Status::Queued,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: i64,
    pub track: Track,
    pub option_id: Option<String>,
    /// The real format of the file, known once the download has started.
    pub format: String,
    pub lossless: bool,
    pub status: Status,
    pub error: Option<String>,
    pub received: u64,
    pub total: Option<u64>,
    #[serde(skip)]
    pub etag: Option<String>,
    pub path: Option<PathBuf>,
    pub created_at: i64,
    pub finished_at: Option<i64>,
}

const COLUMNS: &str = "id, track, option_id, format, lossless, status, error, received, total, etag, \
                       path, created_at, finished_at";

fn from_row(r: &Row) -> rusqlite::Result<Download> {
    let track: String = r.get(1)?;
    Ok(Download {
        id: r.get(0)?,
        track: serde_json::from_str(&track).unwrap_or_default(),
        option_id: r.get(2)?,
        format: r.get(3)?,
        lossless: r.get(4)?,
        status: Status::parse(&r.get::<_, String>(5)?),
        error: r.get(6)?,
        received: r.get::<_, i64>(7)? as u64,
        total: r.get::<_, Option<i64>>(8)?.map(|n| n as u64),
        etag: r.get(9)?,
        path: r.get::<_, Option<String>>(10)?.map(PathBuf::from),
        created_at: r.get(11)?,
        finished_at: r.get(12)?,
    })
}

/// Adds a track unless it is already waiting, running or paused.
pub fn add(db: &Database, track: &Track, option_id: Option<&str>) -> Result<Option<i64>> {
    // Only what identifies and describes the recording; not the listener's data.
    let stored = Track {
        id: None,
        favorite: false,
        play_count: 0,
        last_played_at: None,
        added_at: None,
        ..track.clone()
    };
    let json = serde_json::to_string(&stored)?;
    db.write(|tx| {
        let busy: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM downloads WHERE status IN ('queued', 'running', 'paused')
             AND track ->> 'provider' = ? AND track ->> 'providerRef' = ?)",
            params![track.provider, track.provider_ref],
            |r| r.get(0),
        )?;
        if busy {
            return Ok(None);
        }
        // A failed attempt at the same track is replaced, not repeated.
        tx.execute(
            "DELETE FROM downloads WHERE status = 'failed'
             AND track ->> 'provider' = ? AND track ->> 'providerRef' = ?",
            params![track.provider, track.provider_ref],
        )?;
        tx.execute(
            "INSERT INTO downloads (track, option_id, status, created_at) VALUES (?, ?, 'queued', ?)",
            params![json, option_id, now_ms()],
        )?;
        Ok(Some(tx.last_insert_rowid()))
    })
}

pub fn get(db: &Database, id: i64) -> Result<Option<Download>> {
    db.read(|c| {
        Ok(c.query_row(&format!("SELECT {COLUMNS} FROM downloads WHERE id = ?"), [id], from_row).optional()?)
    })
}

/// Unfinished downloads in order, or finished ones with the newest first.
pub fn list(db: &Database, finished: bool, offset: i64, limit: i64) -> Result<Page<Download>> {
    let (filter, order) =
        if finished { ("status = 'done'", "finished_at DESC, id DESC") } else { ("status <> 'done'", "id") };
    db.read(|c| {
        let total = c.query_row(&format!("SELECT count(*) FROM downloads WHERE {filter}"), [], |r| r.get(0))?;
        let items = c
            .prepare_cached(&format!("SELECT {COLUMNS} FROM downloads WHERE {filter} ORDER BY {order} LIMIT ? OFFSET ?"))?
            .query_map([limit, offset], from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Page { items, total })
    })
}

/// The next `limit` waiting downloads.
pub fn next(db: &Database, limit: usize) -> Result<Vec<Download>> {
    db.read(|c| {
        Ok(c.prepare_cached(&format!("SELECT {COLUMNS} FROM downloads WHERE status = 'queued' ORDER BY id LIMIT ?"))?
            .query_map([limit as i64], from_row)?
            .collect::<rusqlite::Result<_>>()?)
    })
}

pub fn set_status(db: &Database, id: i64, status: Status, error: Option<&str>) -> Result<()> {
    db.write(|tx| {
        tx.execute("UPDATE downloads SET status = ?, error = ? WHERE id = ?", params![status.as_str(), error, id])?;
        Ok(())
    })
}

/// Whether a finished download was saved there.
pub fn has_file(db: &Database, path: &std::path::Path) -> Result<bool> {
    db.read(|c| Ok(c.prepare_cached("SELECT 1 FROM downloads WHERE path = ?")?.exists([path.to_string_lossy()])?))
}

/// Moves one download to another state, unless it has moved on by itself: the
/// UI may ask to pause something that finished a moment ago.
pub fn move_one(db: &Database, id: i64, from: &[Status], to: Status) -> Result<bool> {
    db.write(|tx| {
        let mut moved = 0;
        for status in from {
            moved += tx.execute(
                "UPDATE downloads SET status = ?, error = NULL WHERE id = ? AND status = ?",
                params![to.as_str(), id, status.as_str()],
            )?;
        }
        Ok(moved > 0)
    })
}

/// Moves every download in one state to another, such as "pause all".
pub fn move_all(db: &Database, from: &[Status], to: Status) -> Result<()> {
    db.write(|tx| {
        for status in from {
            tx.execute(
                "UPDATE downloads SET status = ?, error = NULL WHERE status = ?",
                [to.as_str(), status.as_str()],
            )?;
        }
        Ok(())
    })
}

pub struct Transfer<'a> {
    pub format: &'a str,
    pub lossless: bool,
    pub received: u64,
    pub total: Option<u64>,
    pub etag: Option<&'a str>,
}

pub fn set_transfer(db: &Database, id: i64, t: &Transfer) -> Result<()> {
    db.write(|tx| {
        tx.execute(
            "UPDATE downloads SET format = ?, lossless = ?, received = ?, total = ?, etag = ? WHERE id = ?",
            params![t.format, t.lossless, t.received as i64, t.total.map(|n| n as i64), t.etag, id],
        )?;
        Ok(())
    })
}

pub fn finish(db: &Database, id: i64, path: &str, format: &str, lossless: bool, size: u64) -> Result<()> {
    db.write(|tx| {
        tx.execute(
            "UPDATE downloads SET status = 'done', error = NULL, path = ?, format = ?, lossless = ?,
             received = ?, total = ?, finished_at = ? WHERE id = ?",
            params![path, format, lossless, size as i64, size as i64, now_ms(), id],
        )?;
        Ok(())
    })
}

pub fn remove(db: &Database, id: i64) -> Result<()> {
    db.write(|tx| {
        if tx.execute("DELETE FROM downloads WHERE id = ?", [id])? == 0 {
            return Err(Error::NotFound("That download".into()));
        }
        Ok(())
    })
}

/// Forgets finished downloads. The files stay.
pub fn clear_history(db: &Database) -> Result<()> {
    db.write(|tx| {
        tx.execute("DELETE FROM downloads WHERE status = 'done'", [])?;
        Ok(())
    })
}

pub fn unfinished_ids(db: &Database) -> Result<Vec<i64>> {
    db.read(|c| {
        Ok(c.prepare("SELECT id FROM downloads WHERE status <> 'done'")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::database::test_support::database;

    fn track(id: &str) -> Track {
        Track { provider: "audius".into(), provider_ref: id.into(), title: id.into(), ..Default::default() }
    }

    #[test]
    fn a_track_is_only_queued_once() {
        let (_dir, db) = database();
        let first = add(&db, &track("a"), None).unwrap().unwrap();
        assert_eq!(add(&db, &track("a"), None).unwrap(), None);
        set_status(&db, first, Status::Failed, Some("no")).unwrap();
        assert!(add(&db, &track("a"), None).unwrap().is_some());
        assert_eq!(list(&db, false, 0, 10).unwrap().total, 1);
    }

    #[test]
    fn finished_downloads_move_to_history() {
        let (_dir, db) = database();
        let id = add(&db, &track("a"), Some("flac")).unwrap().unwrap();
        add(&db, &track("b"), None).unwrap();
        finish(&db, id, "C:/x.flac", "FLAC", true, 10).unwrap();
        assert_eq!(list(&db, false, 0, 10).unwrap().items[0].track.title, "b");
        // Asking a finished one to pause or start again changes nothing.
        assert!(!move_one(&db, id, &[Status::Queued, Status::Running], Status::Paused).unwrap());
        assert!(!move_one(&db, id, &[Status::Paused, Status::Failed], Status::Queued).unwrap());
        let done = list(&db, true, 0, 10).unwrap().items;
        assert_eq!((done.len(), done[0].lossless, done[0].received), (1, true, 10));
        clear_history(&db).unwrap();
        assert_eq!(list(&db, true, 0, 10).unwrap().total, 0);
    }
}
