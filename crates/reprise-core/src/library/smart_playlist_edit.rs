//! Changing and deleting one smart playlist.
//!
//! Both act only while the row still is what the caller read, and never on a
//! built-in row carrying a `role`: the queries ignore such a row's rules, and
//! the Library's Recently Added scope is that row.

use rusqlite::{params, Connection, OptionalExtension};

use super::playlists::SmartPlaylist;
use super::settings::{get_setting_in, set_setting_in};
use super::smart_rules::SmartDefinition;
use crate::{db::Db, CoreError};

/// The highest id any deleted smart playlist had.
const ID_HIGH_WATER_KEY: &str = "smart_playlists.id_high_water";

fn highest_deleted_id(conn: &Connection) -> Result<i64, rusqlite::Error> {
    Ok(get_setting_in(conn, ID_HIGH_WATER_KEY)?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0))
}

/// The id for a new row, above every stored and every deleted one. SQLite
/// hands a freed highest `rowid` out again, and a device selection or frozen
/// snapshot kept under that id would then belong to a different list. The
/// caller holds the write lock.
pub(super) fn next_smart_id(conn: &Connection) -> Result<i64, rusqlite::Error> {
    let highest_stored: i64 = conn.query_row(
        "SELECT COALESCE(MAX(id), 0) FROM smart_playlists",
        [],
        |row| row.get(0),
    )?;
    Ok(highest_stored
        .max(highest_deleted_id(conn)?)
        .saturating_add(1))
}

/// Renames `original` and, when `definition` is given, replaces its rules,
/// order and limit. `None` keeps the stored definition byte for byte, which is
/// how a playlist with rules no editor can show gets renamed. Returns `false`
/// when the row no longer matches `original` or is built in.
pub fn update_smart(
    db: &Db,
    original: &SmartPlaylist,
    name: &str,
    definition: Option<&SmartDefinition>,
) -> Result<bool, CoreError> {
    let (rules_json, sort_field, sort_dir, limit_count) = match definition {
        Some(definition) => (
            definition.rules_json(),
            definition.sort_field,
            definition.sort_dir(),
            definition.limit.map(i64::from),
        ),
        None => (
            original.rules_json.clone(),
            original.sort_field.as_str(),
            original.sort_dir.as_str(),
            original.limit_count,
        ),
    };
    let unchanged = name == original.name
        && rules_json == original.rules_json
        && sort_field == original.sort_field
        && sort_dir == original.sort_dir
        && limit_count == original.limit_count;
    // IMMEDIATE: the row is read before it is written (see
    // `events::in_txn_immediate`).
    Ok(crate::events::in_txn_immediate(db.conn(), |conn| {
        let current = conn
            .query_row(
                "SELECT 1 FROM smart_playlists \
                 WHERE id = ?1 AND role IS NULL AND name = ?2 AND rules_json = ?3 \
                   AND sort_field = ?4 AND sort_dir = ?5 AND limit_count IS ?6",
                params![
                    original.id,
                    original.name,
                    original.rules_json,
                    original.sort_field,
                    original.sort_dir,
                    original.limit_count
                ],
                |_| Ok(()),
            )
            .optional()?;
        if current.is_none() {
            return Ok(false);
        }
        if unchanged {
            return Ok(true);
        }
        conn.execute(
            "UPDATE smart_playlists SET name = ?2, rules_json = ?3, sort_field = ?4, \
             sort_dir = ?5, limit_count = ?6 WHERE id = ?1",
            params![
                original.id,
                name,
                rules_json,
                sort_field,
                sort_dir,
                limit_count
            ],
        )?;
        crate::events::record(conn, "smart_playlist", &original.id.to_string(), "update")?;
        Ok(true)
    })?)
}

/// Deletes the smart playlist while its `(id, name)` identity still matches.
/// Its tracks are not touched. Returns `false` when nothing was deleted.
pub fn delete_smart(db: &Db, id: i64, expected_name: &str) -> Result<bool, CoreError> {
    Ok(crate::events::in_txn(db.conn(), |conn| {
        let deleted = conn.execute(
            "DELETE FROM smart_playlists WHERE id = ?1 AND name = ?2 AND role IS NULL",
            params![id, expected_name],
        )?;
        if deleted > 0 {
            if id > highest_deleted_id(conn)? {
                set_setting_in(conn, ID_HIGH_WATER_KEY, &id.to_string())?;
            }
            crate::events::record(conn, "smart_playlist", &id.to_string(), "delete")?;
        }
        Ok(deleted > 0)
    })?)
}

#[cfg(test)]
#[path = "smart_playlist_edit_tests.rs"]
mod tests;
