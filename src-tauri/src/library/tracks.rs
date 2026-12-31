//! Track rows: storing, listing, filtering and counting.

use super::artists;
use super::database::{Database, name_key};
use crate::error::Result;
use crate::model::{Availability, LOCAL, Page, ReplayGain, Track, now_ms};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params, params_from_iter};
use serde::Deserialize;
use std::path::Path;

/// Columns read by [`from_row`], in order. The table must be aliased `t`.
pub const COLUMNS: &str = "t.id, t.provider, t.provider_ref, t.title, t.artist, t.album, \
    t.album_artist, t.artist_id, t.album_id, t.genre, t.year, t.track_no, t.disc_no, \
    t.duration_ms, t.codec, t.bitrate_kbps, t.sample_rate, t.bit_depth, t.channels, t.art, \
    t.page_url, t.availability, t.downloadable, t.license, t.in_library, t.play_count, \
    t.last_played_at, t.added_at, \
    EXISTS (SELECT 1 FROM favorites f WHERE f.kind = 'track' AND f.item_key = CAST(t.id AS TEXT))";

pub fn from_row(r: &Row) -> rusqlite::Result<Track> {
    Ok(Track {
        id: r.get(0)?,
        provider: r.get(1)?,
        provider_ref: r.get(2)?,
        title: r.get(3)?,
        artist: r.get(4)?,
        album: r.get(5)?,
        album_artist: r.get(6)?,
        artist_id: r.get(7)?,
        album_id: r.get(8)?,
        genre: r.get(9)?,
        year: r.get(10)?,
        track_no: r.get(11)?,
        disc_no: r.get(12)?,
        duration_ms: r.get(13)?,
        codec: r.get(14)?,
        bitrate_kbps: r.get(15)?,
        sample_rate: r.get(16)?,
        bit_depth: r.get(17)?,
        channels: r.get(18)?,
        art: r.get(19)?,
        page_url: r.get(20)?,
        availability: Availability::parse(&r.get::<_, String>(21)?),
        downloadable: r.get(22)?,
        license: r.get(23)?,
        in_library: r.get(24)?,
        play_count: r.get(25)?,
        last_played_at: r.get(26)?,
        added_at: r.get(27)?,
        favorite: r.get(28)?,
    })
}

#[derive(Debug, Clone, Copy, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    Title,
    #[default]
    Artist,
    Album,
    Genre,
    Year,
    Duration,
    Added,
    Plays,
    LastPlayed,
    Random,
}

