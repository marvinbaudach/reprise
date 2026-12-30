use std::collections::HashSet;

use rusqlite::{params, Connection};

use super::{DoctorError, DoctorField, LibraryDoctor};

/// The `(track, field)` pairs this scan's own tag-write job has on disk.
///
/// The one place that SQL lives. `queries::doctor` used to carry its own copy,
/// and the sidebar count and the result page drifted apart as a result. A
/// revert sets these rows back to `reverted`, so an undone fix leaves this set
/// and becomes a finding again.
pub fn written_pairs(
    conn: &Connection,
    scan_id: i64,
) -> Result<HashSet<(i64, DoctorField)>, rusqlite::Error> {
    journal_pairs(conn, scan_id, "applied")
}

/// The `(track, field)` pairs this scan's own tag-write jobs wrote and an Undo
/// took back. A pair written again afterwards is also in [`written_pairs`],
/// which wins.
pub fn reverted_pairs(
    conn: &Connection,
    scan_id: i64,
) -> Result<HashSet<(i64, DoctorField)>, rusqlite::Error> {
    journal_pairs(conn, scan_id, "reverted")
}

fn journal_pairs(
    conn: &Connection,
    scan_id: i64,
    outcome: &str,
) -> Result<HashSet<(i64, DoctorField)>, rusqlite::Error> {
    let mut statement = conn.prepare(
        "SELECT f.track_id, v.field FROM tag_write_journal v \
         JOIN tag_write_job_files f ON v.file_id = f.id \
         JOIN tag_write_jobs j ON j.id = f.job_id \
         WHERE j.scan_id = ?1 AND j.kind = 'doctor_apply' AND v.outcome = ?2",
    )?;
    let pairs = statement
        .query_map(params![scan_id, outcome], |row| {
            let raw_field = row.get::<_, String>(1)?;
            let field = DoctorField::parse(&raw_field).ok_or_else(|| {
                rusqlite::Error::InvalidColumnType(1, raw_field, rusqlite::types::Type::Text)
            })?;
            Ok((row.get::<_, i64>(0)?, field))
        })?
        .collect::<Result<HashSet<_>, _>>()?;
    Ok(pairs)
}

/// Marks one applied field of `source_job_id` as undone, and returns how many
/// journal rows matched.
///
/// An undone fix is an open finding again, also on a scan the user had already
/// acknowledged, so the acknowledgement goes with it. Without that the result
/// page and the review list the finding while the sidebar badge stays empty.
pub(super) fn mark_source_reverted(
    conn: &Connection,
    source_job_id: i64,
    track_id: i64,
    field: &str,
) -> Result<usize, rusqlite::Error> {
    let changed = conn.execute(
        "UPDATE tag_write_journal SET outcome='reverted' \
         WHERE file_id=(SELECT id FROM tag_write_job_files \
           WHERE job_id=?1 AND track_id=?2) \
           AND field=?3 AND outcome='applied'",
        params![source_job_id, track_id, field],
    )?;
    if changed > 0 {
        conn.execute(
            "UPDATE library_doctor_state SET reviewed_scan_id=NULL \
             WHERE reviewed_scan_id=(SELECT scan_id FROM tag_write_jobs WHERE id=?1)",
            [source_job_id],
        )?;
    }
    Ok(changed)
}

impl LibraryDoctor<'_> {
    /// The fields this scan's Doctor jobs still have on disk, one entry per
    /// track and field. After a partial or cancelled Undo this is what remains
    /// applied.
    pub fn fields_still_applied(&self, scan_id: i64) -> Result<Vec<DoctorField>, DoctorError> {
        Ok(written_pairs(self.conn, scan_id)?
            .into_iter()
            .map(|(_, field)| field)
            .collect())
    }
}
