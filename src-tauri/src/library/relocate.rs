//! Follows files whose folder got another path.

use super::database::Database;
use crate::error::Result;
use rusqlite::params;
use std::path::Path;

/// Rewrites every stored path below `from` so that it is below `to`.
pub fn moved(db: &Database, from: &Path, to: &Path) -> Result<()> {
    let folder = |p: &Path| format!("{}{}", p.to_string_lossy().trim_end_matches(std::path::MAIN_SEPARATOR), std::path::MAIN_SEPARATOR);
    let (from, to) = (folder(from), folder(to));
    db.write(|tx| {
        for (table, column, only) in
            [("tracks", "provider_ref", "provider = 'local' AND"), ("downloads", "path", "")]
        {
            // `substr` rather than LIKE: a path may hold wildcards.
            tx.execute(
                &format!(
                    "UPDATE OR IGNORE {table} SET {column} = ?2 || substr({column}, length(?1) + 1)
                     WHERE {only} substr({column}, 1, length(?1)) = ?1"
                ),
                params![from, to],
            )?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::database::test_support::database;
    use crate::library::tracks::test_support::{add, file};
    use crate::library::tracks;

    #[test]
    fn only_paths_below_the_folder_move() {
        let (_dir, db) = database();
        let sep = std::path::MAIN_SEPARATOR;
        let inside = add(&db, &[file(&format!("old_%{sep}a{sep}b.mp3"), "In", "X", "Y", 1)])[0];
        let beside = add(&db, &[file(&format!("old_%2{sep}b.mp3"), "Out", "X", "Y", 2)])[0];
        moved(&db, Path::new("old_%"), Path::new("new")).unwrap();
        let path = |id| tracks::get(&db, id).unwrap().unwrap().provider_ref;
        assert_eq!(path(inside), format!("new{sep}a{sep}b.mp3"));
        assert_eq!(path(beside), format!("old_%2{sep}b.mp3"));
    }
}
