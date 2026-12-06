//! What a mirror scan removes: every track that is not part of the mirror.
//!
//! The desktop overwrites the phone's state (D1), so a track outside the mirror
//! has no place in a library that follows it. Its row goes, and with it, by the
//! schema's cascades, its listens, ratings, analysis and playlist entries.
//! Files are never touched: this only edits the database.
//!
//! The caller decides whether the walk earned the right to purge (see
//! `scan_folder_inner`). This module only decides *which* rows,
//! and what the removal leaves behind in playlists.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{params, Transaction};

use crate::library::scanner::ScanError;

/// Whether `path` lies inside `directory`.
///
/// A plain `/` boundary is not enough for a document provider, whose child
/// addresses extend the parent's by an encoded separator, and a sibling whose
/// name merely begins with the mirror's (`Reprise2`) is not inside it.
pub(crate) fn is_under(directory: &Path, path: &str) -> bool {
    let Some(directory) = directory.to_str() else {
        return false;
    };
    path.strip_prefix(directory).is_some_and(|rest| {
        rest.starts_with('/') || rest.starts_with("%2F") || rest.starts_with("%2f")
    })
}

/// Deletes every track that is neither among the paths the walk delivered nor
/// inside `mirror`, then tidies the playlists those tracks leave behind.
/// Returns how many rows were deleted.
pub(crate) fn purge_outside(
    tx: &Transaction,
    mirror: &Path,
    observed: &HashSet<PathBuf>,
) -> Result<u32, ScanError> {
    let doomed = tracks_outside(tx, mirror, observed)?;
    if doomed.is_empty() {
        return Ok(0);
    }
    let touched = playlists_holding(tx, &doomed)?;
    let mut delete = tx.prepare("DELETE FROM tracks WHERE id = ?1")?;
    for id in &doomed {
        delete.execute([id])?;
    }
    drop(delete);
    tidy_playlists(tx, &touched)?;
    tracing::info!(
        removed = doomed.len(),
        "scan: removed tracks outside the desktop mirror from the library"
    );
    Ok(u32::try_from(doomed.len()).unwrap_or(u32::MAX))
}

fn tracks_outside(
    tx: &Transaction,
    mirror: &Path,
    observed: &HashSet<PathBuf>,
) -> Result<Vec<i64>, ScanError> {
    let mut statement = tx.prepare("SELECT id, path FROM tracks")?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut outside = Vec::new();
    for row in rows {
        let (id, path) = row?;
        if !observed.contains(Path::new(&path)) && !is_under(mirror, &path) {
            outside.push(id);
        }
    }
    Ok(outside)
}

fn playlists_holding(tx: &Transaction, track_ids: &[i64]) -> Result<BTreeSet<i64>, ScanError> {
    let mut statement =
        tx.prepare("SELECT DISTINCT playlist_id FROM playlist_tracks WHERE track_id = ?1")?;
    let mut playlists = BTreeSet::new();
    for id in track_ids {
        for playlist in statement.query_map([id], |row| row.get::<_, i64>(0))? {
            playlists.insert(playlist?);
        }
    }
    Ok(playlists)
}

/// Deletes the phone-made playlists the purge emptied and closes the gaps in
/// the positions of every playlist it touched. A desktop-owned playlist or a
/// system playlist (one with a role) is never deleted here.
fn tidy_playlists(tx: &Transaction, touched: &BTreeSet<i64>) -> Result<(), ScanError> {
    let mut deleted_any = false;
    for playlist in touched {
        let remaining: i64 = tx.query_row(
            "SELECT count(*) FROM playlist_tracks WHERE playlist_id = ?1",
            [playlist],
            |row| row.get(0),
        )?;
        let phone_made: bool = tx.query_row(
            "SELECT mirror_path IS NULL AND role IS NULL FROM playlists WHERE id = ?1",
            [playlist],
            |row| row.get(0),
        )?;
        if remaining == 0 && phone_made {
            tx.execute("DELETE FROM playlists WHERE id = ?1", [playlist])?;
            crate::events::record(tx, "playlist", &playlist.to_string(), "delete")?;
            deleted_any = true;
        } else {
            close_entry_gaps(tx, *playlist)?;
        }
    }
    if deleted_any {
        close_playlist_gaps(tx)?;
    }
    Ok(())
}

/// Renumbers one playlist's entries `0..n` in their current order. The primary
/// key is `(playlist_id, position)`, so the entries first move to negative
/// positions, which no row occupies, and then to their final ones.
pub(crate) fn close_entry_gaps(tx: &Transaction, playlist: i64) -> Result<(), ScanError> {
    let positions: Vec<i64> = tx
        .prepare("SELECT position FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position")?
        .query_map([playlist], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    if positions
        .iter()
        .enumerate()
        .all(|(index, position)| i64::try_from(index) == Ok(*position))
    {
        return Ok(());
    }
    for (index, position) in positions.iter().enumerate() {
        tx.execute(
            "UPDATE playlist_tracks SET position = ?3 WHERE playlist_id = ?1 AND position = ?2",
            params![playlist, position, -(i64::try_from(index).unwrap_or(0)) - 1],
        )?;
    }
    tx.execute(
        "UPDATE playlist_tracks SET position = -position - 1 WHERE playlist_id = ?1",
        [playlist],
    )?;
    Ok(())
}

/// Renumbers the playlists `0..n` in their current order.
pub(crate) fn close_playlist_gaps(tx: &Transaction) -> Result<(), ScanError> {
    let ids: Vec<i64> = tx
        .prepare("SELECT id FROM playlists ORDER BY position, id")?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    for (index, id) in ids.iter().enumerate() {
        tx.execute(
            "UPDATE playlists SET position = ?2 WHERE id = ?1 AND position <> ?2",
            params![id, i64::try_from(index).unwrap_or(0)],
        )?;
    }
    Ok(())
}
