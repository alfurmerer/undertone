//! SQLite access: one writer, a few pooled readers, versioned migrations.
//!
//! WAL mode lets the UI read while a scan writes. All calls block, so async
//! code goes through [`crate::error::blocking`].

use crate::error::{Error, Result};
use parking_lot::Mutex;
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Append only. Entry `n` moves the database from version `n` to `n + 1`.
const MIGRATIONS: &[&str] = &[include_str!("schema.sql")];

const MAX_IDLE_READERS: usize = 3;

pub struct Database {
    path: PathBuf,
    writer: Mutex<Connection>,
    readers: Mutex<Vec<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        let mut writer = Connection::open(path)?;
        configure(&writer)?;
        writer.pragma_update(None, "journal_mode", "WAL")?;
        writer.pragma_update(None, "synchronous", "NORMAL")?;
        writer.pragma_update(None, "wal_autocheckpoint", 1000)?;
        migrate(&mut writer)?;
        Ok(Self {
            path: path.to_owned(),
            writer: Mutex::new(writer),
            readers: Mutex::new(Vec::new()),
        })
    }

    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let pooled = self.readers.lock().pop();
        let conn = match pooled {
            Some(conn) => conn,
            None => {
                let conn = Connection::open_with_flags(
                    &self.path,
                    OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?;
                configure(&conn)?;
                conn
            }
        };
        let result = f(&conn);
        let mut readers = self.readers.lock();
        if readers.len() < MAX_IDLE_READERS {
            readers.push(conn);
        }
        result
    }

    /// Runs `f` in one transaction; an error rolls everything back.
    pub fn write<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut conn = self.writer.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    /// Refreshes query planner statistics; cheap, and run after big scans.
    pub fn optimize(&self) {
        let _ = self.writer.lock().execute_batch("PRAGMA analysis_limit = 400; PRAGMA optimize;");
    }
}

fn configure(conn: &Connection) -> Result<()> {
    conn.busy_timeout(Duration::from_secs(10))?;
    conn.pragma_update(None, "foreign_keys", true)?;
    // 4 MB of page cache per connection keeps idle memory low.
    conn.pragma_update(None, "cache_size", -4096)?;
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    conn.set_prepared_statement_cache_capacity(32);
    Ok(())
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let version: usize =
        conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
    if version > MIGRATIONS.len() {
        return Err(Error::Invalid(
            "This library was created by a newer version of Undertone. Please update the app.".into(),
        ));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        tx.commit()?;
        tracing::info!("database migrated to version {}", index + 1);
    }
    Ok(())
}

/// Key used to treat "The Beatles", "the beatles" and " The  Beatles" as one.
pub fn name_key(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// A fresh on-disk database; the directory is removed when dropped.
    pub fn database() -> (tempfile::TempDir, Database) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("test.db")).unwrap();
        (dir, db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_twice_is_harmless() {
        let (dir, db) = test_support::database();
        drop(db);
        let db = Database::open(&dir.path().join("test.db")).unwrap();
        let version: i64 =
            db.read(|c| Ok(c.pragma_query_value(None, "user_version", |r| r.get(0))?)).unwrap();
        assert_eq!(version as usize, MIGRATIONS.len());
    }

    #[test]
    fn newer_databases_are_refused() {
        let (dir, db) = test_support::database();
        db.writer.lock().pragma_update(None, "user_version", 99).unwrap();
        drop(db);
        assert!(Database::open(&dir.path().join("test.db")).is_err());
    }

    #[test]
    fn failed_writes_roll_back() {
        let (_dir, db) = test_support::database();
        let result: Result<()> = db.write(|tx| {
            tx.execute("INSERT INTO app_state VALUES ('a', '1')", [])?;
            Err(Error::Invalid("stop".into()))
        });
        assert!(result.is_err());
        let count: i64 = db
            .read(|c| Ok(c.query_row("SELECT count(*) FROM app_state", [], |r| r.get(0))?))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn readers_cannot_write() {
        let (_dir, db) = test_support::database();
        assert!(db.read(|c| Ok(c.execute("DELETE FROM tracks", [])?)).is_err());
    }
}