impl Sort {
    pub fn order_by(self, descending: bool) -> String {
        let d = if descending { "DESC" } else { "ASC" };
        match self {
            Sort::Title => format!("t.title COLLATE NOCASE {d}, t.id"),
            Sort::Artist => format!(
                "t.artist COLLATE NOCASE {d}, t.album COLLATE NOCASE {d}, t.disc_no {d}, t.track_no {d}"
            ),
            Sort::Album => format!("t.album COLLATE NOCASE {d}, t.disc_no {d}, t.track_no {d}"),
            Sort::Genre => format!("t.genre COLLATE NOCASE {d}, t.artist COLLATE NOCASE, t.id"),
            Sort::Year => format!("t.year {d}, t.album COLLATE NOCASE, t.disc_no, t.track_no"),
            Sort::Duration => format!("t.duration_ms {d}, t.id"),
            Sort::Added => format!("t.added_at {d}, t.id {d}"),
            Sort::Plays => format!("t.play_count {d}, t.id {d}"),
            Sort::LastPlayed => format!("t.last_played_at {d}, t.id"),
            // A shuffle that stays the same for a day, so that scrolling through
            // pages neither repeats nor skips songs.
            Sort::Random => {
                let day = crate::model::now_ms() / 86_400_000;
                format!("(t.id + {day}) * 2654435761 % 4294967296 * 16807 % 2147483647, t.id")
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TrackQuery {
    pub search: String,
    pub artist_id: Option<i64>,
    pub album_id: Option<i64>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub codec: Option<String>,
    pub favorites: bool,
    pub sort: Sort,
    pub descending: bool,
    pub offset: i64,
    pub limit: i64,
}

/// A WHERE clause under construction, with its bound values.
#[derive(Default)]
pub struct Filter {
    pub clauses: Vec<String>,
    pub values: Vec<Value>,
}

impl Filter {
    pub fn push(&mut self, clause: impl Into<String>, values: impl IntoIterator<Item = Value>) {
        self.clauses.push(clause.into());
        self.values.extend(values);
    }

    pub fn where_sql(&self) -> String {
        if self.clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", self.clauses.join(" AND "))
        }
    }
}

impl TrackQuery {
    fn filter(&self) -> Filter {
        let mut f = Filter::default();
        if self.favorites {
            // Favourites may include online tracks, which are not in the library.
            f.push(
                "t.id IN (SELECT CAST(item_key AS INTEGER) FROM favorites WHERE kind = 'track')",
                [],
            );
        } else {
            f.push("t.in_library = 1", []);
        }
        if let Some(query) = fts_query(&self.search) {
            f.push("t.id IN (SELECT rowid FROM tracks_fts WHERE tracks_fts MATCH ?)", [query.into()]);
        }
        if let Some(id) = self.artist_id {
            f.push(
                "(t.artist_id = ? OR t.album_id IN (SELECT id FROM albums WHERE artist_id = ?))",
                [id.into(), id.into()],
            );
        }
        if let Some(id) = self.album_id {
            f.push("t.album_id = ?", [id.into()]);
        }
        let text = [("artist", &self.artist), ("album", &self.album), ("genre", &self.genre), ("codec", &self.codec)];
        for (column, value) in text {
            if let Some(value) = value.as_deref().filter(|v| !v.is_empty()) {
                f.push(format!("t.{column} = ? COLLATE NOCASE"), [value.to_owned().into()]);
            }
        }
        f
    }
}

/// Turns what the user typed into an FTS5 prefix query, e.g. `dark sid` into
/// `"dark"* "sid"*`. Quoting keeps FTS operators and punctuation inert.
pub fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

pub fn list(db: &Database, query: &TrackQuery) -> Result<Page<Track>> {
    let filter = query.filter();
    let where_sql = filter.where_sql();
    db.read(|c| {
        let total = c
            .prepare_cached(&format!("SELECT count(*) FROM tracks t {where_sql}"))?
            .query_row(params_from_iter(&filter.values), |r| r.get(0))?;
        let sql = format!(
            "SELECT {COLUMNS} FROM tracks t {where_sql} ORDER BY {} LIMIT ? OFFSET ?",
            query.sort.order_by(query.descending)
        );
        let mut values = filter.values.clone();
        values.push(query.limit.clamp(1, 500).into());
        values.push(query.offset.max(0).into());
        let items = c
            .prepare_cached(&sql)?
            .query_map(params_from_iter(&values), from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Page { items, total })
    })
}

/// Every matching id in order, for "play all" without loading the rows.
pub fn ids(db: &Database, query: &TrackQuery) -> Result<Vec<i64>> {
    let filter = query.filter();
    let sql = format!(
        "SELECT t.id FROM tracks t {} ORDER BY {}",
        filter.where_sql(),
        query.sort.order_by(query.descending)
    );
    db.read(|c| {
        Ok(c.prepare_cached(&sql)?
            .query_map(params_from_iter(&filter.values), |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    })
}

pub fn get(db: &Database, id: i64) -> Result<Option<Track>> {
    db.read(|c| get_in(c, id))
}

pub fn get_in(c: &Connection, id: i64) -> Result<Option<Track>> {
    Ok(c.prepare_cached(&format!("SELECT {COLUMNS} FROM tracks t WHERE t.id = ?"))?
        .query_row([id], from_row)
        .optional()?)
}

/// Loads tracks in the order of `ids`, skipping any that no longer exist.
pub fn get_many(db: &Database, ids: &[i64]) -> Result<Vec<Track>> {
    db.read(|c| {
        let mut stmt =
            c.prepare_cached(&format!("SELECT {COLUMNS} FROM tracks t WHERE t.id = ?"))?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.extend(stmt.query_row([id], from_row).optional()?);
        }
        Ok(out)
    })
}

pub fn replay_gain(db: &Database, id: i64) -> Result<ReplayGain> {
    db.read(|c| {
        Ok(c.prepare_cached(
            "SELECT rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak FROM tracks WHERE id = ?",
        )?
        .query_row([id], |r| {
            Ok(ReplayGain {
                track_gain: r.get(0)?,
                track_peak: r.get(1)?,
                album_gain: r.get(2)?,
                album_peak: r.get(3)?,
            })
        })
        .optional()?
        .unwrap_or_default())
    })
}

/// What the scanner learned about one file.
#[derive(Debug, Clone, Default)]
pub struct ScannedFile {
    pub track: Track,
    pub replay_gain: ReplayGain,
    pub size: i64,
    pub mtime: i64,
}

pub fn upsert_local(tx: &Transaction, file: &ScannedFile) -> Result<i64> {
    let t = &file.track;
    let artist_id = artists::ensure(tx, &t.artist)?;
    let album_artist = if t.album_artist.is_empty() { &t.artist } else { &t.album_artist };
    let album_id = match t.album.trim() {
        "" => None,
        album => {
            let owner = artists::ensure(tx, album_artist)?;
            Some(super::albums::ensure(tx, album, owner, t.year, t.art.as_deref())?)
        }
    };
    let rg = file.replay_gain;
    Ok(tx
        .prepare_cached(
            "INSERT INTO tracks (provider, provider_ref, in_library, title, artist, album, album_artist,
                artist_id, album_id, genre, year, track_no, disc_no, duration_ms, codec, bitrate_kbps,
                sample_rate, bit_depth, channels, file_size, file_mtime, art, availability,
                rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, added_at)
             VALUES ('local', ?1, 1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                ?16, ?17, ?18, ?19, ?20, 'full', ?21, ?22, ?23, ?24, ?25)
             ON CONFLICT (provider, provider_ref) DO UPDATE SET
                in_library = 1, title = excluded.title, artist = excluded.artist, album = excluded.album,
                album_artist = excluded.album_artist, artist_id = excluded.artist_id,
                album_id = excluded.album_id, genre = excluded.genre, year = excluded.year,
                track_no = excluded.track_no, disc_no = excluded.disc_no,
                duration_ms = excluded.duration_ms, codec = excluded.codec,
                bitrate_kbps = excluded.bitrate_kbps, sample_rate = excluded.sample_rate,
                bit_depth = excluded.bit_depth, channels = excluded.channels,
                file_size = excluded.file_size, file_mtime = excluded.file_mtime, art = excluded.art,
                availability = 'full', rg_track_gain = excluded.rg_track_gain,
                rg_track_peak = excluded.rg_track_peak, rg_album_gain = excluded.rg_album_gain,
                rg_album_peak = excluded.rg_album_peak
             RETURNING id",
        )?
        .query_row(
            params![
                t.provider_ref, t.title, t.artist, t.album, t.album_artist, artist_id, album_id,
                t.genre, t.year, t.track_no, t.disc_no, t.duration_ms, t.codec, t.bitrate_kbps,
                t.sample_rate, t.bit_depth, t.channels, file.size, file.mtime, t.art,
                rg.track_gain, rg.track_peak, rg.album_gain, rg.album_peak, now_ms()
            ],
            |r| r.get(0),
        )?)
}

/// Gives an online track a row so it can be queued, saved or favourited.
/// It stays out of the library listing.
pub fn upsert_online(tx: &Transaction, t: &Track) -> Result<i64> {
    Ok(tx
        .prepare_cached(
            "INSERT INTO tracks (provider, provider_ref, title, artist, album, album_artist, genre, year,
                track_no, disc_no, duration_ms, codec, bitrate_kbps, sample_rate, bit_depth, channels,
                art, page_url, availability, downloadable, license, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
                ?19, ?20, ?21, ?22)
             ON CONFLICT (provider, provider_ref) DO UPDATE SET
                title = excluded.title, artist = excluded.artist, album = excluded.album,
                genre = excluded.genre, duration_ms = coalesce(excluded.duration_ms, duration_ms),
                codec = excluded.codec, bitrate_kbps = excluded.bitrate_kbps, art = excluded.art,
                page_url = excluded.page_url, availability = excluded.availability,
                downloadable = excluded.downloadable, license = excluded.license
             RETURNING id",
        )?
        .query_row(
            params![
                t.provider, t.provider_ref, t.title, t.artist, t.album, t.album_artist, t.genre,
                t.year, t.track_no, t.disc_no, t.duration_ms, t.codec, t.bitrate_kbps, t.sample_rate,
                t.bit_depth, t.channels, t.art, t.page_url, t.availability.as_str(), t.downloadable,
                t.license, now_ms()
            ],
            |r| r.get(0),
        )?)
}

/// The ids a source knows its stored songs by.
pub fn refs_of(db: &Database, provider: &str) -> Result<Vec<String>> {
    db.read(|c| {
        let mut rows = c.prepare("SELECT provider_ref FROM tracks WHERE provider = ?")?;
        Ok(rows.query_map([provider], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?)
    })
}

/// Clears what is known about an online song that its source took down. It
/// keeps its place in playlists.
pub fn forget_online(tx: &Transaction, provider: &str, provider_ref: &str) -> Result<()> {
    tx.execute(
        "UPDATE tracks SET title = 'Removed song', artist = '', art = NULL, availability = 'unavailable'
         WHERE provider = ? AND provider_ref = ?",
        [provider, provider_ref],
    )?;
    Ok(())
}

/// Resolves tracks sent by the UI to database ids, storing online ones first.
pub fn ensure_ids(db: &Database, tracks: &[Track]) -> Result<Vec<i64>> {
    if tracks.iter().all(|t| t.id.is_some()) {
        return Ok(tracks.iter().filter_map(|t| t.id).collect());
    }
    db.write(|tx| {
        tracks
            .iter()
            // Only the scanner may create local rows; the UI cannot name files.
            .filter(|t| t.id.is_some() || t.provider != LOCAL)
            .map(|t| t.id.map_or_else(|| upsert_online(tx, t), Ok))
            .collect()
    })
}

/// Drops local rows for files that no longer exist, keeping the ones that
/// playlists or favourites still point at (they show as unavailable).
/// Fills in what the database knows about search results: their row, whether
/// they are favorites and how often they were played.
pub fn annotate(db: &Database, tracks: &mut [Track]) -> Result<()> {
    db.read(|c| {
        let mut known = c.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM tracks t WHERE t.provider = ? AND t.provider_ref = ?"
        ))?;
        for t in tracks.iter_mut().filter(|t| t.id.is_none()) {
            if let Some(row) = known.query_row(params![t.provider, t.provider_ref], from_row).optional()? {
                t.id = row.id;
                t.favorite = row.favorite;
                t.play_count = row.play_count;
                t.last_played_at = row.last_played_at;
            }
        }
        Ok(())
    })
}

pub fn remove_local(tx: &Transaction, paths: &[String]) -> Result<usize> {
    let mut removed = 0;
    let mut mark = tx.prepare_cached(
        "UPDATE tracks SET in_library = 0, availability = 'unavailable'
         WHERE provider = 'local' AND provider_ref = ?",
    )?;
    for path in paths {
        removed += mark.execute([path])?;
    }
    drop(mark);
    prune(tx)?;
    Ok(removed)
}

/// Removes rows nothing refers to any more, then empty albums and artists.
pub fn prune(tx: &Transaction) -> Result<()> {
    tx.execute(
        "DELETE FROM tracks WHERE in_library = 0
           AND (provider = 'local' OR added_at < ?1)
           AND provider <> 'stream'
           AND NOT EXISTS (SELECT 1 FROM playlist_tracks p WHERE p.track_id = tracks.id)
           AND NOT EXISTS (SELECT 1 FROM play_history h WHERE h.track_id = tracks.id)
           AND NOT EXISTS (SELECT 1 FROM favorites f WHERE f.kind = 'track' AND f.item_key = CAST(tracks.id AS TEXT))",
        [now_ms() - 7 * 86_400_000],
    )?;
    tx.execute_batch(
        "DELETE FROM albums WHERE NOT EXISTS (SELECT 1 FROM tracks t WHERE t.album_id = albums.id AND t.in_library = 1);
         DELETE FROM artists WHERE NOT EXISTS (SELECT 1 FROM tracks t WHERE t.artist_id = artists.id AND t.in_library = 1)
           AND NOT EXISTS (SELECT 1 FROM albums a WHERE a.artist_id = artists.id);",
    )?;
    Ok(())
}

/// Path, size and modification time of every known local file under `root`.
pub fn known_files(db: &Database, root: &Path) -> Result<Vec<(String, i64, i64)>> {
    // The trailing separator stops "C:\\Music" from matching "C:\\Music Old".
    let mut root = root.to_string_lossy().into_owned();
    if !root.ends_with(std::path::MAIN_SEPARATOR) {
        root.push(std::path::MAIN_SEPARATOR);
    }
    db.read(|c| {
        Ok(c.prepare_cached(
            "SELECT provider_ref, coalesce(file_size, -1), coalesce(file_mtime, -1) FROM tracks
             WHERE provider = 'local' AND in_library = 1 AND substr(provider_ref, 1, length(?1)) = ?1",
        )?
        .query_map([root], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?)
    })
}

/// Genres with their track counts, most common first.
pub fn genres(db: &Database) -> Result<Vec<(String, i64)>> {
    db.read(|c| {
        Ok(c.prepare_cached(
            "SELECT genre, count(*) AS n FROM tracks WHERE in_library = 1 AND genre <> ''
             GROUP BY genre COLLATE NOCASE ORDER BY n DESC LIMIT 200",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
    })
}

/// Groups of library tracks that look like the same recording: equal title
/// and artist, with lengths in the same two-second bucket.
pub fn duplicates(db: &Database) -> Result<Vec<Vec<Track>>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM tracks t JOIN (
            SELECT lower(trim(title)) AS k1, lower(trim(artist)) AS k2, duration_ms / 2000 AS k3
            FROM tracks WHERE in_library = 1 AND duration_ms IS NOT NULL
            GROUP BY k1, k2, k3 HAVING count(*) > 1 LIMIT 500
         ) d ON lower(trim(t.title)) = d.k1 AND lower(trim(t.artist)) = d.k2 AND t.duration_ms / 2000 = d.k3
         WHERE t.in_library = 1
         ORDER BY d.k2, d.k1, d.k3, t.bit_depth DESC, t.bitrate_kbps DESC"
    );
    db.read(|c| {
        let mut groups: Vec<Vec<Track>> = Vec::new();
        let mut stmt = c.prepare_cached(&sql)?;
        for track in stmt.query_map([], from_row)? {
            let track = track?;
            let key = |t: &Track| {
                (name_key(&t.title), name_key(&t.artist), t.duration_ms.map(|d| d / 2000))
            };
            match groups.last_mut() {
                Some(group) if key(&group[0]) == key(&track) => group.push(track),
                _ => groups.push(vec![track]),
            }
        }
        Ok(groups)
    })
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    pub fn file(path: &str, title: &str, artist: &str, album: &str, no: u32) -> ScannedFile {
        ScannedFile {
            track: Track {
                provider: LOCAL.into(),
                provider_ref: path.into(),
                title: title.into(),
                artist: artist.into(),
                album: album.into(),
                track_no: Some(no),
                duration_ms: Some(180_000),
                codec: "FLAC".into(),
                genre: "Rock".into(),
                year: Some(1990 + no as i32),
                ..Default::default()
            },
            size: 10,
            mtime: 20,
            ..Default::default()
        }
    }

    pub fn add(db: &Database, files: &[ScannedFile]) -> Vec<i64> {
        db.write(|tx| files.iter().map(|f| upsert_local(tx, f)).collect()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{add, file};
    use super::*;
    use crate::library::database::test_support::database;

    fn search(db: &Database, text: &str) -> Vec<String> {
        let q = TrackQuery { search: text.into(), limit: 50, ..Default::default() };
        list(db, &q).unwrap().items.into_iter().map(|t| t.title).collect()
    }

    #[test]
    fn search_matches_prefixes_accents_and_ignores_operators() {
        let (_d, db) = database();
        add(&db, &[
            file("a", "Hyperballad", "Björk", "Post", 1),
            file("b", "Karma Police", "Radiohead", "OK Computer", 2),
        ]);
        assert_eq!(search(&db, "bjork"), ["Hyperballad"]);
        assert_eq!(search(&db, "radio pol"), ["Karma Police"]);
        assert_eq!(search(&db, "\"karma\" OR *"), Vec::<String>::new());
        assert_eq!(search(&db, "  ").len(), 2);
    }

    #[test]
    fn rescanning_updates_in_place_and_keeps_the_id() {
        let (_d, db) = database();
        let first = add(&db, &[file("a", "Old", "X", "Y", 1)]);
        let second = add(&db, &[file("a", "New", "X", "Y", 1)]);
        assert_eq!(first, second);
        assert_eq!(search(&db, "new"), ["New"]);
        assert!(search(&db, "old").is_empty());
    }

    #[test]
    fn listing_pages_and_sorts() {
        let (_d, db) = database();
        let files: Vec<_> =
            (0..30).map(|i| file(&format!("p{i}"), &format!("T{i:02}"), "A", "B", i)).collect();
        add(&db, &files);
        let q = TrackQuery { sort: Sort::Title, descending: true, offset: 10, limit: 5, ..Default::default() };
        let page = list(&db, &q).unwrap();
        assert_eq!(page.total, 30);
        assert_eq!(page.items[0].title, "T19");
        assert_eq!(ids(&db, &q).unwrap().len(), 30);
    }

    #[test]
    fn removed_files_vanish_unless_a_playlist_needs_them() {
        let (_d, db) = database();
        let ids = add(&db, &[file("a", "Gone", "X", "Y", 1), file("b", "Kept", "Z", "W", 1)]);
        let list_id = crate::library::playlists::create(&db, "P", "", None).unwrap();
        crate::library::playlists::add_tracks(&db, list_id, &ids[1..]).unwrap();
        db.write(|tx| remove_local(tx, &["a".into(), "b".into()])).unwrap();
        assert!(get(&db, ids[0]).unwrap().is_none());
        assert_eq!(get(&db, ids[1]).unwrap().unwrap().availability, Availability::Unavailable);
        assert!(artists::list(&db, "", 0, 10).unwrap().items.is_empty());
    }

    #[test]
    fn online_tracks_get_an_id_but_stay_out_of_the_library() {
        let (_d, db) = database();
        let t = Track { provider: "audius".into(), provider_ref: "x1".into(), title: "S".into(), ..Default::default() };
        let id = ensure_ids(&db, std::slice::from_ref(&t)).unwrap()[0];
        assert_eq!(ensure_ids(&db, &[t]).unwrap(), [id]);
        assert_eq!(list(&db, &TrackQuery { limit: 10, ..Default::default() }).unwrap().total, 0);
    }

    #[test]
    fn the_ui_cannot_invent_local_files() {
        let (_d, db) = database();
        let t = Track { provider: LOCAL.into(), provider_ref: "C:/secret".into(), ..Default::default() };
        assert!(ensure_ids(&db, &[t]).unwrap().is_empty());
    }

    #[test]
    fn duplicates_need_the_same_title_artist_and_length() {
        let (_d, db) = database();
        let mut other = file("c", "Song", "A", "Live", 1);
        other.track.duration_ms = Some(300_000);
        add(&db, &[file("a", "Song", "A", "X", 1), file("b", "song ", "a", "Y", 1), other]);
        let groups = duplicates(&db).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), 2);
    }
}
