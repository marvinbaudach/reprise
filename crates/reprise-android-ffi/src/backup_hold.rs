use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::library_types::{LibraryError, DATABASE_FILE_NAME};

/// Keeps the library database still while the platform's backup agent copies
/// the files. A thin adapter over [`reprise_core::db::BackupHold`].
#[derive(uniffi::Object)]
pub struct DatabaseBackupHold {
    hold: Mutex<Option<reprise_core::db::BackupHold>>,
}

#[uniffi::export]
impl DatabaseBackupHold {
    /// Takes the database's write lock, waiting up to `wait_millis`. Yields no
    /// object when the app's private directory holds no database.
    #[uniffi::constructor]
    pub fn acquire(
        app_private_directory: &str,
        wait_millis: u64,
    ) -> Result<Option<Arc<Self>>, LibraryError> {
        let path = Path::new(app_private_directory).join(DATABASE_FILE_NAME);
        let hold = reprise_core::db::BackupHold::acquire(&path, Duration::from_millis(wait_millis))
            .map_err(database_error)?;
        Ok(hold.map(|hold| {
            Arc::new(Self {
                hold: Mutex::new(Some(hold)),
            })
        }))
    }

    /// Lets the database go. Calling it again is a no-op.
    pub fn release(&self) -> Result<(), LibraryError> {
        let hold = self
            .hold
            .lock()
            .map_err(|_| LibraryError::Database {
                detail: "backup hold poisoned by an earlier panic".to_owned(),
            })?
            .take();
        match hold {
            Some(hold) => hold.release().map_err(database_error),
            None => Ok(()),
        }
    }
}

fn database_error(error: reprise_core::db::DbError) -> LibraryError {
    LibraryError::Database {
        detail: error.to_string(),
    }
}

#[cfg(test)]
#[path = "backup_hold_tests.rs"]
mod tests;
