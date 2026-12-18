---
slug: android-backup-hold
worktree: /home/marvin/Projects/reprise/.worktrees/android-backup
branch: chore/android-backup-rules
phase: shipped
codex_session:
created: 2026-12-05
---
# Android backup reads a database that is held still

Continues draft PR #1465 on its own branch (`chore/android-backup-rules`, worktree
`.worktrees/android-backup`, base commit `7d102d3627`). The plan file lives in that worktree so
it rides the branch.

## Why

PR #1465 makes Android backup explicit with an include list. An emulator run on 2026-12-05
confirmed the list and the restore, and refuted the reasoning its safety rests on:

- The platform's backup agent runs **inside the live app process**. With the app in the
  foreground and playing, `bmgr backupnow` read the files first and killed the process afterwards.
- Core opens the database with `journal_mode=WAL` and nothing else
  (`crates/reprise-core/src/db_connection.rs:30-32`). The bundled SQLite therefore
  auto-checkpoints after 1000 WAL pages and on the last connection's close.
- So `reprise.db` and `reprise.db-wal` are copied one after the other from a process that may
  write between the two copies. If a checkpoint and a WAL restart fall into that gap, the stored
  pair is an old main file beside a WAL that no longer holds the checkpointed frames. Both
  measured copies passed `integrity_check`; nothing guarantees the third one does.

Reprise is publicly distributed. A restore that silently yields a damaged library is data loss.

## What changes

### 1. Core: a backup hold

A new facility in `reprise-core` that keeps the database file pair still while someone copies it.

- `acquire(path, wait)`:
  - returns "nothing to hold" when no database file exists at `path`, and creates none;
  - opens **its own connection** through `db_connection::open_with_options` (no migration, no
    schema access) with `wait` as the busy timeout;
  - runs `PRAGMA wal_checkpoint(TRUNCATE)` as a best effort, waiting at most 5 s for readers
    whatever `wait` is: a busy result is logged and
    ignored;
  - runs `BEGIN IMMEDIATE` and keeps the transaction open. A failure here is the error result.
- `release()` rolls the empty transaction back and closes the connection. Dropping the hold does
  the same.

Why the write lock is the guarantee and the checkpoint is only a bonus: in WAL mode the WAL is
appended only by the writer, and a truncating checkpoint or a WAL restart needs the write lock
or the last connection's close (the hold's own connection is open). While the hold has the
write lock the WAL therefore does not change. The main file can still receive a passive
backfill from a checkpoint another connection began just before the hold took the lock (the
auto-checkpoint runs after the commit released the write lock and needs only the checkpoint
lock). That only copies frames that stay in the WAL, so the pair on disk is at worst what a
crash mid-checkpoint leaves, and that is a state SQLite recovers by design.

What the checkpoint adds, best effort: after a successful `TRUNCATE` the main file is usually
the whole database and the WAL empty, so the stored backup then does not depend on two files
being paired correctly, and the effect is visible at rest (see Verification). A busy or failed
checkpoint, or a commit between the checkpoint and the lock, leaves frames in the WAL; the
guarantee does not rest on it.

Why its own connection and not `MusicLibrary`'s writer: the library is opened lazily and may not
exist in the process the agent runs in; a separate connection from the same bundled SQLite takes
part in the same locking, so it needs nothing from the app's state. (The earlier remark about "a
second SQLite copy" applies to Android's platform SQLite, which must not be used here: two
SQLite libraries in one process do not see each other's POSIX locks.)

What writers see during the hold: a commit waits for `DEFAULT_BUSY_TIMEOUT_MS` (5 s) and then
fails with `SQLITE_BUSY`, as it would behind any long write transaction today. Plays go to the
play-count journal first and are not lost. The platform kills the process after a full backup
anyway, which is the larger disruption and already exists. Measured on 2026-12-06 (#1471, see
"Process survival after a backup"): that holds in every state, including a foreground app that
is playing. So the user-visible disruption is the kill, not the write lock. Whether a
*scheduled* backup ever runs while the app plays is not measured, and it is the open question.

The other included files need no hold of their own. With the database frozen, the play-count
journal, the listens-back export journal and the queue snapshot can only be *ahead* of the stored
database (an entry is removed from them only after its database commit, which cannot happen during
the hold). That is again the state a crash leaves, and the existing replay handles it.

### 2. FFI: a thin object

