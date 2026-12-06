---
slug: desktop-takes-over-phone-b
worktree: /home/marvin/Projects/reprise-desktop-takes-over-phone-b
branch: feature/desktop-takes-over-phone-b
phase: planned
codex_session:
created: 2026-12-06
---
# Strand b — the desktop's first-sync notice

Part of `docs/plans/desktop-takes-over-phone.md` (read it first: decision D6,
rule MTP-74). This strand owns the desktop device page only.

## File ownership

`crates/reprise-gnome/src/ui/device_sync/**`, the device-sync strings module in
`crates/reprise-gnome/src/ui/`, `crates/reprise-view/src/**/device_sync*`,
`po/**`. If a new core query is unavoidable, it goes into a new file
`crates/reprise-core/src/device_sync/first_sync.rs` (plus its `mod` line) and
nowhere else in core. Do not touch `docs/ux-rules.md`: strand a writes MTP-74's
rule text.

## Tasks (each test-first)

1. **Condition (view layer, pure).** The notice shows when the selected device has
   no `device_files` rows (it was never synced by this desktop) and
   `other_music_bytes > 0`. It disappears once a sync has recorded files, and
   never shows when `other_music_bytes == 0`. Unit tests for all three cases.

2. **Notice on the device page.** An inline, non-blocking notice (no dialog, the
   sync button behaves as before) above the transfer controls, using the existing
   banner/notice idiom of the device page. Target wording, English source string:
   "This phone already holds {size} of music outside the Reprise folder. Those files
   stay untouched. After the sync, the Reprise app on the phone shows only the
   music from this computer." `{size}` formatted with the existing byte formatter.
   Gettext strings plus the `po/` catalogs.

3. **Rule-named GTK test** `mtp_74_first_sync_notice_*` (shown before the first
   sync with foreign music, hidden after it, hidden without foreign music), as an
   ignored display test in the existing device-sync test module.

4. Gates from `AGENTS.md`. Headless runs only with the full isolation recipe.

## Not here

Checking the wording against strand a's rule text and the phone behaviour is a
post-merge cross-check in the mother plan, not a task of this strand.
