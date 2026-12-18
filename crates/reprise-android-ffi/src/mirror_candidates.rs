//! Where on a document tree the desktop mirror may sit.
//!
//! Core probes the mirror's metadata list at the places named here. It cannot
//! derive a provider's document addresses itself, so the Android adapter does:
//! a document's address is its tree's address, `/document/`, and its percent-
//! encoded document id, and an external-storage document id is the volume, a
//! colon, and the path below it (`primary:Music/Reprise`).

use std::path::PathBuf;

use reprise_core::device_sync::track_metadata_list::FILE_NAME;
use reprise_core::library::scanner::{MirrorCandidate, MirrorCandidates};

use crate::source::decode_percent;

const MIRROR_FOLDER: &str = "Reprise";
const MUSIC_FOLDER: &str = "Music";

/// The candidates for the tree at `tree_uri`: the tree itself, the mirror folder
/// inside it, and — for a tree that is a whole storage volume (`primary:`) —
/// `Music/Reprise` below it. A tree that is not an external-storage tree has no
/// subtree candidates.
pub(crate) fn mirror_candidates(tree_uri: &str) -> MirrorCandidates {
    let Some(tree_id) = tree_uri
        .rsplit_once("/tree/")
        .and_then(|(_, encoded)| decode_percent(encoded))
    else {
        return MirrorCandidates {
            root: PathBuf::from(tree_uri),
            root_list: PathBuf::from(format!("{tree_uri}/{FILE_NAME}")),
            subtrees: Vec::new(),
        };
    };
    let document = |id: &str| PathBuf::from(format!("{tree_uri}/document/{}", encode_id(id)));
    let candidate = |id: String| MirrorCandidate {
        metadata_list: document(&child_id(&id, FILE_NAME)),
        directory: document(&id),
    };
    let mut subtrees = vec![candidate(child_id(&tree_id, MIRROR_FOLDER))];
    if tree_id.ends_with(':') {
        subtrees.push(candidate(child_id(
            &child_id(&tree_id, MUSIC_FOLDER),
            MIRROR_FOLDER,
        )));
    }
    MirrorCandidates {
        root: PathBuf::from(tree_uri),
        root_list: document(&child_id(&tree_id, FILE_NAME)),
        subtrees,
    }
}

/// The id of `name` inside the document `parent`. A volume root (`primary:`)
/// already ends in its separator.
fn child_id(parent: &str, name: &str) -> String {
    if parent.ends_with(':') || parent.ends_with('/') {
        format!("{parent}{name}")
    } else {
        format!("{parent}/{name}")
    }
}

/// Percent-encodes a document id the way `android.net.Uri.encode` does: only
/// ASCII letters, digits and `_-!.~'()*` stay as they are.
fn encode_id(id: &str) -> String {
    let mut encoded = String::with_capacity(id.len());
    for byte in id.bytes() {
        if byte.is_ascii_alphanumeric() || b"_-!.~'()*".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUTHORITY: &str = "content://com.android.externalstorage.documents/tree";

    #[test]
    fn a_music_tree_looks_for_the_mirror_beside_its_own_files() {
        let tree = format!("{AUTHORITY}/primary%3AMusic");

        let candidates = mirror_candidates(&tree);

        assert_eq!(
            candidates.root_list,
            PathBuf::from(format!(
                "{tree}/document/primary%3AMusic%2Freprise-track-metadata.rpl"
            ))
        );
        assert_eq!(
            candidates.subtrees,
            [MirrorCandidate {
                directory: PathBuf::from(format!("{tree}/document/primary%3AMusic%2FReprise")),
                metadata_list: PathBuf::from(format!(
                    "{tree}/document/primary%3AMusic%2FReprise%2Freprise-track-metadata.rpl"
                )),
            }]
        );
    }

    #[test]
    fn a_whole_storage_tree_also_looks_in_music_reprise() {
        let tree = format!("{AUTHORITY}/primary%3A");

        let candidates = mirror_candidates(&tree);

        assert_eq!(
            candidates.root_list,
            PathBuf::from(format!(
                "{tree}/document/primary%3Areprise-track-metadata.rpl"
            ))
        );
        let directories: Vec<_> = candidates
            .subtrees
            .iter()
            .map(|candidate| candidate.directory.clone())
            .collect();
        assert_eq!(
            directories,
            [
                PathBuf::from(format!("{tree}/document/primary%3AReprise")),
                PathBuf::from(format!("{tree}/document/primary%3AMusic%2FReprise")),
            ]
        );
    }

    #[test]
    fn a_tree_that_is_not_a_document_tree_has_only_its_own_list() {
        let candidates = mirror_candidates("/some/folder");

        assert!(candidates.subtrees.is_empty());
        assert_eq!(
            candidates.root_list,
            PathBuf::from("/some/folder/reprise-track-metadata.rpl")
        );
    }

    #[test]
    fn ids_are_encoded_like_android_does() {
        assert_eq!(
            encode_id("primary:Music/My Album"),
            "primary%3AMusic%2FMy%20Album"
        );
        assert_eq!(encode_id("a_b-c.d~e"), "a_b-c.d~e");
    }
}