`reprise-android-ffi` exports the hold as a UniFFI object: a constructor taking the app's private
directory (it joins `DATABASE_FILE_NAME` itself, as `MusicLibrary::open` does), returning an
optional object, and a `release` method. Errors map to `LibraryError`. No logic beyond the
adaptation.

### 3. Kotlin: `RepriseBackupAgent`

- `class RepriseBackupAgent : BackupAgent()`; `onBackup` and `onRestore` (the key-value pair) are
  empty, as required for a full-backup-only agent.
- `onFullBackup(data)`: acquire the hold for `filesDir`, run `super.onFullBackup(data)`, release
  in `finally`. The default implementation keeps applying the include rules.
- **Fail closed.** If the hold cannot be acquired within 30 s (a long scan transaction, a
  damaged file), the agent throws `IOException` before any file of that run is written, so
  nothing is copied unheld. What happens to the previously stored set is up to the transport and
  was measured (see "Verification results"): the platform's local test transport **deletes it**
  after the failed run, so nothing is restored until the next successful run. The earlier
  assumption that the previous backup stays is wrong for that transport; the Google transport
  is not measured. The owner keeps the throw anyway (decision 2).
- The try/finally logic is a small function taking the acquire step as a parameter, so it is
  unit-tested without the native library.
- Manifest: `android:backupAgent=".RepriseBackupAgent"` and `android:fullBackupOnly="true"` on
  `<application>`.
- The agent must not call `sharedMusicLibrary()` or assume `RepriseApplication`: when the app is
  not running, the platform starts the process in restricted mode with the base `Application`.

Restore is unchanged. No custom restore code.

### 4. Rules and their comments

In `data_extraction_rules.xml` (both sections) and `backup_rules.xml`:

- Add `android-resume-position.v1`. It carries the playhead and `play_recorded` of the current
  track and is applied only when its `track_id` matches the queue's current track
  (`playback_session.rs:147`). Without it a restore resumes at 0:00 with `play_recorded` false,
  so a track that had already counted can count a second time.
- **Keep** `android-queue-snapshot.v1`. This reverses the earlier suggestion to drop it: the file
  exists exactly while a queue commit is pending or failing, and the hold creates that situation
  (a queue change during the backup cannot commit). Then the file is the newest queue and restore
  already prefers it.
- Rewrite the header comments to what is measured:
  - the files are read while the process may be alive; the agent holds the database write lock
    for the duration, after a best-effort truncating checkpoint;
  - core does checkpoint (automatically), it only never does so explicitly;
  - the queue travels in the database as `ui.session.v1`; the snapshot file travels only when a
    commit was pending;
  - the resume position travels.

### 5. Out of scope

- #1464 (a different folder after restore orphans favourites and play counts).
- Deleting a pre-existing `reprise.db-shm` on restore. The PR's comment calls a stale one
  harmful; whether a full restore can meet one at all was not examined.
- The scheduled (JobScheduler) backup path was not measured and is not measured here; the hold
  makes the answer irrelevant.
- Follow-up, the untried alternative: a consistent copy that needs no write lock (for example
  `VACUUM INTO` a temporary file, backed up in place of the live pair). It would not refuse
  while a long writer is active, so it would remove the refusal this section measures and
  reverse decision 1. Not built or measured.
