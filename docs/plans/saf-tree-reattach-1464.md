---
slug: saf-tree-reattach-1464
worktree: /home/marvin/Projects/reprise-saf-tree-reattach-1464
branch: feature/saf-tree-reattach-1464
phase: refactored
codex_session:
created: 2026-12-05
---
# Re-chosen SAF tree reattaches the restored library (#1464)

## Problem

After an Android backup restore onto a new device, the stored tree grant is gone and the app
shows "Choose folder again". If the user picks a tree whose URI differs from the old one (another
folder name, an SD card with its own volume id), every file gets a new `tracks` row: rows are
keyed by the full document URI (`tracks.path`, `UNIQUE(path, segment_index)`), and the only
automatic adoption path, `scanner_move::valid_candidates`, requires the old row to be
`missing_since IS NOT NULL` or to probe `Absent`. Probing an old-tree URI without a grant yields
`Unknown` (`crates/reprise-android-ffi/src/source.rs:224`), and the new root's reconcile never
looks at old-root rows (`scanner_vanish::candidates_under_root`), so nothing is adopted. Ratings,
play counts, `last_played_at`, playlist entries and listen history (all keyed by `tracks.id`)
stay on rows the device can no longer reach.

## Facts the design rests on

- Android track paths are `content://<authority>/tree/<tree-doc-id>/document/<doc-id>`, built by
  `DocumentsContract.buildDocumentUriUsingTree` (`AndroidSafSource.kt:114-125`).
- For `com.android.externalstorage.documents` the document id is path-like:
  `primary:Music/Artist/t.flac` under tree id `primary:Music`; an SD card is `1234-ABCD:Music/…`.
  Other providers' ids are opaque.
- `set_tree_uri` (`crates/reprise-android-ffi/src/lib.rs:204-221`) overwrites the `library_root`
  setting and keeps nothing of the previous root. `LibrarySession.chooseTree` (Kotlin) always
  scans with `newTree = true`; nothing compares old and new tree.
- First-run and choose-again share the picker → `chooseTree` path; the settings page reuses it.
- `scanner_move::apply_file_identity` already performs a row-id-preserving adoption that keeps
  rating, play count, `added_at`, `last_played_at` (`scanner_move.rs:289-336`).
- `LibrarySource::relative_path` on SAF uses display names gathered during the walk, so it cannot
  describe rows of a tree that is not walked.

## Design

### D1 — Adoption key, owned by the source

New `LibrarySource` method `adoption_key(&self, root: &Path, at: &Path) -> Option<String>`:
a pure string function, no I/O, `None` = "no key, never adopt".
- Default (filesystem sources): `at.strip_prefix(root)` rendered as a `/`-joined string.
- SAF (`BridgedSource`): only when `at` starts with `<root>/document/`, the authority is
  `com.android.externalstorage.documents`, and the percent-decoded doc id starts with the
  decoded tree doc id followed by `/`. The key is the remainder (`Artist/t.flac`). Volume prefix
  (`primary:` vs `1234-ABCD:`) is deliberately not part of the key, so an SD card with a new
  volume id still matches. Any other authority → `None`.

### D2 — When adoption may happen

Only during a scan that follows a root change, and only for rows under the **previous** root:
- `set_tree_uri` reads the old `library_root` before overwriting it. If it differs from the new
  one, it persists it as setting `library_root_previous` (survives a process death between
  choosing and scanning). A successful scan of the new root clears it; a failed scan keeps it.
- The previous root is adopted from only when the caller says it is **unreachable**: Kotlin
  passes `previousTreeReadable = port.isTreeReadable(previous)` (persisted grant + probe). A
  user who deliberately switches collections still holds the old grant, so nothing is adopted —
  today's behaviour, unchanged. FFI: `set_tree_uri(tree_uri, source, previous_tree_readable)`.

### D3 — Match rule

