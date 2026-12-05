//! Reattaches track identities when a restored SAF library is selected under
//! a different root. This path is gated by an explicit previous root and
//! requires one unambiguous source-owned relative key match.

use std::path::Path;

use crate::library::source::LibrarySource;

use super::{move_detect, PreviousRoot, ScanError};

pub(super) fn find_candidate(
    source: &dyn LibrarySource,
    tx: &rusqlite::Transaction<'_>,
    previous: &PreviousRoot,
    new_root: &Path,
    new_path: &Path,
    file_size: i64,
    duration_ms: i64,
) -> Result<Option<move_detect::MoveCandidate>, ScanError> {
    let Some(new_key) = source.adoption_key(new_root, new_path) else {
        return Ok(None);
    };
    let mut statement = tx.prepare(
        "SELECT path, min(id), max(segment_index), max(duration_ms), max(segment_end_ms) \
         FROM tracks WHERE removed_at IS NULL AND file_size = ?1 \
         GROUP BY path",
    )?;
    let rows = statement
        .query_map([file_size], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<i64>>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut candidates = Vec::new();
    for (path_text, id, max_segment_index, row_duration, segment_end) in rows {
        let old_path = Path::new(&path_text);
        if !old_path.starts_with(&previous.path) {
            continue;
        }
        let Some(old_key) = source.adoption_key(&previous.path, old_path) else {
            continue;
        };
        let old_duration = if max_segment_index > 0 {
            segment_end.unwrap_or(row_duration)
        } else {
            row_duration
        };
        if old_key == new_key
            && (i128::from(old_duration) - i128::from(duration_ms)).abs()
                <= i128::from(move_detect::MOVE_MATCH_TOLERANCE_MS)
        {
            candidates.push(move_detect::MoveCandidate {
                id,
                path: path_text,
                segmented: max_segment_index > 0,
            });
        }
    }
    match candidates.len() {
        1 => Ok(candidates.pop()),
        count if count > 1 => {
            tracing::warn!(count, "ambiguous previous-root candidates; not guessing");
            Ok(None)
        }
        _ => Ok(None),
    }
}
