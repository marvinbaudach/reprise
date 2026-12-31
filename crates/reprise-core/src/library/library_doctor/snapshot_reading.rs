use rusqlite::{params, Connection, OptionalExtension};

use super::super::{
    store::{qualified_present, track_ref_is_stale},
    DoctorError, DoctorTrackRef,
};
use crate::library::tag_edit::EditableTags;

pub(super) struct SnapshotReading {
    pub(super) stamp: (i64, i64),
    pub(super) tags: EditableTags,
}

/// Reads the stored tags and fingerprint when the snapshot still matches the
/// registered track, using the same reference equality as `stale_flags`.
pub(super) fn current_snapshot_reading(
    conn: &Connection,
    job_id: i64,
    file_id: i64,
    track_id: i64,
) -> Result<Option<SnapshotReading>, DoctorError> {
    let references = conn
        .query_row(
            &format!(
                "SELECT s.track_id, s.path, s.file_mtime, s.file_size, s.device, s.inode, \
                        t.id, t.path, t.file_mtime, t.file_size, t.device, t.inode, \
                        s.read_ok, s.title, s.artist, s.album, s.album_artist, s.year, \
                        s.track_no, s.genre \
                 FROM tag_write_jobs j \
                 JOIN tag_write_job_files f ON f.job_id=j.id \
                 JOIN library_doctor_scan_tracks s \
                   ON s.scan_id=j.scan_id AND s.track_id=f.track_id \
                 LEFT JOIN tracks t ON t.id=s.track_id AND {} \
                 WHERE j.id=?1 AND f.id=?2 AND f.track_id=?3",
                qualified_present("t")
            ),
            params![job_id, file_id, track_id],
            |row| {
                let snapshot = DoctorTrackRef {
                    track_id: row.get(0)?,
                    path: std::path::PathBuf::from(row.get::<_, String>(1)?),
                    file_mtime: row.get(2)?,
                    file_size: row.get(3)?,
                    device: row.get(4)?,
                    inode: row.get(5)?,
                };
                let current = match row.get::<_, Option<i64>>(6)? {
                    Some(track_id) => Some(DoctorTrackRef {
                        track_id,
                        path: std::path::PathBuf::from(row.get::<_, String>(7)?),
                        file_mtime: row.get(8)?,
                        file_size: row.get(9)?,
                        device: row.get(10)?,
                        inode: row.get(11)?,
                    }),
                    None => None,
                };
                let tags = if row.get::<_, bool>(12)? {
                    Some(EditableTags {
                        title: row.get(13)?,
                        artist: row.get(14)?,
                        album: row.get(15)?,
                        album_artist: row.get(16)?,
                        year: row.get(17)?,
                        track_no: row.get(18)?,
                        genre: row.get(19)?,
                    })
                } else {
                    None
                };
                Ok((snapshot, current, tags))
            },
        )
        .optional()?;
    let Some((snapshot, current, Some(tags))) = references else {
        return Ok(None);
    };
    if track_ref_is_stale(&snapshot, current.as_ref()) {
        return Ok(None);
    }
    Ok(Some(SnapshotReading {
        stamp: (snapshot.file_mtime, snapshot.file_size),
        tags,
    }))
}