A walked file with no row at its path (where today `find_move` returns `None`, before insert)
adopts an old-root row iff all hold:
1. the old row is under `library_root_previous` (`Path::starts_with`, same as vanish uses),
   `removed_at IS NULL`;
2. `adoption_key(previous_root, old.path) == adoption_key(new_root, new.path)`, both `Some`;
3. `file_size` equal and `|duration_ms − old.duration_ms| ≤ MOVE_MATCH_TOLERANCE_MS` (2 s);
4. exactly one old row qualifies (CUE segment sets: all segment rows of one file move together,
   reusing `move_segment_rows`); two or more → no adoption, a warning, as `find_move` does.

Tags are not compared: the same file is read again and its tags overwrite the row anyway, and
relative path + byte size is already a near-unique pair. Adoption goes through
`apply_file_identity`, so the row id and all user data stay.

### D4 — Unmatched previous-root rows

Out of scope: they stay as they are today. Follow-up issue to be filed (mark them missing with
a "previous folder" reason, or offer a purge), not built here.

### D5 — No migration

Only a new settings key. No schema change; lossless by construction (rows are adopted, never
deleted).

## Grill decisions (2026-12-05)

All four branches settled on the recommendation: adoption only when the previous tree has no
readable grant (D2); match on relative key + byte size + duration ±2 s, one candidate (D3);
unmatched previous-root rows stay and go to follow-up #1467 (D4); only
`com.android.externalstorage.documents`, volume prefix ignored (D1).

## Tasks (single strand, test-first)

1. Core: `adoption_key` on `LibrarySource` with the default impl; unit tests for the default.
2. Core: settings accessors `get/set/clear_library_root_previous` in `settings_api.rs`.
3. Core: new module `crates/reprise-core/src/library/scanner_reroot.rs` — candidate lookup for
   D3 and the call into `apply_file_identity`/`move_segment_rows`; hook in
   `scanner_entry::import_readable_entry` after `find_move` returns `None`. The scan entry point
   takes an optional `PreviousRoot { path }`; the clearing of the setting happens on scan
   success. Tests (`scanner_reroot_tests.rs`, fake source): adopts by key+size+duration keeping
   id/rating/play_count/playlist membership; refuses on size mismatch; refuses on ambiguity;
   refuses when no previous root is given; ignores rows outside the previous root; CUE set
   moves as a whole.
4. FFI: `adoption_key` for `BridgedSource` (D1) with tests for primary, SD-card volume change,
   non-externalstorage authority (`None`), percent-encoding of `/` and spaces.
5. FFI: `set_tree_uri(tree_uri, source, previous_tree_readable)` per D2; `scan` passes the
   previous root when set and the flag allowed it. FFI tests in `lib_tests.rs`: scan tree A,
   rate a track, `set_tree_uri(B, previous_tree_readable=false)`, scan → same track id, rating
   kept; with `previous_tree_readable=true` → a new row and the old one untouched.
6. Kotlin: `LibrarySession.chooseTree` reads the remembered tree before overwriting it and passes
   `isTreeReadable(previous)`; `AndroidLibrarySessionPort.configureTree` forwards it. JVM test
   with a fake port for both branches.
7. `docs/ux-rules.md`: read the intro and the Android library section; add or extend the rule
   that re-choosing the music folder after a restore keeps ratings, play counts and playlists,
   with its rule-named test, per the file's own proposal/status requirements.
8. Gates per AGENTS.md (fmt, clippy -D warnings, `cargo test --workspace`, core purity, the
   Android JVM suite for the Kotlin change, file-size rule).

## Parallelität

Not cut: one strand. Tasks 4–6 compile against the core API from tasks 1–3 (`adoption_key`,
the scan entry's `PreviousRoot`), and task 6 against the FFI signature from task 5 — every later
task needs the earlier one's result, so no disjoint file group exists that could go green on its
own before a merge.

Post-merge cross-checks: none beyond the gates (single strand).
