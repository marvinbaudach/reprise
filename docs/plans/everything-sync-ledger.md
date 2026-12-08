---
slug: everything-sync-ledger
worktree: /home/marvin/Projects/reprise-everything-sync-ledger
branch: feature/everything-sync-ledger
phase: refactored
codex_session:
created: 2026-12-07
---
# Everything sync records its playlist on a remembered device (#1540)

## Goal

Syncing the **Everything** selection to a device with a durable identity (a phone, any
descriptor with a `persistent_id`) finishes successfully, and the device's playlist ledger
holds one row for `Everything.m3u8`. The next plan keeps that file, and deselecting
Everything later deletes the file and forgets the row.

Done when:

- a GTK runtime test syncs `DeviceSelection::EntireLibrary` to `descriptor("a", true)`,
  ends without `sync_error`, and finds exactly one `EVERYTHING_SOURCE` ledger row with
  `last_synced_at` set — red on `origin/dev`, green after the change;
- a second GTK runtime test then deselects Everything, syncs again, and finds the row
  gone and `Everything.m3u8` deleted from the device;
- a core migration test proves v95 is lossless and keeps rejecting every source pair
  `decode_source_columns` cannot read;
- every gate in AGENTS.md passes in this worktree.

## Cause (settled in #1540 — do not re-derive)

`source_columns` (`crates/reprise-core/src/device_sync/settings.rs:710`) writes
`EVERYTHING_SOURCE` (`SelectionSource::Smart(i64::MIN)`, `selection.rs:11`) as
`('library', 0)`, and `decode_source_columns` reads it back. The `device_playlists` table,
created by `CREATE_DEVICE_PLAYLISTS` in `crates/reprise-core/src/db_device_sync.rs:61-69`
(v36) and extended with `last_synced_at` by v38, only allows
`source_kind IN ('playlist', 'smart')` and `source_id > 0`. No later migration widens it.
The plan writes `Everything.m3u8`, the machine then emits `RecordPlaylist`
(`crates/reprise-core/src/device_sync/machine.rs`, the `Awaiting::WritePlaylist` arm), and
the GNOME effect (`crates/reprise-gnome/src/ui/device_sync/device_sync_effects.rs`,
`Effect::RecordPlaylist`) calls `upsert_device_playlist` whenever
`work.persist_device_state` holds. The CHECK fails, `fail_playlist()` marks the run
failed, and every retry fails the same way.

## Decisions (made with the user — do not reopen)

- **Fix by a forward-only migration**, not by skipping `RecordPlaylist` for
  `EVERYTHING_SOURCE`. Reprise has been publicly distributed since 2026-11-20, so the
  migration is lossless and forward-only. The ledger row is what makes orphan and removal
  handling work.
- **The CHECK is paired, exactly like the decoder** (see Design). Not a looser
  `source_id >= 0`.
- **The migration lives in a new module `crates/reprise-core/src/db_device_playlist_sources.rs`.**
- **Tests:** one core migration test plus two GTK runtime tests with a remembered device.
  No separate core round-trip test file.
- **No production change outside the migration.** `settings.rs` already speaks
  `('library', 0)`; `page.rs:163/295` filter `EVERYTHING_SOURCE`, and
  `apply_frozen_smart_snapshots` (`device_sync_picker_runtime.rs:195`) skips it.
- **No name-collision work.** `stable_playlist_paths` (`mirror_playlist_paths.rs`) gives
  each case-insensitive base name numbered slots, so a user playlist named "Everything"
  and the Everything selection get distinct device paths.
- **One strand.**

## Design — migration v95 rebuilds `device_playlists`

v94 (`db_scrobble_quarantine::migrate_v94`) is the tail of `MIGRATIONS` in
`crates/reprise-core/src/db_migrations.rs`. Add v95.

SQLite cannot alter a CHECK constraint, so the table is rebuilt the way `migrate_v68`
rebuilds `device_sync_targets` in `db_device_sync.rs`: create `device_playlists_v95`, copy
with an explicit column list, drop the old table, rename, and recreate the index —
dropping the table drops `idx_device_playlists_serial` with it.

