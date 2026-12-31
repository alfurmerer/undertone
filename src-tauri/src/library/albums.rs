use super::database::{Database, name_key};
use crate::error::Result;
use crate::model::Page;
use rusqlite::types::Value;
use rusqlite::{OptionalExtension, Transaction, params, params_from_iter};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub artist_id: i64,
    pub year: Option<i32>,
    pub art: Option<String>,
    pub track_count: i64,
    pub duration_ms: i64,
    pub favorite: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AlbumSort {
    #[default]
    Title,
    Artist,
    Year,
    Added,
}

const SELECT: &str = "SELECT b.id, b.title, a.name, b.artist_id, b.year, b.art,
    (SELECT count(*) FROM tracks t WHERE t.album_id = b.id AND t.in_library = 1),
    (SELECT coalesce(sum(t.duration_ms), 0) FROM tracks t WHERE t.album_id = b.id AND t.in_library = 1),
    EXISTS (SELECT 1 FROM favorites f WHERE f.kind = 'album' AND f.item_key = CAST(b.id AS TEXT))
    FROM albums b JOIN artists a ON a.id = b.artist_id";

fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Album> {
    Ok(Album {
        id: r.get(0)?,
        title: r.get(1)?,
        artist: r.get(2)?,
        artist_id: r.get(3)?,
        year: r.get(4)?,
        art: r.get(5)?,
        track_count: r.get(6)?,
        duration_ms: r.get(7)?,
        favorite: r.get(8)?,
    })
}

/// Finds or creates an album, filling in a missing year or cover on the way.
pub fn ensure(
    tx: &Transaction,
    title: &str,
    artist_id: i64,
    year: Option<i32>,
    art: Option<&str>,
) -> Result<i64> {
    Ok(tx
        .prepare_cached(
            "INSERT INTO albums (title, title_key, artist_id, year, art) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (title_key, artist_id) DO UPDATE SET
                year = coalesce(albums.year, excluded.year), art = coalesce(excluded.art, albums.art)
             RETURNING id",
        )?
        .query_row(params![title.trim(), name_key(title), artist_id, year, art], |r| r.get(0))?)
}

pub fn list(
    db: &Database,
    search: &str,
    artist_id: Option<i64>,
    sort: AlbumSort,
    offset: i64,
    limit: i64,
) -> Result<Page<Album>> {
    let mut clauses = vec!["1 = 1"];
    let mut values: Vec<Value> = Vec::new();
    let key = name_key(search).replace(['%', '_'], "");
    if !key.is_empty() {
        clauses.push("(b.title_key LIKE ? OR a.name_key LIKE ?)");
        values.extend([format!("%{key}%").into(), format!("%{key}%").into()]);
    }
    if let Some(id) = artist_id {
        clauses.push("b.artist_id = ?");
        values.push(id.into());
    }
    let where_sql = clauses.join(" AND ");
    let order = match sort {
        AlbumSort::Title => "b.title COLLATE NOCASE",
        AlbumSort::Artist => "a.name COLLATE NOCASE, b.year, b.title COLLATE NOCASE",
        AlbumSort::Year => "b.year DESC, b.title COLLATE NOCASE",
        AlbumSort::Added => "b.id DESC",
    };
    db.read(|c| {
        let total = c.query_row(
            &format!("SELECT count(*) FROM albums b JOIN artists a ON a.id = b.artist_id WHERE {where_sql}"),
            params_from_iter(&values),
            |r| r.get(0),
        )?;
        values.extend([limit.clamp(1, 500).into(), offset.max(0).into()]);
        let items = c
            .prepare_cached(&format!("{SELECT} WHERE {where_sql} ORDER BY {order} LIMIT ? OFFSET ?"))?
            .query_map(params_from_iter(&values), from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Page { items, total })
    })
}

/// Albums from the library that change every day, those not heard lately first.
pub fn picks(db: &Database, day: i64, limit: i64) -> Result<Vec<Album>> {
    const RESTED: i64 = 14 * 86_400_000;
    // A new order for each day, without storing one.
    let day = day.rem_euclid(1_000_000);
    db.read(|c| {
        Ok(c.prepare_cached(&format!(
            "{SELECT} WHERE EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = b.id AND t.in_library = 1)
             ORDER BY EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = b.id AND t.last_played_at > ?1),
                (b.id * 7919 + ?2 * 104729) % 1000003 * 48271 % 2147483647, b.id LIMIT ?3"
        ))?
        .query_map(params![crate::model::now_ms() - RESTED, day, limit.clamp(1, 60)], from_row)?
        .collect::<rusqlite::Result<_>>()?)
    })
}

pub fn get(db: &Database, id: i64) -> Result<Option<Album>> {
    db.read(|c| {
        Ok(c.prepare_cached(&format!("{SELECT} WHERE b.id = ?"))?.query_row([id], from_row).optional()?)
    })
}

pub fn favorites(db: &Database) -> Result<Vec<Album>> {
    db.read(|c| {
        Ok(c.prepare_cached(&format!(
            "{SELECT} JOIN favorites x ON x.kind = 'album' AND x.item_key = CAST(b.id AS TEXT)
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
    fn picks_change_by_day_and_leave_recent_albums_for_last() {
        let (_dir, db) = database();
        let files: Vec<_> = (0..12).map(|n| file(&format!("f{n}"), "Song", "Artist", &format!("Album {n}"), 1)).collect();
        let ids = add(&db, &files);
        history::record_play(&db, ids[3], 1000).unwrap();
        let names = |day| picks(&db, day, 20).unwrap().into_iter().map(|a| a.title).collect::<Vec<_>>();
        assert_eq!(names(20_000), names(20_000));
        assert_ne!(names(20_000), names(20_001));
        assert_eq!(names(20_000).len(), 12);
        for day in 20_000..20_010 {
            assert_eq!(names(day).last().unwrap(), "Album 3");
        }
        assert_eq!(picks(&db, i64::MIN, 5).unwrap().len(), 5);
    }
}
