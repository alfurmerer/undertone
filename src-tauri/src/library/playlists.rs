//! Playlists, both hand-made and smart.

use super::database::Database;
use super::smart::SmartRules;
use super::tracks::{COLUMNS, from_row};
use crate::error::{Error, Result};
use crate::model::{Page, Track, now_ms};
use rusqlite::{Connection, OptionalExtension, Transaction, params, params_from_iter};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub rules: Option<SmartRules>,
    pub track_count: i64,
    pub duration_ms: i64,
    /// Up to four different covers, for the playlist's own artwork.
    pub covers: Vec<String>,
    pub favorite: bool,
    pub updated_at: i64,
}

/// A playlist row: `entry_id` tells two copies of the same song apart.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub entry_id: i64,
    #[serde(flatten)]
    pub track: Track,
}

fn clean_name(name: &str) -> Result<&str> {
    match name.trim() {
        "" => Err(Error::Invalid("Give the playlist a name.".into())),
        name => Ok(name),
    }
}

pub fn create(db: &Database, name: &str, description: &str, rules: Option<&SmartRules>) -> Result<i64> {
    let name = clean_name(name)?;
    let rules = encode_rules(rules)?;
    db.write(|tx| {
        let now = now_ms();
        tx.execute(
            "INSERT INTO playlists (name, description, rules, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
            params![name, description.trim(), rules, now, now],
        )?;
        Ok(tx.last_insert_rowid())
    })
}

/// Checks the rules compile before they are stored.
fn encode_rules(rules: Option<&SmartRules>) -> Result<Option<String>> {
    rules
        .map(|r| {
            r.compile()?;
            Ok(serde_json::to_string(r)?)
        })
        .transpose()
}

pub fn update(
    db: &Database,
    id: i64,
    name: &str,
    description: &str,
    rules: Option<&SmartRules>,
) -> Result<()> {
    let name = clean_name(name)?;
    let rules = encode_rules(rules)?;
    db.write(|tx| {
        // Rules never change a hand-made playlist into a smart one.
        let changed = tx.execute(
            "UPDATE playlists SET name = ?2, description = ?3, updated_at = ?5,
                rules = CASE WHEN rules IS NULL THEN NULL ELSE coalesce(?4, rules) END
             WHERE id = ?1",
            params![id, name, description.trim(), rules, now_ms()],
        )?;
        if changed == 0 { Err(Error::NotFound("That playlist".into())) } else { Ok(()) }
    })
}

pub fn delete(db: &Database, id: i64) -> Result<()> {
    db.write(|tx| {
        tx.execute("DELETE FROM playlists WHERE id = ?", [id])?;
        tx.execute("DELETE FROM favorites WHERE kind = 'playlist' AND item_key = CAST(? AS TEXT)", [id])?;
        Ok(())
    })
}

pub fn duplicate(db: &Database, id: i64) -> Result<i64> {
    db.write(|tx| {
        let now = now_ms();
        let copied = tx.execute(
            "INSERT INTO playlists (name, description, rules, created_at, updated_at)
             SELECT name || ' (copy)', description, rules, ?2, ?2 FROM playlists WHERE id = ?1",
            params![id, now],
        )?;
        if copied == 0 {
            return Err(Error::NotFound("That playlist".into()));
        }
        let new_id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position, added_at)
             SELECT ?2, track_id, position, ?3 FROM playlist_tracks WHERE playlist_id = ?1",
            params![id, new_id, now],
        )?;
        Ok(new_id)
    })
}

