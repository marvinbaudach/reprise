---
slug: desktop-takes-over-phone-a
worktree: /home/marvin/Projects/reprise-desktop-takes-over-phone-a
branch: feature/desktop-takes-over-phone-a
phase: shipped
codex_session:
created: 2026-12-06
---
# Strand a — the phone library follows the desktop mirror

Part of `docs/plans/desktop-takes-over-phone.md` (read it first: decisions D1–D7,
facts, reserved rule IDs MTP-70…MTP-74). This strand owns core and Android.

## File ownership

`crates/reprise-core/src/library/scanner*.rs` and new sibling modules beside them,
`crates/reprise-core/src/library/m3u.rs`, `crates/reprise-core/src/db*.rs` and the
migration files, `crates/reprise-core/src/device_sync/track_metadata_list.rs`
(read-only use expected), `crates/reprise-android-ffi/**`, `android/**`,
`docs/ux-rules.md`. Touch nothing else. In particular not
`crates/reprise-gnome/**`, `crates/reprise-view/**`, `po/**`.

## Tasks (each test-first: failing test → see it fail → minimal code → green)

1. **Rules.** Add MTP-70 … MTP-74 to section E of `docs/ux-rules.md`, worded from
   the table in the mother plan, with status and test names as the "Process rules"
   section requires. MTP-74's test name is `mtp_74_first_sync_notice_*` (strand b
   writes that test; do not write it here).

2. **Mirror detection (core, pure).** A function that, given the granted tree root
   and the source, decides the mirror root: the tree root itself when
   `reprise-track-metadata.rpl` sits there (today's behaviour), else the document
   for `Music/Reprise` when it lies inside the granted tree and contains
   `reprise-track-metadata.rpl`. Probe that document directly; do not walk the
   whole tree to find it. Tests: list at root (unchanged), tree = `Music` with
   `Reprise/` mirror, tree = storage root with `Music/Reprise`, no list anywhere,
   a decoy `reprise-track-metadata.rpl` elsewhere (ignored).

3. **Scan restricted to the mirror (core + FFI).** When a mirror root is found
   (and it is not the tree root), the scan walks only the mirror subtree, device
   paths and the metadata list are relative to the mirror root, and the existing
   `.rpl` overwrite applies. Rows outside the mirror that belong to this library
   (same tree, or any row whose path is not under the mirror) are **deleted**
   (D3): `tracks` rows, which cascade to `playlist_tracks`; their listen events
   and analysis rows go too; a non-mirror playlist left with zero entries is
   deleted. Files are never touched. This must not trigger on a scan that merely
   failed to read the mirror (reuse the root-availability guard in
   `scanner_reconcile.rs`: an unreadable root reports `RootUnavailable` and
   deletes nothing). Tests with a fixture tree `Music/{Own,Reprise}`: no
   duplicates, desktop ratings applied, own rows gone, a phone playlist of only
   own tracks gone, a mixed playlist keeps its mirror entries, unreadable mirror
   deletes nothing.

4. **Listens-back at the mirror root (Android + FFI).** `ListenReportWriter.kt` /
   `AndroidListenReportFiles` write `reprise-listens-back.rpl` into the mirror root
   and read `reprise-listens-back-ack.rpl` from there; the entries' device paths
   are relative to the mirror root. Tests against a fake tree with tree = `Music`.

5. **Mirror playlists on the phone (core + FFI + Android).** On each scan with a
   mirror root, read the mirror's M3U playlists with `parse_m3u`, resolve entries
   to mirror tracks by device path, and replace the set of desktop-owned playlists
   (D4). Mark ownership with a new additive column on `playlists` (forward-only,
   lossless migration; desktop rows default to "not mirrored"). The phone UI plays
   them and offers no edit, rename, reorder or delete for them. Tests: new
   playlist appears, changed M3U replaces entries, removed M3U removes the
   playlist, unresolved entries skipped, editing actions absent in the Android
   UI test.

6. **Out-of-reach hint (Android).** When `Music/Reprise` exists (reuse the check in
   `FolderPickerHint.kt`) and is not inside the granted tree, the library shows a
   persistent hint whose action opens the picker at `Music/Reprise` (MTP-73).
   Copy in `res/values/strings.xml` and its translations. Tests for show, hide
   after a tree change, and the picker URI.

7. Gates from `AGENTS.md` (`cargo fmt --check`, clippy `-D warnings`,
   `cargo test --workspace`, `scripts/check-dependency-audit.sh`, core purity
   proof) and the Android unit suite. No device access in this strand; the manual
   phone pass is a post-merge cross-check in the mother plan.

## Out of scope for this strand

The desktop device page and its notice (strand b). Any comparison with strand b's
wording happens after the merge.
