use std::path::Path;

use super::remote::{RemoteProviderError, RemoteResolution, RemoteResolver};
use super::*;
use crate::fingerprint::FingerprintBackend;
use lofty::file::TaggedFileExt;
use lofty::prelude::*;

pub(super) fn raw_date_flac(dir: &Path, name: &str, date: &str) -> std::path::PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sine.flac");
    let path = dir.join(name);
    std::fs::copy(source, &path).unwrap();
    let mut tagged = lofty::read_from_path(&path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.set_title("Track".into());
    tag.set_artist("Artist".into());
    tag.set_album("Album".into());
    tag.insert_text(lofty::tag::ItemKey::RecordingDate, date.to_owned());
    tagged
        .primary_tag()
        .unwrap()
        .save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    path
}

pub(super) struct YearResolver {
    pub(super) current: DoctorValue,
    pub(super) proposed: DoctorValue,
}

impl RemoteResolver for YearResolver {
    fn resolve_track(
        &mut self,
        _: &RemoteTrackMetadata,
        _: &Path,
        _: Option<&dyn FingerprintBackend>,
        _: Option<&remote::AlbumMatch>,
        _: &mut dyn FnMut() -> ScanControl,
    ) -> Result<RemoteResolution, RemoteProviderError> {
        Ok(RemoteResolution {
            proposals: vec![DoctorProposal {
                track_id: 0,
                field: DoctorField::Year,
                current: self.current.clone(),
                proposed: self.proposed.clone(),
                source: ProposalSource::MusicBrainz,
                confidence: 95,
                preselected: false,
                reverted: false,
                never_preselect: false,
                problem_class: ProblemClass::MissingWrongYear,
                resolved_release_mbid: None,
                evidence: Vec::new(),
                local_fallback: None,
            }],
            groups: Vec::new(),
        })
    }
}

pub(super) fn set_raw_date(path: &Path, date: &str) {
    let mut tagged = lofty::read_from_path(path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.remove_date();
    tag.insert_text(lofty::tag::ItemKey::RecordingDate, date.to_owned());
    tag.save_to_path(path, lofty::config::WriteOptions::default())
        .unwrap();
}