- Decision, the blocking time (#1470): the hold stays in **both** passes. A refused hold keeps
  the agent blocked for about 35 s (5 s for the best-effort checkpoint, then the 30 s wait)
  inside the platform's measure pass, a binder call, before it throws. That block is accepted;
  the platform's full-backup agent timeout is 5 minutes (read from `services.jar`, not run).
  Reasons:
  1. The measure pass cannot be told from the write pass without reflection on API 37.
     `FullBackupDataOutput` exposes only `getQuota()` and `getTransportFlags()`, and
     `BackupAgent.java` builds both from the same arguments in `doFullBackup` and
     `doMeasureFullBackup`. The measure output's null data sink is visible only through
     `@hide` members. `onEstimateFullBackupBytes` is `@FlaggedApi` and API 37 only, while
     `minSdk` is 26.
  2. A refusal only in the write pass is variant V2 of the abort-path measurement. It reports
     Success and replaces the stored set with a manifest-only tar, which is worse than refusing
     in the measure pass.

## Decisions (grilled with the owner, 2026-12-05)

1. Lock and hold, not a `VACUUM INTO` copy: restore stays the measured path with no new code.
2. Fail closed: no hold within 30 s means no copy of that run, and the agent keeps throwing
   `IOException` (owner decision, 2026-12-05, after the abort-path measurement). On the local
   transport the previous stored set is deleted too, and a throw only in the real pass would
   even replace it with a manifest-only set (see "Verification results"). The throw stays
   because a refusal is rare (a write lock held for more than 30 s, or a damaged file), and
   copying unheld would replace a good stored set with a possibly inconsistent one exactly when
   a tear is most likely.
3. The truncating checkpoint is attempted before the lock; the lock is the guarantee.
4. `android-queue-snapshot.v1` stays in the list and `android-resume-position.v1` joins it.
5. The work continues in draft PR #1465 on `chore/android-backup-rules`, in the existing
   worktree. The code phase does not create another worktree; the status block already names it.
6. One strand.

## Tasks (test first, in this order)

1. **Core hold.** New module beside `db_connection.rs`, with a sibling test module. Tests:
   - *Control arm, deterministic:* without a hold, copy the main file, then commit enough to
     checkpoint and restart the WAL (the test lowers `wal_autocheckpoint` on its writer
     connection), then copy the WAL. The copied pair does not open to any committed state
     (`integrity_check` fails or rows are missing). This test proves the defect exists and that
     the next one measures something.
   - *Fix arm:* same sequence with a hold acquired before the first copy. The commit between the
     copies fails with busy (writer opened with timeout 0), the copied pair passes
     `integrity_check` and holds exactly the rows committed before the hold.
   - After a successful acquire with no reader open, the WAL file is empty.
   - No database file: "nothing to hold", and no file is created.
   - Another connection holds a write transaction: acquire fails after `wait`.
   - After `release`, and after a plain drop, a writer commits again.
2. **FFI object.** One test: acquire through the exported constructor blocks a writer, `release`
   unblocks it; a directory without a database yields no object.
3. **Rules.** A JVM test that parses the three include lists and asserts they are equal to each
   other and to the expected set (now including the resume position). Then the XML edits and the
   comment rewrite.
4. **Agent.** Tests for the hold-during function: the block runs under the hold and the hold is
   released on success and on an exception; when acquire throws, the block does not run and the
   error propagates as `IOException`. Then `RepriseBackupAgent` and the manifest attributes.
   Update `lint-baseline.xml` only if lint demands it for these lines.
5. **Gates.** The four workspace gates from `AGENTS.md`, the core purity proof, the Android unit
   suite and Android lint. `check-crate-layers.sh` panic budgets stay as they are: no new
   suppressions.

## Verification on the emulator (after the code phase, not by Codex)

AVD `pixel10xl_api37` on port 5580, local transport, helpers and the control artefacts in
`~/.cache/reprise-scratch/backup-verify/`. Control arm: the stored sets of 2026-12-05 from
`7d102d3627` (main file 4096 B, WAL about 1.99 MB).

1. **Live process:** app in the foreground and playing, `bmgr backupnow`. Expect the stored WAL
   empty, the stored main file holding all rows, `integrity_check` ok on the main file alone.
2. **Fresh process:** kill the process (not `am force-stop`: `bmgr backupnow` refuses a stopped
   package with "Backup is not allowed"), then `bmgr backupnow`. Same expectations; this proves
   the native library loads in the restricted-mode process.
3. **Restore:** uninstall, install, automatic restore, re-choose the same folder. Favourites,
   play counts and queue as before, and now the current track paused at the saved position.
4. **Fail closed:** hold the write lock from a root shell (`sqlite3 … "BEGIN IMMEDIATE"` kept
   open), `bmgr backupnow`. The question: is the previously stored set unchanged (sha256)? Then
   a successful backup once the shell lets go.

### Verification results (2026-12-05)

Run on HEAD `bbffac4c74` (debug APK, x86_64 emulator `pixel10xl_api37`, local transport, a fresh
install with five tracks). Raw evidence: `~/.cache/reprise-scratch/backup-verify/hold-run/`.

1. **Live process: pass.** Playing, `bmgr backupnow`. (The run recorded "same pid before and
   after"; the 2026-12-06 re-measurement says that was a misread, see "Process survival after
   a backup".) Stored set:
   `reprise.db` 614400 B, `reprise.db-wal` 0 B, `integrity_check` ok on the main file alone,
   all 5 rows with their favourites and play counts. Control (`7d102d3627`): main file 4096 B,
   WAL 1989992 B.
2. **Fresh process: pass.** A favourite was committed (live WAL 4152 B), the process killed,
   `bmgr backupnow` started a new process for the backup ("Start proc ... for backup"). Stored
   WAL 0 B, the favourite is in the main file (`integrity_check` ok, rating 5 on track 2); no
   `UnsatisfiedLinkError`. `am force-stop` first gives "Backup is not allowed": the plan's
   original wording was wrong.
3. **Restore: pass.** Uninstall, install, `restoreAtInstall` ran by itself. After "Choose folder
   again" on the same folder: favourites on tracks 1 to 3, play counts 1 on tracks 2 to 4, queue
   (`ui.session.v1` queue part) equal to before, track 1 current and paused, resume file
   `{"track_id":1,"position_ms":22382,"play_recorded":false}` and the progress bar at the
   matching 37 %.
4. **Fail closed: the previous set is NOT kept.** Lock held by `run-as ... sqlite3` with
   `BEGIN IMMEDIATE` (a second connection got "database is locked"), app process alive.
   - Core logged "the WAL checkpoint was busy and was skipped" after 5 s; 30 s later
     `RepriseBackupAgent.onFullBackup` threw `IOException: the database could not be held for
     the backup`. It happened in the **preflight measure pass** (`doMeasureFullBackup`), so the
     agent's `onFullBackup` also runs there and the failure took 35 s inside a binder call.
   - The platform logged `Error -1002 backing up ... Transport rejected backup ..., skipping`
     and `Full backup completed with status: 0`; `bmgr` said "Transport rejected package because
     it wasn't able to process it at the time" and still "Backup finished with result: Success".
     It killed the app process afterwards.
   - The stored set (621056 B, sha256 `11fab37d...`) **no longer existed** afterwards: the
     `_full` directory of the local transport was empty. Once the lock was released, the next
     `bmgr backupnow` stored a complete set again (main file 614400 B, WAL 0 B, ok).

### Abort-path measurement (2026-12-05)

Question: can the agent refuse the hold in a way that keeps the previously stored set? Run on
HEAD `df21f2df74`, same emulator, **local transport only** (`com.android.localtransport`); the
Google transport was not measured. Each variant started from a good stored set (621056 B,
`reprise.db` intact, WAL 0 B, `integrity_check` ok) and a lock held from outside. Raw evidence:
`~/.cache/reprise-scratch/backup-verify/abort-paths/` (`facts.txt`).

| Variant (how the refusal ends) | `bmgr` said | Platform status | Stored set afterwards |
|---|---|---|---|
| V0 throw `IOException` (the shipped agent) | Transport rejected package | -1002 | gone |
| V1 end the process | Backup cancelled | -2003 | gone |
| V2 throw only in the real pass | **Success** | 0 | **replaced** by a manifest-only tar (2048 B); a restore brings back no app data |
| V2b end the process only in the real pass | Agent error | -1003 | gone |
| V3 block until the platform timeout (20 s, fired inside the hold wait) | Agent error | -1003 | gone |
| V3b block until the platform timeout (50 s, fired inside the agent's block) | Agent error | -1003 | gone |
| V4a return with nothing measured | Transport rejected package | -1002 | gone |
| V4b report a size over the 25 MiB quota | Size quota exceeded | -1005 | gone |

No variant preserved the previous set. After the lock was released, a normal backup stored a
complete set again in all eight arms (`integrity_check` ok). A cold-process arm for V0 (app not
running, the platform starts the process) gave the same result as V0. Two arms were excluded
because a lock holder from the previous variant was still alive, so they had no valid before-set;
both were redone from a clean start.

Mechanism, read from the emulator image's `LocalTransport.apk` and `services.jar` (dexdump):

- `PerformFullTransportBackupTask` calls the transport's `performFullBackup` **before** it
  contacts the agent. Any non-zero outcome (a rejected package, a quota result, a cancel) ends in
  the transport's `cancelFullBackup`.
- `BackupTransport.cancelFullBackup` says a transport should discard the partial archive and, "if
  possible", roll back to the previous known-good archive. `LocalTransport.cancelFullBackup`
  deletes the stored archive and does not roll back.
- The throw is not what the platform reacts to. `doMeasureFullBackup` logs it and rethrows it on
  a oneway binder, and its `finally` still completes with size 0, which the transport rejects as
  -1002. In the real pass `doFullBackup` always writes the end-of-data marker and completes, so a
  throw there ends as an empty, successful stream (V2).
- `BackupAgent.onQuotaExceeded` documents that data from a previous backup "is still intact";
  V4b contradicts that on the local transport. Both statements describe the contract for other
  transports and are not measured here.

Not measured: the Google transport (whether it rolls back to the previous archive), the default
5-minute full-backup agent timeout (`full_backup_agent_timeout_millis` 300000 is read from
`services.jar`, not run), and a restore from the manifest-only set of V2 (inferred from its
contents, not run). The agent's host process also died after every good backup in these arms.
Result 1 above recorded the same pid; the 2026-12-06 measurement (#1471) found no run that
kept its pid and attributes that record to a misread (inference).

Owner decision (2026-12-05): the agent **keeps throwing** `IOException` when the hold cannot be
taken (decision 2). What changed is what is known about the consequence, not the behaviour: the
agent throws before any file of the run is written, the previously stored set is then up to the
transport, and the local test transport discards it. The throw stays because the refusal is rare
and copying unheld would replace a good stored set with a possibly inconsistent one exactly when
a tear is most likely. The comments in `RepriseBackupAgent.kt` and `data_extraction_rules.xml`
say the same.

### Process survival after a backup (2026-12-06, #1471)

Question: does the app process survive a successful full backup? The abort-path arms said it
died, result 1 said it did not. Run on an API 37 emulator, local transport only, the APK from
#1465. 5 arms with 3 repetitions each, plus a cold-process control. Every backup was forced with
`bmgr backupnow`, and all 18 returned Success. Raw evidence:
`~/.cache/reprise-scratch/backup-verify/proc-survival-1471/` (`RESULTS.md`, per-run logcat and
pids).

| Arm | State before the backup | After the backup |
|---|---|---|
| A | foreground, playing (foreground service) | killed; restarted ~1 s later with a new pid |
| B | foreground, idle, started with `am start` | killed, no restart |
| C | foreground, idle, started with `monkey` | killed, no restart |
| D | playing, then HOME | killed; restarted ~1 s later with a new pid |
| E | idle, then HOME | killed, no restart |
| F | no process (control) | the backup starts one, then kills it |

Measured:

- No run kept its pid: 0 of 18. In every run the pid was already gone when `bmgr` returned.
- Every run logs `Killing agent host process` and `SIG: 9`; the dead process's exit info is
  `SIGNALED`, status 9.
- In A and D `ReprisePlaybackService` is a started service, and the platform logs `Scheduling
  restart of crashed service ... in 1000ms for start-requested`. A new process with a new pid
  appears about 1 s after the kill. In B, C and E nothing restarts the process.
- The restarted process does not resume playback: no media session, no foreground service, and
  the app window is gone (the top activity is the launcher).
- How the app was launched (`am start` against `monkey`) and HOME or not made no difference
  (B against C).

Read, not run: in the emulator image's `services.jar`,
`BackupAgentConnectionManager.unbindAgent(app, allowKill=true)` calls
`IActivityManager.killApplicationProcess`, and `PerformFullTransportBackupTask` passes `true` at
its unbind sites. Nothing on that path looks at process state, which matches the measurement.

Inferred, not measured:

- The "same pid" of result 1 was most likely a misread. That run's own logcat
  (`hold-run/step1-logcat.txt`) already contains the kill and the service restart.
- A scheduled backup or the Google transport uses the same `PerformFullTransportBackupTask`
  path and should kill the same way.

Not measured, and the open question: whether a **scheduled** full backup, as opposed to a forced
`bmgr backupnow`, ever runs while the app plays. The platform's scheduler may defer apps in the
foreground. That decides whether a user can lose playback to a nightly backup. Also not measured:
the Google transport, other API levels, and a backup triggered by the JobScheduler while the
device is idle or locked.

## Parallelität

No cut. One strand.

- The Kotlin agent calls the generated binding of the FFI object, so the Android side does not
  compile before the Rust side exists; a Kotlin strand could not go green before the merge.
- The remaining work (two XML files, one manifest line, comments) is too small to carry a
  worktree and a build of its own.

Strand ownership, for the code phase:

- `crates/reprise-core/src/db_backup_hold*.rs` (new) and the one module line that wires it
- `crates/reprise-android-ffi/src/backup_hold*.rs` (new) and the one module line in `lib.rs`
- `android/app/src/main/java/io/github/marvinbaudach/reprise/RepriseBackupAgent.kt` (new) and
  its test under `android/app/src/test/…`
- `android/app/src/main/AndroidManifest.xml`
- `android/app/src/main/res/xml/{data_extraction_rules,backup_rules}.xml` and their test
- `android/app/lint-baseline.xml` (only if lint requires)

Merge order: none. Post-merge cross-checks: none; the emulator verification above runs on the
branch before landing.
