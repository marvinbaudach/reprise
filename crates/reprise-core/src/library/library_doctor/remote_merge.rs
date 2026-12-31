//! Folding remote resolutions into a scan's local proposals: a remote value
//! takes the place of the local one it corrects, which stays on as its
//! fallback.

use std::collections::HashMap;

use super::local_rules::ReadTrack;
use super::remote;

pub(super) fn reuse_remote_results(
    read_tracks: &[ReadTrack],
    indices: &[usize],
    previous_tracks: &HashMap<i64, super::store::PreviousTrackScan>,
    proposals: &mut Vec<super::DoctorProposal>,
    unresolved_groups: &mut Vec<super::DoctorUnresolvedGroup>,
) {
    for track in indices.iter().map(|index| &read_tracks[*index]) {
        let track_id = track.reference.track_id;
        let Some(previous) = previous_tracks.get(&track_id) else {
            continue;
        };
        let reused_proposals = previous
            .proposals
            .iter()
            .filter(|proposal| proposal.source != super::ProposalSource::Local)
            .cloned()
            .map(|mut proposal| {
                proposal.local_fallback = None;
                // The undo belongs to the previous scan's journal, not to this scan.
                proposal.reverted = false;
                proposal
            })
            .collect();
        let reused_groups = previous
            .unresolved_groups
            .iter()
            .filter(|group| {
                group.members.first().map(|member| member.track_id) == Some(track_id)
                    && group
                        .candidates
                        .iter()
                        .any(|candidate| !candidate.evidence.is_empty())
            })
            .cloned()
            .map(|mut group| {
                group.local_fallback = None;
                if let Some(unscoped) = group.group_key.strip_suffix(&format!(":{track_id}")) {
                    group.group_key = unscoped.to_owned();
                }
                group
            })
            .collect();
        merge_remote_resolution(
            track_id,
            remote::RemoteResolution {
                proposals: reused_proposals,
                groups: reused_groups,
            },
            proposals,
            unresolved_groups,
        );
    }
}

pub(super) fn retain_track_fields(resolution: &mut remote::RemoteResolution) {
    resolution.proposals.retain(|proposal| {
        matches!(
            proposal.field,
            super::DoctorField::Title
                | super::DoctorField::Artist
                | super::DoctorField::RecordingMbid
        )
    });
    resolution.groups.retain(|group| {
        matches!(
            group.field,
            super::DoctorField::Title | super::DoctorField::Artist
        )
    });
}

pub(super) fn merge_remote_resolution(
    track_id: i64,
    mut resolution: remote::RemoteResolution,
    proposals: &mut Vec<super::DoctorProposal>,
    unresolved_groups: &mut Vec<super::DoctorUnresolvedGroup>,
) {
    let mut remote_proposals = Vec::with_capacity(resolution.proposals.len());
    for mut proposal in resolution.proposals.drain(..) {
        proposal.track_id = track_id;
        let same_local_target = proposals.iter().any(|local| {
            local.track_id == track_id
                && local.field == proposal.field
                && local.source == super::ProposalSource::Local
                && local.proposed == proposal.proposed
        });
        if same_local_target {
            continue;
        }
        proposal.local_fallback =
            take_local_fallback(proposals, unresolved_groups, track_id, proposal.field);
        remote_proposals.push(proposal);
    }
    for group in &mut resolution.groups {
        group.group_key = format!("{}:{track_id}", group.group_key);
        for member in &mut group.members {
            member.track_id = track_id;
        }
        group.local_fallback =
            take_local_fallback(proposals, unresolved_groups, track_id, group.field);
    }
    proposals.extend(remote_proposals);
    unresolved_groups.extend(resolution.groups);
}

fn take_local_fallback(
    proposals: &mut Vec<super::DoctorProposal>,
    groups: &mut Vec<super::DoctorUnresolvedGroup>,
    track_id: i64,
    field: super::DoctorField,
) -> Option<super::DoctorLocalFallback> {
    let proposal_position = proposals.iter().position(|proposal| {
        proposal.track_id == track_id
            && proposal.field == field
            && proposal.source == super::ProposalSource::Local
    });
    let proposal_fallback = proposal_position.map(|position| {
        let proposal = proposals.remove(position);
        super::DoctorLocalFallback::Proposal {
            proposed: proposal.proposed,
            confidence: proposal.confidence,
            problem_class: proposal.problem_class,
            reverted: false,
        }
    });
    let mut manual_fallback = None;
    for group in groups.iter_mut().filter(|group| group.field == field) {
        let current = group
            .members
            .iter()
            .find(|member| member.track_id == track_id)
            .map(|member| member.current.clone());
        if let Some(current) = current {
            let original_members = group.members.clone();
            group.members.retain(|member| member.track_id != track_id);
            manual_fallback = Some(super::DoctorLocalFallback::Manual {
                group_key: group.group_key.clone(),
                candidates: group.candidates.clone(),
                members: original_members,
            });
            if let Some(candidate) = group
                .candidates
                .iter_mut()
                .find(|candidate| candidate.value == current)
            {
                candidate.count = candidate.count.saturating_sub(1);
            }
            group.candidates.retain(|candidate| candidate.count > 0);
        }
    }
    groups.retain(|group| group.members.len() > 1 && group.candidates.len() > 1);
    proposal_fallback.or(manual_fallback)
}