```sql
CREATE TABLE device_playlists_v95 (
  device_serial  TEXT NOT NULL,
  source_kind    TEXT NOT NULL,
  source_id      INTEGER NOT NULL,
  source_name    TEXT NOT NULL,
  device_path    TEXT NOT NULL,
  last_synced_at INTEGER CHECK (last_synced_at IS NULL OR last_synced_at >= 0),
  CHECK (
    (source_kind IN ('playlist', 'smart') AND source_id > 0)
    OR (source_kind = 'library' AND source_id = 0)
  ),
  PRIMARY KEY (device_serial, source_kind, source_id),
  UNIQUE (device_serial, device_path)
);
INSERT INTO device_playlists_v95 (
  device_serial, source_kind, source_id, source_name, device_path, last_synced_at
)
SELECT device_serial, source_kind, source_id, source_name, device_path, last_synced_at
FROM device_playlists;
DROP TABLE device_playlists;
ALTER TABLE device_playlists_v95 RENAME TO device_playlists;
CREATE INDEX idx_device_playlists_serial ON device_playlists(device_serial);
```

- **Why paired:** `load_device_playlists` collects every row into one `Result`, so a
  single row the decoder rejects would make that device's whole playlist inventory
  unreadable. The database must refuse exactly what the decoder refuses.
- **Function shape:** follow `migrate_v93` — read `user_version`, return `Ok(())` at
  `>= 95`, open `crate::db_migrations::begin_step`, run the rebuild,
  `pragma_update(None, "user_version", 95)`, commit. Under the version guard the rebuild
  is unconditional; rebuilding an already-widened table is a lossless no-op, and
  `db.rs` refuses a database newer than the supported schema, so nothing re-runs it over
  a foreign shape.
- **Leave `CREATE_DEVICE_PLAYLISTS` (v36) and `migrate_v38` untouched.** They are the
  historical shape a fresh database walks through before v95 rebuilds it, and
  `inventory_tests.rs` (`v38_migration_preserves_playlist_inventory_with_an_unknown_sync_time`)
  builds on them.
- **No backfill.** A failed run never inserted a `'library'` row; the next successful
  sync records `Everything.m3u8`.
- **Registration:** `mod db_device_playlist_sources;` in `crates/reprise-core/src/lib.rs`
  next to `mod db_device_sync;`, and
  `migration!(95, crate::db_device_playlist_sources::migrate_v95),` after the v94 line.
  The module carries a `//!` doc comment saying what it migrates and why (#1540).

## Tasks — test-first: write the tests, see them fail, then implement

### Task 1 — migration tests

In `db_device_playlist_sources.rs`'s `#[cfg(test)] mod tests` (or a
`db_device_playlist_sources_tests.rs` sibling if the module would pass 400 lines). Build a
bare connection the way the existing migration tests in `db_device_sync.rs` do, not
through the full chain:

1. **Lossless rebuild.** Create the exact v94 shape by hand — the v36 table plus the v38
   `last_synced_at INTEGER CHECK (last_synced_at IS NULL OR last_synced_at >= 0)` column,
   the `idx_device_playlists_serial` index, `PRAGMA user_version = 94`. Insert a
   `'playlist'` row with `last_synced_at` set and a `'smart'` row with it NULL, on two
   devices. Run `migrate_v95`. Every row comes back identical, `user_version` is 95, and
   `idx_device_playlists_serial` exists on `device_playlists` (`pragma_index_list`).
2. **The new pair is accepted:** inserting `('library', 0)` succeeds.
3. **Every pair the decoder rejects stays rejected:** `('playlist', 0)`, `('smart', 0)`,
   `('library', 1)`, `('other', 1)`, and `last_synced_at = -1` each fail with a CHECK
   error.
4. **Re-running at v95 is a no-op:** a second `migrate_v95` leaves rows and version as
   they were.
5. **The full chain gets there:** `crate::db::Db::open_in_memory()` reaches
   `SUPPORTED_SCHEMA_VERSION == 95`, and `upsert_device_playlist` with `EVERYTHING_SOURCE`
   followed by `load_device_playlists` returns exactly that record.

