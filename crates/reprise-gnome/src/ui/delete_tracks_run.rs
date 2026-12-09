//! The worker half of remove-from-library and move-to-trash: runs off the GTK
//! thread against its own database handle.

use std::path::{Path, PathBuf};

use super::{DeleteMode, DeleteReport};
use crate::ui::strings;

/// Why the removal worker could not open its own database handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RemovalOpenError {
    /// A newer Reprise migrated the database while this window kept running.
    SchemaTooNew {
        found: i64,
    },
    Other,
}

impl RemovalOpenError {
    /// A static identifier for the log; never carries a path or message.
    pub(super) fn kind(self) -> &'static str {
        match self {
            Self::SchemaTooNew { .. } => "schema_too_new",
            Self::Other => "other",
        }
    }

    /// The toast the main thread shows for this failure.
    pub(super) fn toast(self) -> &'static str {
        match self {
            Self::SchemaTooNew { .. } => strings::DELETE_RESTART_REQUIRED,
            Self::Other => strings::DELETE_DATABASE_UNAVAILABLE,
        }
    }
}

/// Opens the removal worker's own handle, naming a database that a newer
/// binary has migrated apart from every other open failure.
pub(super) fn open_for_removal(path: &Path) -> Result<reprise_core::db::Db, RemovalOpenError> {
    reprise_core::db::Db::open_migrated(Some(path)).map_err(|error| match error {
        reprise_core::db::DbError::SchemaTooNew { found, .. } => {
            RemovalOpenError::SchemaTooNew { found }
        }
        _ => RemovalOpenError::Other,
    })
}

/// How many whole audio files trashing `tracks` moves to Trash, and how many
/// CUE tracks it only hides because their file holds tracks not selected.
pub(super) fn trash_counts(db: &reprise_core::db::Db, tracks: &[(i64, PathBuf)]) -> (usize, usize) {
    let plan = reprise_core::library::trash_tracks::plan_file_trash(db, tracks);
    (plan.files.len(), plan.hidden.len())
}

pub(super) fn run_delete(
    db: &reprise_core::db::Db,
    tracks: &[(i64, PathBuf)],
    mode: DeleteMode,
) -> DeleteReport {
    match mode {
        DeleteMode::Remove => {
            match reprise_core::queries::exclude_tracks_matching_paths(db, tracks, now_unix()) {
                Ok(removed_ids) => {
                    let failures = tracks.len().saturating_sub(removed_ids.len());
                    DeleteReport {
                        removed_ids,
                        hidden: 0,
                        failures,
                    }
                }
                Err(error) => {
                    tracing::error!(%error, "remove-from-library transaction failed");
                    DeleteReport {
                        removed_ids: Vec::new(),
                        hidden: 0,
                        failures: tracks.len(),
                    }
                }
            }
        }
        DeleteMode::Trash => {
            let report = match reprise_platform_linux::trash::Session::open() {
                Ok(session) => {
                    reprise_core::library::trash_tracks::trash_tracks_with(db, tracks, |path| {
                        session.delete(path)
                    })
                }
                Err(error) => {
                    reprise_core::library::trash_tracks::trash_tracks_with(db, tracks, |_| {
                        Err(error.clone())
                    })
                }
            };
            for failure in &report.failures {
                tracing::warn!(id = failure.id, path = %failure.path.display(), error = %failure.error, "move-to-trash failed");
            }
            DeleteReport {
                removed_ids: report.removed_ids,
                hidden: report.hidden_ids.len(),
                failures: report.failures.len(),
            }
        }
    }
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schema_newer_than_the_binary_asks_for_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.db");
        let too_new = reprise_core::db::SUPPORTED_SCHEMA_VERSION + 1;
        let db = reprise_core::db::Db::open_migrated(Some(&path)).unwrap();
        crate::test_db::connection(&db)
            .pragma_update(None, "user_version", too_new)
            .unwrap();
        drop(db);

        let error = open_for_removal(&path).err();

        assert_eq!(
            error,
            Some(RemovalOpenError::SchemaTooNew { found: too_new })
        );
        assert_eq!(
            error.map(RemovalOpenError::toast),
            Some(strings::DELETE_RESTART_REQUIRED)
        );
        assert_eq!(error.map(RemovalOpenError::kind), Some("schema_too_new"));
    }

    #[test]
    fn an_unusable_path_keeps_the_generic_toast() {
        let dir = tempfile::tempdir().unwrap();
        // A regular file where the database's parent directory would have to be.
        let blocker = dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"").unwrap();
        let path = blocker.join("library.db");

        let error = open_for_removal(&path).err();

        assert_eq!(error, Some(RemovalOpenError::Other));
        assert_eq!(
            error.map(RemovalOpenError::toast),
            Some(strings::DELETE_DATABASE_UNAVAILABLE)
        );
        assert_eq!(error.map(RemovalOpenError::kind), Some("other"));
    }
}
