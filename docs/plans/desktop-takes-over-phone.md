---
slug: desktop-takes-over-phone
worktree:
branch:
phase: planned
codex_session:
created: 2026-12-06
strands: a,b
merge_order: a,b
---
# A phone-first user adds the desktop: the desktop takes over cleanly

Mother plan. Shared context, decisions, the cut, merge order and post-merge
cross-checks. Frozen after the plan phase; work state lives in the strand files
`desktop-takes-over-phone-a.md` and `desktop-takes-over-phone-b.md`.

## Goal

Someone has used only the Android app, with a library folder they picked
themselves, and later installs the desktop app and syncs the phone for the first
time. After the next phone scan the phone library is exactly the desktop's mirror:
no duplicate tracks, the desktop's ratings, play counts and playlists are visible,
and listens and ratings made on the phone reach the desktop through the existing
return channel.

## Decisions (owner, grilled 2026-12-06)

- D1. **Sync runs desktop → phone only. The desktop overwrites the phone's
  state.** Phone history from before the first pairing (play counts, ratings,
  phone-made playlists) is not imported anywhere. Intended, not a gap.
- D2. **The phone library follows the mirror automatically.** When the granted
  tree contains the desktop mirror, the phone scans only the mirror.
- D3. **Tracks outside the mirror are removed from the phone library.** Their rows
  are deleted, together with their listens, ratings and playlist entries. A
  phone-made playlist left empty by this is deleted too. Files on disk are never
  touched.
- D4. **The mirror's playlists appear on the phone** as desktop-owned playlists:
  playable, not editable on the phone, replaced on every scan from the M3U files
  the desktop writes.
- D5. **The phone shows a persistent hint** in the library when `Music/Reprise`
  exists but lies outside the granted tree, with an action that opens the folder
  picker at `Music/Reprise`. It stays until the folder is changed.
- D6. **The desktop shows an inline notice** on the device page before the first
  sync to a phone that already holds music outside `Music/Reprise`. Information
  only, no dialog; the sync starts as usual.
- D7. **Not built:** history import; skipping copies for music already on the
  phone (it would need reading or moving files outside `Music/Reprise`, which
  `MTP-17` and the `android-sync.md` invariant forbid, and the default `Opus160`
  profile makes lossless matches impossible anyway); any change to files outside
  `Music/Reprise`.

## Facts this plan rests on (read-only survey of `origin/dev`, 2026-12-06)

- `compute_delta` (`crates/reprise-core/src/device_sync/delta.rs:28-78`) decides
  copies from `device_files` rows only, so a never-paired phone receives a full
  copy. Files outside the target are summed as `other_music_bytes`
  (`crates/reprise-platform-linux/src/device_sync_inspection.rs:63-64`, `:176`).
- The device target is fixed: `/Music/Reprise` (`device_sync/targets.rs:9`,
  `MTP-54`). Device paths are relative to it (`device_sync/mirror.rs:59`).
- The phone library is the SAF tree the user picked (`LibraryScreen.kt:57-62`);
  `tracks.path` holds document URIs built from that tree (`AndroidSafSource.kt`,
  `crates/reprise-android-ffi/src/source.rs`). `FolderPickerHint.kt` already
  tests `Music/Reprise` through the filesystem view.
- The desktop metadata list `reprise-track-metadata.rpl` is recognised only at the
  tree root (`crates/reprise-core/src/library/scanner_mobile_sync.rs:39-41`) and
  overwrites `rating` and `play_count` by device path (`:108-160`).
- The phone writes `reprise-listens-back.rpl` into the tree root
  (`ListenReportWriter.kt`, `AndroidListenReportFiles`); its entries carry only a
  device path, so with tree = `/Music` they arrive prefixed with `Reprise/` and the
  desktop acknowledges them as unresolved (`device_sync/listen_report.rs:258-300`).
- No M3U is read on Android; the core parser `crates/reprise-core/src/library/m3u.rs`
  (`parse_m3u`) exists.
- `MusicLibrary::set_tree_uri` (`crates/reprise-android-ffi/src/lib.rs:209-244`)
  distinguishes a deliberate collection switch from a reattach; vanished files go
  through `scanner_reconcile.rs` / `vanish`, which only consider rows under the
  scan root.

## The defect, stated once

With tree = `/Music` and a mirror in `/Music/Reprise`, the phone today indexes
every track twice, never applies the desktop's `.rpl`, and writes listens the
desktop cannot resolve. With a tree that does not contain the mirror, the phone
never sees it. This plan fixes both.

## UX rules (all written by strand a, section E "MTP / Sync")

IDs are reserved here so both strands can name tests after them:

| ID | Rule (target wording, refine in `docs/ux-rules.md`) | Strand |
|---|---|---|
| MTP-70 | When the granted tree contains `Music/Reprise/reprise-track-metadata.rpl`, the phone library is the mirror only; tracks outside it leave the library, files stay. | a |
| MTP-71 | The phone writes its listens-back report into the mirror root and reads the acknowledgement from there. | a |
| MTP-72 | The mirror's playlists appear on the phone as desktop-owned playlists: playable, not editable, replaced on every scan. | a |
| MTP-73 | When `Music/Reprise` exists but lies outside the granted tree, the library shows a persistent hint with an action that opens the folder picker there. | a |
| MTP-74 | Before the first sync to a device with music outside the Reprise folder, the device page states the amount, that it stays untouched, and that the Reprise app on the phone will show only the desktop's music afterwards. | b (code), a (rule text) |

Status of each new rule follows the "Process rules" section of `docs/ux-rules.md`.

## Parallelität

Two strands, disjoint file groups.

- **Strand a — core and Android** (`desktop-takes-over-phone-a.md`).
  Owns: `crates/reprise-core/src/library/scanner*.rs`, new sibling modules beside
  them, `crates/reprise-core/src/library/m3u.rs`, `crates/reprise-core/src/db*.rs`
  and the migration files, `crates/reprise-core/src/device_sync/track_metadata_list.rs`
  (read-only use expected), `crates/reprise-android-ffi/**`, `android/**`,
  `docs/ux-rules.md`.
- **Strand b — desktop first-sync notice** (`desktop-takes-over-phone-b.md`).
  Owns: `crates/reprise-gnome/src/ui/device_sync/**`,
  `crates/reprise-gnome/src/ui/strings*device*`/the device-sync strings file,
  `crates/reprise-view/src/**/device_sync*`, `po/**`.
  It reads `other_music_bytes` and the device's `device_files` count through
  existing APIs; if a new core query is unavoidable, it goes in a new file
  `crates/reprise-core/src/device_sync/first_sync.rs` owned by strand b.

Merge order: **a, then b.** Neither needs the other to build; a goes first
because it carries all rule text.

Post-merge cross-checks (no strand can make these before the merge):
1. The MTP-74 notice wording in strand b matches the phone behaviour strand a
   built (D2, D3) and the rule text strand a wrote.
2. The GTK test for MTP-74 exists by that name and `docs/ux-rules.md` lists it.
3. `cargo test --workspace` and `scripts/check-merge-readiness.sh` on `dev` after
   both merges.
4. Manual phone pass (with `device-lock`): tree `/Music` holding own music plus a
   desktop mirror → no duplicates, desktop ratings and playlists visible, a listen
   on the phone resolves on the desktop at the next sync.
