use reprise_core::device_sync::mobile_import::AnalysisImportOutcome;

use crate::track_analysis::AndroidAnalysisOutcome;
use crate::{LibraryError, MusicLibrary};

#[uniffi::export]
impl MusicLibrary {
    /// The document URI of the desktop mirror the last scan followed, or `None`
    /// when the last scan found none. The phone writes its listens-back report
    /// into this folder and reads the desktop's acknowledgement from it; with
    /// no mirror the report belongs in the granted tree's root, as before.
    pub fn mirror_root_uri(&self) -> Result<Option<String>, LibraryError> {
        let reader = self.reader()?;
        reprise_core::library::scanner::followed_mirror_root(&reader).map_err(database_error)
    }

    /// Imports desktop rendering data for the track being presented, or —
    /// when no usable sidecar exists — computes it from the file itself
    /// (decision 5 of the mother plan). A tree that is not registered yet,
    /// missing sidecars, and malformed sidecars are ordinary no-data
    /// outcomes, not errors; they trigger the compute path rather than
    /// ending the call.
    pub fn import_track_analysis(
        &self,
        track_id: i64,
    ) -> Result<AndroidAnalysisOutcome, LibraryError> {
        match self.import_via_sidecar(track_id)? {
            AnalysisImportOutcome::Imported => Ok(AndroidAnalysisOutcome::Imported),
            AnalysisImportOutcome::AlreadyImported => Ok(AndroidAnalysisOutcome::AlreadyImported),
            AnalysisImportOutcome::PhoneSourceChanged => {
                Ok(AndroidAnalysisOutcome::PhoneSourceChanged)
            }
            AnalysisImportOutcome::Missing | AnalysisImportOutcome::Invalid => self
                .analysis_context()
                .compute(track_id, false, Some(&self.analysis_backfill), None),
        }
    }
}

impl MusicLibrary {
    /// The sidecar half of [`import_track_analysis`]: reads and imports the
    /// SAF sidecar registered for this track, if any. A tree that has not
    /// been registered yet is equivalent to a missing sidecar because the
    /// phone-side compute path does not need the tree.
    fn import_via_sidecar(&self, track_id: i64) -> Result<AnalysisImportOutcome, LibraryError> {
        let (source, sidecar_path) = {
            let writer = self.writer()?;
            let source = match self.configured_tree() {
                Ok((_, source)) => source,
                Err(LibraryError::TreeNotConfigured) => {
                    return Ok(AnalysisImportOutcome::Missing);
                }
                Err(error) => return Err(error),
            };
            let sidecar_path =
                reprise_core::device_sync::mobile_import::analysis_sidecar_path_for_track(
                    &writer, track_id,
                )
                .map_err(database_error)?;
            (source, sidecar_path)
        };
        let Some(sidecar_path) = sidecar_path else {
            return Ok(AnalysisImportOutcome::Missing);
        };
        let Some(bytes) = reprise_core::device_sync::mobile_import::read_analysis_sidecar(
            source.as_ref(),
            track_id,
            &sidecar_path,
        ) else {
            return Ok(AnalysisImportOutcome::Missing);
        };
        let writer = self.writer()?;
        reprise_core::device_sync::mobile_import::import_analysis_bytes_for_track(
            &writer,
            track_id,
            &sidecar_path,
            &bytes,
        )
        .map_err(database_error)
    }
}

