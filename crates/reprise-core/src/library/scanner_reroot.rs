//! Reattaches track identities when a restored SAF library is selected under
//! a different root. This path is gated by an explicit previous root and
//! requires one unambiguous source-owned relative key match.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::path::Path;

use crate::library::source::LibrarySource;

use super::{move_detect, PreviousRoot, ScanError};

/// An old row (or CUE segment set) that a new file could take over.
struct OldFile {
    candidate: move_detect::MoveCandidate,
    duration_ms: i64,
}

/// `(adoption key, file size)` to the old files that carry it.
type OldFiles = HashMap<(String, i64), Vec<OldFile>>;

/// The previous root of one scan together with its rows, read once on the
/// first lookup instead of once per new file.
pub(super) struct Reattach<'a> {
    previous: &'a PreviousRoot,
    old_files: OnceCell<OldFiles>,
}

impl<'a> Reattach<'a> {
    pub(super) fn new(previous: &'a PreviousRoot) -> Self {
        Self {
            previous,
            old_files: OnceCell::new(),
        }
    }

    pub(super) fn find_candidate(
        &self,
        source: &dyn LibrarySource,
        tx: &rusqlite::Transaction<'_>,
        new_root: &Path,
        new_path: &Path,
        file_size: i64,
        duration_ms: i64,
    ) -> Result<Option<move_detect::MoveCandidate>, ScanError> {
        let Some(new_key) = source.adoption_key(new_root, new_path) else {
            return Ok(None);
        };
        let old_files = match self.old_files.get() {
            Some(loaded) => loaded,
            None => {
                let loaded = load_old_files(source, tx, &self.previous.path)?;
                self.old_files.get_or_init(|| loaded)
            }
        };
        let mut candidates: Vec<&OldFile> = old_files
            .get(&(new_key, file_size))
            .into_iter()
            .flatten()
            .filter(|old| {
                (i128::from(old.duration_ms) - i128::from(duration_ms)).abs()
                    <= i128::from(move_detect::MOVE_MATCH_TOLERANCE_MS)
            })
            .collect();
        match candidates.len() {
            1 => Ok(candidates.pop().map(|old| move_detect::MoveCandidate {
                id: old.candidate.id,
                path: old.candidate.path.clone(),
                segmented: old.candidate.segmented,
            })),
            count if count > 1 => {
                tracing::warn!(count, "ambiguous previous-root candidates; not guessing");
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}

/// Every present row under the previous root, grouped by file, filed under the
/// key its source derives for it.
fn load_old_files(
    source: &dyn LibrarySource,
    tx: &rusqlite::Transaction<'_>,
    previous_root: &Path,
) -> Result<OldFiles, ScanError> {
    let mut statement = tx.prepare(
        "SELECT path, max(file_size), min(id), max(segment_index), max(duration_ms), \
         max(segment_end_ms) FROM tracks WHERE removed_at IS NULL GROUP BY path",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<i64>>(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut old_files = OldFiles::new();
    for (path_text, file_size, id, max_segment_index, row_duration, segment_end) in rows {
        let old_path = Path::new(&path_text);
        if !old_path.starts_with(previous_root) {
            continue;
        }
        let Some(old_key) = source.adoption_key(previous_root, old_path) else {
            continue;
        };
        let segmented = max_segment_index > 0;
        let duration_ms = if segmented {
            segment_end.unwrap_or(row_duration)
        } else {
            row_duration
        };
        old_files
            .entry((old_key, file_size))
            .or_default()
            .push(OldFile {
                candidate: move_detect::MoveCandidate {
                    id,
                    path: path_text,
                    segmented,
                },
                duration_ms,
            });
    }
    Ok(old_files)
}
