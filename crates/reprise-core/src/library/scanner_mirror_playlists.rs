//! The desktop's playlists on the phone.
//!
//! The mirror root carries one `.m3u8` file per playlist, with every entry a
//! device path relative to that root. A scan reads them and makes the phone's
//! desktop-owned playlists match: a new file is a new playlist, a changed file
//! replaces its entries, a removed file removes its playlist. Ownership is the
//! file name in `playlists.mirror_path`, so a playlist keeps its id from scan
//! to scan, and a phone-made playlist (no `mirror_path`) is never touched.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use rusqlite::{params, OptionalExtension, Transaction};

use super::purge::close_playlist_gaps;
use crate::library::m3u::parse_m3u;
use crate::library::scanner::ScanError;
use crate::library::source::LibrarySource;

/// Whether `relative` (a path below the mirror root) names a playlist file the
/// desktop wrote there.
pub(crate) fn is_playlist_file(relative: &Path) -> bool {
    relative.components().count() == 1
        && relative
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("m3u8") || extension.eq_ignore_ascii_case("m3u")
            })
}

/// One desktop playlist as its file states it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MirrorPlaylist {
    /// The file's name below the mirror root: the playlist's identity.
    file: String,
    /// What the phone calls it: the file's name without its extension.
    name: String,
    /// Device paths, in playlist order.
    entries: Vec<String>,
}

/// Every playlist file of a scan: those that could be read, and the names of
/// those that could not, whose playlists a failed read must not remove.
#[derive(Default)]
pub(crate) struct MirrorPlaylists {
    read: Vec<MirrorPlaylist>,
    unreadable: HashSet<String>,
}

impl MirrorPlaylists {
    pub(crate) fn read_all(source: &dyn LibrarySource, files: &BTreeMap<String, PathBuf>) -> Self {
        let mut playlists = Self::default();
        for (file, path) in files {
            match read_file(source, path) {
                Ok(content) => playlists.read.push(MirrorPlaylist {
                    file: file.clone(),
                    name: Path::new(file)
                        .file_stem()
                        .map_or_else(|| file.clone(), |stem| stem.to_string_lossy().into_owned()),
                    entries: parse_m3u(&content)
                        .into_iter()
                        .map(|entry| entry.path)
                        .collect(),
                }),
                Err(error) => {
                    tracing::warn!(file, %error, "could not read a desktop playlist");
                    playlists.unreadable.insert(file.clone());
                }
            }
        }
        playlists
    }
}

fn read_file(source: &dyn LibrarySource, path: &Path) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    source.open_read(path)?.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Makes the desktop-owned playlists match `playlists`. `track_paths` maps a
/// device path to the path of the track row it resolved to. Only a walk that
/// completed may call this: after a failed one a file or a track may merely be
/// unlisted, and its playlist would be cut short or removed.
pub(crate) fn apply(
    tx: &Transaction,
    playlists: &MirrorPlaylists,
    track_paths: &HashMap<String, String>,
) -> Result<(), ScanError> {
    for playlist in &playlists.read {
        let tracks = resolve(tx, &playlist.entries, track_paths)?;
        upsert(tx, playlist, &tracks)?;
    }
    remove_gone(tx, playlists)
}

/// The track ids of the entries a mirror track matches, in order. An entry no
/// track matches is skipped.
fn resolve(
    tx: &Transaction,
    entries: &[String],
    track_paths: &HashMap<String, String>,
) -> Result<Vec<i64>, ScanError> {
    let mut find = tx.prepare("SELECT id FROM tracks WHERE path = ?1 AND segment_index = 0")?;
    let mut ids = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(path) = track_paths.get(entry) else {
            continue;
        };
        if let Some(id) = find.query_row([path], |row| row.get(0)).optional()? {
            ids.push(id);
        }
    }
    Ok(ids)
}

fn upsert(tx: &Transaction, playlist: &MirrorPlaylist, tracks: &[i64]) -> Result<(), ScanError> {
    let existing: Option<(i64, String)> = tx
        .query_row(
            "SELECT id, name FROM playlists WHERE mirror_path = ?1",
            [&playlist.file],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((id, name)) = existing else {
        let position: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM playlists",
            [],
            |row| row.get(0),
        )?;
        tx.execute(
            "INSERT INTO playlists (name, position, mirror_path) VALUES (?1, ?2, ?3)",
            params![playlist.name, position, playlist.file],
        )?;
        let id = tx.last_insert_rowid();
        insert_entries(tx, id, tracks)?;
        crate::events::record(tx, "playlist", &id.to_string(), "create")?;
        return Ok(());
    };
    if name != playlist.name {
        tx.execute(
            "UPDATE playlists SET name = ?2 WHERE id = ?1",
            params![id, playlist.name],
        )?;
        crate::events::record(tx, "playlist", &id.to_string(), "rename")?;
    }
    if current_entries(tx, id)? != tracks {
        tx.execute("DELETE FROM playlist_tracks WHERE playlist_id = ?1", [id])?;
        insert_entries(tx, id, tracks)?;
        crate::events::record(tx, "playlist", &id.to_string(), "add")?;
    }
    Ok(())
}

fn current_entries(tx: &Transaction, playlist: i64) -> Result<Vec<i64>, ScanError> {
    Ok(tx
        .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position")?
        .query_map([playlist], |row| row.get(0))?
        .collect::<Result<_, _>>()?)
}

fn insert_entries(tx: &Transaction, playlist: i64, tracks: &[i64]) -> Result<(), ScanError> {
    let mut insert = tx.prepare(
        "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
    )?;
    for (position, track) in tracks.iter().enumerate() {
        insert.execute(params![
            playlist,
            track,
            i64::try_from(position).unwrap_or(i64::MAX)
        ])?;
    }
    Ok(())
}

/// Deletes the desktop-owned playlists whose file no longer exists.
fn remove_gone(tx: &Transaction, playlists: &MirrorPlaylists) -> Result<(), ScanError> {
    let present: HashSet<&str> = playlists
        .read
        .iter()
        .map(|playlist| playlist.file.as_str())
        .chain(playlists.unreadable.iter().map(String::as_str))
        .collect();
    let owned: Vec<(i64, String)> = tx
        .prepare("SELECT id, mirror_path FROM playlists WHERE mirror_path IS NOT NULL")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut removed = false;
    for (id, file) in owned {
        if present.contains(file.as_str()) {
            continue;
        }
        tx.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
        crate::events::record(tx, "playlist", &id.to_string(), "delete")?;
        removed = true;
    }
    if removed {
        close_playlist_gaps(tx)?;
    }
    Ok(())
}