Red first: with `migrate_v95` stubbed to only bump the version, items 2 and 5 fail.

### Task 2 — GTK regression test: Everything syncs to a remembered device

In `crates/reprise-gnome/src/ui/device_sync/device_sync_inflight_tests.rs` (392 lines),
modelled on `a_last_step_failure_keeps_each_successful_playlists_verified_timestamp`:
`fixture()`, settings saved with `DeviceSelection::EntireLibrary`,
`FakeBackend::new(vec![descriptor("a", true)], 1)`, `DeviceSyncRuntime::with_backend`,
`settle()`, `sync_now("a")`, `settle()`. Assert:

- `runtime.devices()[0].sync_error` is `None`;
- `load_device_playlists(&conn, "a")` is exactly one record with
  `source == EVERYTHING_SOURCE`, a `device_path` ending in `Everything.m3u8`, and
  `last_synced_at.is_some()`.

The fixture library must contain tracks, or no playlist is written and an assertion on
`sync_error` alone passes vacuously; the ledger assertion rules that out. If `fixture()`
has no tracks, insert them the way the model test inserts its playlists.

Red first: run it on the unmigrated tree (before registering v95) and see it fail.

### Task 3 — GTK test: deselecting Everything removes its file and its row

Same file, same setup as Task 2. After the first sync succeeds, save settings with
`DeviceSelection::Sources(vec![SelectionSource::Playlist(<a fixture playlist id>)])`
(create one with tracks if the fixture has none), `sync_now("a")` again, `settle()`.
Assert:

- `sync_error` is `None`;
- `load_device_playlists(&conn, "a")` no longer contains `EVERYTHING_SOURCE` and does
  contain the newly selected playlist;
- the fake backend recorded the deletion of the Everything playlist file — read
  `FakeBackend::deleted` (or `managed_deleted`, whichever `Effect::RemovePlaylist` goes
  through; see `device_sync_fake_backend.rs`) and match the path ending in
  `Everything.m3u8`.

Playlist removal is not gated by `remove_deleted` (that switch only governs track
removal in `delta.rs`), so no setting has to change for this test.

### Task 4 — gates

Run in this worktree, every cargo or gate command through `heavy-run heavy --`, output to
a log file and the verdict read with `grep`, never through a pipe:

- `cargo fmt --check`
- `cargo clippy --all-targets --workspace -- -D warnings`
- `cargo test --workspace`
- `scripts/check-dependency-audit.sh`
- core purity: `cargo tree -p reprise-core | grep -E 'gtk4|libadwaita|gstreamer|zbus'` is empty
- `scripts/check-merge-readiness.sh`

Before the first gate run, copy `android/local.properties` from
`/home/marvin/Projects/reprise` and run `scripts/android-build.sh`; a fresh worktree fails
the Android gate stage otherwise.

## Parallelität

**One strand — the plan cannot be cut.** Both GTK tests only go green with migration v95,
and they are its regression proof; splitting test and migration would leave a strand whose
verification reads a file it does not own. The change touches five files, which one
worktree builds faster than two.

- **Strand (single) — `everything-sync-ledger`.** Owns
  `crates/reprise-core/src/db_device_playlist_sources.rs` (and an optional
  `db_device_playlist_sources_tests.rs` sibling), `crates/reprise-core/src/lib.rs` (one
  `mod` line), `crates/reprise-core/src/db_migrations.rs` (one `migration!` line),
  `crates/reprise-gnome/src/ui/device_sync/device_sync_inflight_tests.rs`, and this plan
  file. Tasks 1–4.
- **Merge order:** n/a.
- **Post-merge cross-checks:** none; every check reads files this strand owns.

## After landing

Remove the scratch directory from the emulator pass that found this bug, harness
included (decided: nothing in it is kept):
`git -C /home/marvin/Projects/reprise worktree remove --force ~/.cache/reprise-scratch/emu-phone-pass.LrdoK5/wt`,
then `rm -rf ~/.cache/reprise-scratch/emu-phone-pass.LrdoK5`.