fn database_error(error: impl std::fmt::Display) -> LibraryError {
    LibraryError::Database {
        detail: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::os::fd::IntoRawFd;
    use std::path::PathBuf;
    use std::sync::{Arc, Weak};

    use reprise_core::device_sync::analysis_sidecar::AnalysisSidecar;
    use reprise_core::spectrogram::{TrackSourceFingerprint, TrackSpectrogram};

    use crate::source::{SafSource, SafSourceError, SourceChild, SourceFacts};
    use crate::{MusicLibrary, ScanProgressListener, ScanProgressUpdate, WindowRange};

    const ROOT: &str = "content://provider/tree/music";
    const TRACK: &str = "content://provider/document/audio-71.flac";
    const SIDECAR: &str = "content://provider/document/analysis-91.reprise-analysis";

    struct QuietProgress;

    impl ScanProgressListener for QuietProgress {
        fn on_progress(&self, _progress: ScanProgressUpdate) {}
    }

    struct SyncedTrackSource {
        audio: PathBuf,
        sidecar: PathBuf,
        library: Weak<MusicLibrary>,
    }

    impl SafSource for SyncedTrackSource {
        fn residence_token(&self, _uri: String) -> Result<Option<i64>, SafSourceError> {
            Ok(Some(71))
        }

        fn probe(
            &self,
            uri: String,
            _follow_links: bool,
        ) -> Result<Option<SourceFacts>, SafSourceError> {
            if uri != ROOT {
                // The scan looks for a desktop mirror before it walks.
                assert!(uri.contains("reprise-track-metadata.rpl"), "{uri}");
                return Ok(None);
            }
            Ok(Some(SourceFacts {
                display_name: Some("Music".into()),
                is_file: false,
                is_directory: true,
                size_bytes: None,
                modified_unix_ms: None,
                document_id: "opaque-root".into(),
            }))
        }

        fn list_children(&self, uri: String) -> Result<Vec<SourceChild>, SafSourceError> {
            assert_eq!(uri, ROOT);
            Ok(vec![
                SourceChild {
                    uri: TRACK.into(),
                    display_name: Some("Artist - Song.flac".into()),
                    is_file: true,
                    is_directory: false,
                    size_bytes: Some(std::fs::metadata(&self.audio).unwrap().len()),
                    modified_unix_ms: Some(1_775_000_000_000),
                    document_id: "opaque-track".into(),
                },
                SourceChild {
                    uri: SIDECAR.into(),
                    display_name: Some("Artist - Song.reprise-analysis".into()),
                    is_file: true,
                    is_directory: false,
                    size_bytes: Some(std::fs::metadata(&self.sidecar).unwrap().len()),
                    modified_unix_ms: Some(1_775_000_000_000),
                    document_id: "opaque-sidecar".into(),
                },
            ])
        }

        fn open_read_fd(&self, uri: String) -> Result<i32, SafSourceError> {
            let path = match uri.as_str() {
                TRACK => &self.audio,
                SIDECAR => {
                    let library = self.library.upgrade().expect("library still open");
                    assert!(
                        library.writer.try_lock().is_ok(),
                        "the SAF sidecar read must not hold the app-wide library lock"
                    );
                    &self.sidecar
                }
                _ => {
                    return Err(SafSourceError::Io {
                        detail: format!("unexpected document {uri}"),
                    });
                }
            };
            File::open(path)
                .map(IntoRawFd::into_raw_fd)
                .map_err(|error| SafSourceError::Io {
                    detail: error.to_string(),
                })
        }
    }

    #[test]
    fn music_library_trigger_imports_a_discovered_saf_sidecar() {
        let directory = tempfile::tempdir().unwrap();
        let audio = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../android/app/src/main/assets/sine.flac");
        let sidecar_path = directory.path().join("sidecar.bin");
        let sidecar = AnalysisSidecar::new(
            TrackSourceFingerprint {
                mtime_seconds: 1,
                size_bytes: 2,
                device: Some(3),
                inode: Some(4),
            },
            TrackSpectrogram::from_cells(vec![17; 48]).unwrap(),
            vec![19, 23],
            None,
        )
        .encode()
        .unwrap();
        std::fs::write(&sidecar_path, sidecar).unwrap();
        let library = Arc::new(
            MusicLibrary::open(
                directory.path().to_str().unwrap(),
                directory.path().join("cache").to_str().unwrap(),
            )
            .unwrap(),
        );
        library
            .set_tree_uri(
                ROOT.into(),
                Box::new(SyncedTrackSource {
                    audio,
                    sidecar: sidecar_path,
                    library: Arc::downgrade(&library),
                }),
                true,
            )
            .unwrap();
        library.scan(Box::new(QuietProgress)).unwrap();
        let track = library
            .list_tracks(WindowRange {
                offset: 0,
                limit: 1,
            })
            .unwrap()
            .rows
            .remove(0);

        library.import_track_analysis(track.id).unwrap();

        let writer = library.writer().unwrap();
        assert_eq!(
            reprise_core::db::get_waveform_peaks(&writer, track.id).unwrap(),
            Some(vec![19, 23])
        );
        assert_eq!(
            reprise_core::db::get_track_spectrogram(&writer, track.id)
                .unwrap()
                .unwrap()
                .cells(),
            &[17; 48]
        );
    }
}
