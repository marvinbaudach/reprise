use std::collections::{HashMap, HashSet};

use lofty::tag::items::Timestamp;

use crate::library::tag_mutation::{read_tag_field_values, GuardedTagField};

use super::{DoctorField, DoctorProposal, DoctorTrackRef, DoctorUnresolvedGroup, DoctorValue};

pub(super) fn refresh_year_values(
    tracks: &[DoctorTrackRef],
    proposals: &mut Vec<DoctorProposal>,
    groups: &mut [DoctorUnresolvedGroup],
    mut publish_progress: impl FnMut(usize) -> bool,
) -> bool {
    let grouped_tracks = groups
        .iter()
        .filter(|group| group.field == DoctorField::Year)
        .flat_map(|group| group.members.iter().map(|member| member.track_id))
        .collect::<HashSet<_>>();
    let mut target_ids = proposals
        .iter()
        .filter(|proposal| proposal.field == DoctorField::Year)
        .map(|proposal| proposal.track_id)
        .chain(grouped_tracks.iter().copied())
        .collect::<Vec<_>>();
    target_ids.sort_unstable();
    target_ids.dedup();
    let paths = tracks
        .iter()
        .map(|track| (track.track_id, track.path.clone()))
        .collect::<HashMap<_, _>>();
    let mut current_values = HashMap::new();
    for (position, track_id) in target_ids.iter().enumerate() {
        if !publish_progress(position) {
            return false;
        }
        let Some(path) = paths.get(track_id) else {
            continue;
        };
        if let Ok(values) = read_tag_field_values(path, &[GuardedTagField::Year]) {
            if let Some((_, raw)) = values.into_iter().next() {
                current_values.insert(*track_id, doctor_year_value(raw));
            }
        }
    }
    for proposal in proposals
        .iter_mut()
        .filter(|proposal| proposal.field == DoctorField::Year)
    {
        if let Some(current) = current_values.get(&proposal.track_id) {
            proposal.current = current.clone();
        }
    }
    for group in groups
        .iter_mut()
        .filter(|group| group.field == DoctorField::Year)
    {
        for member in &mut group.members {
            if let Some(current) = current_values.get(&member.track_id) {
                member.current = current.clone();
            }
        }
    }
    proposals.retain(|proposal| {
        proposal.field != DoctorField::Year
            || grouped_tracks.contains(&proposal.track_id)
            || year_of(&proposal.current) != year_of(&proposal.proposed)
    });
    true
}

fn doctor_year_value(raw: Option<String>) -> DoctorValue {
    raw.map_or(DoctorValue::Empty, |text| {
        text.parse::<u16>()
            .ok()
            .filter(|year| year.to_string() == text)
            .map_or(DoctorValue::Text(text), |year| {
                DoctorValue::Year(u32::from(year))
            })
    })
}

fn year_of(value: &DoctorValue) -> Option<u32> {
    match value {
        DoctorValue::Year(year) => Some(*year),
        DoctorValue::Text(text) => {
            Timestamp::parse(&mut text.as_bytes(), lofty::config::ParsingMode::Relaxed)
                .ok()
                .flatten()
                .map(|date| u32::from(date.year))
        }
        DoctorValue::Empty => None,
    }
}

pub(super) fn year_values_equal(left: &DoctorValue, right: &DoctorValue) -> bool {
    matches!((year_of(left), year_of(right)), (Some(left), Some(right)) if left == right)
}