fn rules_of(c: &Connection, id: i64) -> Result<Option<SmartRules>> {
    let text: Option<String> = c
        .prepare_cached("SELECT rules FROM playlists WHERE id = ?")?
        .query_row([id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::NotFound("That playlist".into()))?;
    Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
}

fn summary(c: &Connection, id: i64) -> Result<Playlist> {
    let (name, description, updated_at, favorite): (String, String, i64, bool) = c
        .prepare_cached(
            "SELECT name, description, updated_at, EXISTS (SELECT 1 FROM favorites f
                WHERE f.kind = 'playlist' AND f.item_key = CAST(playlists.id AS TEXT))
             FROM playlists WHERE id = ?",
        )?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?
        .ok_or_else(|| Error::NotFound("That playlist".into()))?;
    let rules = rules_of(c, id)?;

    let (source, values) = source_sql(&rules, id)?;
    let (track_count, duration_ms) = c.query_row(
        &format!("SELECT count(*), coalesce(sum(duration_ms), 0) FROM ({source})"),
        params_from_iter(&values),
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let covers = c
        .prepare(&format!(
            "SELECT DISTINCT art FROM (SELECT art FROM ({source}) WHERE art IS NOT NULL LIMIT 200) LIMIT 4"
        ))?
        .query_map(params_from_iter(&values), |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Playlist { id, name, description, rules, track_count, duration_ms, covers, favorite, updated_at })
}

/// The rows of a playlist as a subquery with `entry_id`, `duration_ms`, `art`.
fn source_sql(rules: &Option<SmartRules>, id: i64) -> Result<(String, Vec<rusqlite::types::Value>)> {
    Ok(match rules {
        Some(rules) => {
            let (filter, tail) = rules.compile()?;
            (
                format!("SELECT t.id AS entry_id, t.* FROM tracks t {} {tail}", filter.where_sql()),
                filter.values,
            )
        }
        None => (
            "SELECT p.id AS entry_id, p.position, t.* FROM playlist_tracks p
             JOIN tracks t ON t.id = p.track_id WHERE p.playlist_id = ? ORDER BY p.position"
                .into(),
            vec![id.into()],
        ),
    })
}

pub fn get(db: &Database, id: i64) -> Result<Playlist> {
    db.read(|c| summary(c, id))
}

pub fn list(db: &Database) -> Result<Vec<Playlist>> {
    db.read(|c| {
        let ids: Vec<i64> = c
            .prepare_cached("SELECT id FROM playlists ORDER BY name COLLATE NOCASE")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        ids.into_iter().map(|id| summary(c, id)).collect()
    })
}

pub fn entries(db: &Database, id: i64, offset: i64, limit: i64) -> Result<Page<Entry>> {
    db.read(|c| {
        let (source, mut values) = source_sql(&rules_of(c, id)?, id)?;
        let total = c.query_row(
            &format!("SELECT count(*) FROM ({source})"),
            params_from_iter(&values),
            |r| r.get(0),
        )?;
        values.extend([limit.clamp(1, 500).into(), offset.max(0).into()]);
        let items = c
            .prepare(&format!("SELECT {COLUMNS}, t.entry_id FROM ({source}) t LIMIT ? OFFSET ?"))?
            .query_map(params_from_iter(&values), |r| {
                Ok(Entry { track: from_row(r)?, entry_id: r.get("entry_id")? })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Page { items, total })
    })
}

pub fn track_ids(db: &Database, id: i64) -> Result<Vec<i64>> {
    db.read(|c| {
        let (source, values) = source_sql(&rules_of(c, id)?, id)?;
        Ok(c.prepare(&format!("SELECT id FROM ({source})"))?
            .query_map(params_from_iter(&values), |r| r.get("id"))?
            .collect::<rusqlite::Result<_>>()?)
    })
}

/// Fails for smart playlists, whose contents come from their rules.
fn require_manual(tx: &Transaction, id: i64) -> Result<()> {
    match rules_of(tx, id)? {
        Some(_) => Err(Error::Invalid("Smart playlists fill themselves. Edit the rules instead.".into())),
        None => Ok(()),
    }
}

fn touch(tx: &Transaction, id: i64) -> Result<()> {
    tx.execute("UPDATE playlists SET updated_at = ? WHERE id = ?", params![now_ms(), id])?;
    Ok(())
}

pub fn add_tracks(db: &Database, id: i64, track_ids: &[i64]) -> Result<()> {
    db.write(|tx| {
        require_manual(tx, id)?;
        let mut next: i64 = tx.query_row(
            "SELECT coalesce(max(position) + 1, 0) FROM playlist_tracks WHERE playlist_id = ?",
            [id],
            |r| r.get(0),
        )?;
        let now = now_ms();
        let mut insert = tx.prepare_cached(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position, added_at) VALUES (?, ?, ?, ?)",
        )?;
        for track in track_ids {
            insert.execute(params![id, track, next, now])?;
            next += 1;
        }
        touch(tx, id)
    })
}

pub fn remove_entries(db: &Database, id: i64, entry_ids: &[i64]) -> Result<()> {
    db.write(|tx| {
        require_manual(tx, id)?;
        let mut delete =
            tx.prepare_cached("DELETE FROM playlist_tracks WHERE playlist_id = ? AND id = ?")?;
        for entry in entry_ids {
            delete.execute([id, *entry])?;
        }
        renumber(tx, id)?;
        touch(tx, id)
    })
}

/// Moves the entry at index `from` so that it ends up at index `to`.
pub fn move_entry(db: &Database, id: i64, from: usize, to: usize) -> Result<()> {
    db.write(|tx| {
        require_manual(tx, id)?;
        let mut order: Vec<i64> = tx
            .prepare_cached("SELECT id FROM playlist_tracks WHERE playlist_id = ? ORDER BY position")?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if from >= order.len() {
            return Err(Error::Invalid("That song has moved. Try again.".into()));
        }
        let entry = order.remove(from);
        let to = to.min(order.len());
        order.insert(to, entry);
        let mut update = tx.prepare_cached("UPDATE playlist_tracks SET position = ? WHERE id = ?")?;
        // Only the rows between the two ends change place.
        for index in from.min(to)..=from.max(to) {
            update.execute(params![index as i64, order[index]])?;
        }
        touch(tx, id)
    })
}

fn renumber(tx: &Transaction, id: i64) -> Result<()> {
    tx.execute(
        "UPDATE playlist_tracks SET position = r.n FROM (
            SELECT id, row_number() OVER (ORDER BY position) - 1 AS n
            FROM playlist_tracks WHERE playlist_id = ?1
         ) r WHERE r.id = playlist_tracks.id AND playlist_tracks.position <> r.n",
        [id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::database::test_support::database;
    use crate::library::smart::{Field, Op, Rule, SmartSort};
    use crate::library::tracks::test_support::{add, file};

    fn titles(db: &Database, id: i64) -> Vec<String> {
        entries(db, id, 0, 100).unwrap().items.into_iter().map(|e| e.track.title).collect()
    }

    fn five(db: &Database) -> (i64, Vec<i64>) {
        let files: Vec<_> =
            (0..5).map(|i| file(&format!("f{i}"), &format!("{i}"), "A", "B", i)).collect();
        let ids = add(db, &files);
        let list = create(db, "Mix", "", None).unwrap();
        add_tracks(db, list, &ids).unwrap();
        (list, ids)
    }

    #[test]
    fn reordering_moves_exactly_one_entry() {
        let (_d, db) = database();
        let (list, _) = five(&db);
        move_entry(&db, list, 0, 3).unwrap();
        assert_eq!(titles(&db, list), ["1", "2", "3", "0", "4"]);
        move_entry(&db, list, 4, 0).unwrap();
        assert_eq!(titles(&db, list), ["4", "1", "2", "3", "0"]);
        move_entry(&db, list, 1, 99).unwrap();
        assert_eq!(titles(&db, list), ["4", "2", "3", "0", "1"]);
        assert!(move_entry(&db, list, 9, 0).is_err());
    }

    #[test]
    fn the_same_song_can_appear_twice_and_be_removed_once() {
        let (_d, db) = database();
        let (list, ids) = five(&db);
        add_tracks(&db, list, &ids[..1]).unwrap();
        let first = entries(&db, list, 0, 10).unwrap().items[0].entry_id;
        remove_entries(&db, list, &[first]).unwrap();
        assert_eq!(titles(&db, list), ["1", "2", "3", "4", "0"]);
        // Positions stay contiguous, so moving still works by index.
        move_entry(&db, list, 4, 0).unwrap();
        assert_eq!(titles(&db, list)[0], "0");
    }

    #[test]
    fn duplicate_copies_tracks() {
        let (_d, db) = database();
        let (list, _) = five(&db);
        let copy = duplicate(&db, list).unwrap();
        delete(&db, list).unwrap();
        assert_eq!(titles(&db, copy).len(), 5);
        assert_eq!(get(&db, copy).unwrap().name, "Mix (copy)");
    }

    fn smart(rules: Vec<Rule>, match_all: bool, limit: u32) -> SmartRules {
        SmartRules { match_all, rules, sort: SmartSort::Title, descending: false, limit }
    }

    #[test]
    fn smart_playlists_follow_their_rules() {
        let (_d, db) = database();
        five(&db);
        let rule = |field, op, value: &str| Rule { field, op, value: value.into() };
        let list = create(
            &db,
            "Smart",
            "",
            Some(&smart(
                vec![rule(Field::Year, Op::AtLeast, "1992"), rule(Field::Genre, Op::Contains, "roc")],
                true,
                0,
            )),
        )
        .unwrap();
        assert_eq!(titles(&db, list), ["2", "3", "4"]);
        assert_eq!(get(&db, list).unwrap().track_count, 3);
        assert_eq!(track_ids(&db, list).unwrap().len(), 3);

        let any = smart(vec![rule(Field::Year, Op::Is, "1990"), rule(Field::Title, Op::Is, "4")], false, 1);
        update(&db, list, "Smart", "", Some(&any)).unwrap();
        assert_eq!(titles(&db, list), ["0"]);
        assert!(add_tracks(&db, list, &[1]).is_err());
    }

    #[test]
    fn rules_that_make_no_sense_are_refused() {
        let (_d, db) = database();
        let bad = [
            Rule { field: Field::Year, op: Op::Contains, value: "19".into() },
            Rule { field: Field::Year, op: Op::Is, value: "soon".into() },
        ];
        for rule in bad {
            assert!(create(&db, "x", "", Some(&smart(vec![rule], true, 0))).is_err());
        }
    }

    #[test]
    fn percent_signs_are_literal() {
        let (_d, db) = database();
        add(&db, &[file("a", "100% Pure", "A", "B", 1), file("b", "1000 Pure", "A", "B", 2)]);
        let rule = Rule { field: Field::Title, op: Op::Contains, value: "100%".into() };
        let list = create(&db, "x", "", Some(&smart(vec![rule], true, 0))).unwrap();
        assert_eq!(titles(&db, list), ["100% Pure"]);
    }
}
