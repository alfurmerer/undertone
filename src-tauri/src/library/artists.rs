use super::database::{Database, name_key};
use crate::error::Result;
use crate::model::Page;
use rusqlite::{OptionalExtension, Transaction, params};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: i64,
    pub name: String,
    pub album_count: i64,
    pub track_count: i64,
    pub art: Option<String>,
    pub favorite: bool,
}

const SELECT: &str = "SELECT a.id, a.name,
    (SELECT count(*) FROM albums b WHERE b.artist_id = a.id),
    (SELECT count(*) FROM tracks t WHERE t.artist_id = a.id AND t.in_library = 1),
    coalesce((SELECT b.art FROM albums b WHERE b.artist_id = a.id AND b.art IS NOT NULL LIMIT 1),
             (SELECT t.art FROM tracks t WHERE t.artist_id = a.id AND t.art IS NOT NULL LIMIT 1)),
    EXISTS (SELECT 1 FROM favorites f WHERE f.kind = 'artist' AND f.item_key = CAST(a.id AS TEXT))
    FROM artists a";

fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Artist> {
    Ok(Artist {
        id: r.get(0)?,
        name: r.get(1)?,
        album_count: r.get(2)?,
        track_count: r.get(3)?,
        art: r.get(4)?,
        favorite: r.get(5)?,
    })
}

pub fn ensure(tx: &Transaction, name: &str) -> Result<i64> {
    let name = if name.trim().is_empty() { "Unknown Artist" } else { name.trim() };
    let key = name_key(name);
    if let Some(id) = tx
        .prepare_cached("SELECT id FROM artists WHERE name_key = ?")?
        .query_row([&key], |r| r.get(0))
        .optional()?
    {
        return Ok(id);
    }
    tx.prepare_cached("INSERT INTO artists (name, name_key) VALUES (?, ?)")?.execute(params![name, key])?;
    Ok(tx.last_insert_rowid())
}

pub fn list(db: &Database, search: &str, offset: i64, limit: i64) -> Result<Page<Artist>> {
    let pattern = format!("%{}%", name_key(search).replace(['%', '_'], ""));
    db.read(|c| {
        let total =
            c.query_row("SELECT count(*) FROM artists WHERE name_key LIKE ?", [&pattern], |r| r.get(0))?;
        let items = c
            .prepare_cached(&format!(
                "{SELECT} WHERE a.name_key LIKE ? ORDER BY a.name COLLATE NOCASE LIMIT ? OFFSET ?"
            ))?
            .query_map(params![pattern, limit.clamp(1, 500), offset.max(0)], from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Page { items, total })
    })
}

/// The artists played most, then those with the most songs.
pub fn top(db: &Database, limit: i64) -> Result<Vec<Artist>> {
    db.read(|c| {
        Ok(c.prepare_cached(&format!(
            "{SELECT} JOIN (SELECT artist_id, sum(play_count) AS plays, count(*) AS songs FROM tracks
                WHERE in_library = 1 AND artist <> '' GROUP BY artist_id) x ON x.artist_id = a.id
             ORDER BY x.plays DESC, x.songs DESC, a.id LIMIT ?"
        ))?
        .query_map([limit.clamp(1, 60)], from_row)?
        .collect::<rusqlite::Result<_>>()?)
    })
}

pub fn get(db: &Database, id: i64) -> Result<Option<Artist>> {
    db.read(|c| {
        Ok(c.prepare_cached(&format!("{SELECT} WHERE a.id = ?"))?.query_row([id], from_row).optional()?)
    })
}

pub fn favorites(db: &Database) -> Result<Vec<Artist>> {
    db.read(|c| {
        Ok(c.prepare_cached(&format!(
            "{SELECT} JOIN favorites x ON x.kind = 'artist' AND x.item_key = CAST(a.id AS TEXT)
             ORDER BY x.added_at DESC"
        ))?
        .query_map([], from_row)?
        .collect::<rusqlite::Result<_>>()?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::database::test_support::database;
    use crate::library::history;
    use crate::library::tracks::test_support::{add, file};

    #[test]
    fn the_most_played_artists_come_first() {
        let (_dir, db) = database();
        let files = [file("a", "1", "Few", "X", 1), file("b", "2", "Many", "Y", 1), file("c", "3", "Many", "Y", 2), file("d", "4", "Loved", "Z", 1)];
        let ids = add(&db, &files);
        history::record_play(&db, ids[3], 1000).unwrap();
        let names: Vec<_> = top(&db, 10).unwrap().into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["Loved", "Many", "Few"]);
    }
}
