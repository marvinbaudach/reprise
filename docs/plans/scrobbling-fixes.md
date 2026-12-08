---
slug: scrobbling-fixes
worktree: /home/marvin/Projects/reprise-scrobbling-fixes
branch: feature/scrobbling-fixes
phase: shipped
codex_session:
created: 2026-12-07
---
# Scrobbling fixes: a ListenBrainz worker that stays alive, one connection status row, and Last.fm removed

Source: `docs/plans/HANDOFF-2026-12-07-scrobbling-fixes.md` (live test on the user's install,
read-only). Base: `origin/dev` at `c4fec1be65`. Line numbers below refer to that commit.

## Goal

1. ListenBrainz scrobbling survives any single failed request. The two listens queued on the
   user's install drain, and every way the worker can end leaves a line in `run.log`.
2. The ListenBrainz expander has exactly one connection status, shown in one row whose button
   follows that status. "Test connection" is removed.
3. Last.fm leaves Reprise (user decision 2026-12-07: not used, and Last.fm Pro, which API keys
   now require, will not be paid for). Nothing a public installation holds is destroyed.

Checkable end state: the worker tests below are green, `scripts/check-merge-readiness.sh`
passes, `rg -i 'lastfm|last\.fm|audioscrobbler'` over `crates/` lists only the items that
decision D1 and D2 deliberately keep, and SET-6c is `[active]` with its rule-named tests.

## Decisions already made

- Remove Last.fm (user, 2026-12-07).
- Connection UX shape (agreed with the user in the handoff session): one status row whose
  button follows the state, no "Test connection". Last.fm would have had the same shape; the
  removal makes that moot.
- A track that was already loaded when ListenBrainz became active is not scrobbled. That is
  acceptable and becomes rule text ("activation applies from the next track").
- One branch, one PR, the worker fix as the first commit (see `## Parallelität`).

## Decisions settled in the grill (2026-12-07)

D1 was chosen by the user; for D2–D4 and the strand cut the user answered "Go", which takes the recommendation.

- **D1 — Concerts "Similar" runs on Last.fm.** `concerts/pipeline.rs:88,135` passes
  `scrobbling::BUNDLED_API_KEY` to `concerts/similar.rs`, which calls `artist.getSimilar` on
  `ws.audioscrobbler.com`. Footprint: settings `concerts.similar_enabled` (default off),
  `concerts.similar_count`, `concerts.filter.include_similar`; `is_similar`/`similar_to` in the
  concerts tables; filter bar, columns, captions and presentation in `ui/concerts/**`; rules
  CONC-6 and CONC-14; the MCP resources test reads `SIMILAR_ENABLED_KEY`; the showroom privacy
  page lists `ws.audioscrobbler.com`. Without Pro the bundled key stops working and Similar
  silently returns nothing. Options:
  (a) keep Similar on Last.fm for now; only `REPRISE_LASTFM_API_KEY` survives (moved into the
      concerts module), and the shared secret goes;
  (b) remove Similar as well (rules replaced by nothing, settings kept per the
      compatibility rule, UI and MCP fields removed);
  (c) swap the source to a keyless one (ListenBrainz Labs similar-artists over artist MBIDs)
      in a separate follow-up plan, keeping (a) until then.
  **Decided (user): (a) now, (c) as its own plan.** Removing Similar is a product cut the user
  has not asked for, and replacing its source is new feature work with its own unknowns
  (MBID coverage).
- **D2 — What happens to `lastfm_queue` and the Last.fm settings keys.** The queue rows are
  *not* fully derivable from `listen_events`. `evaluate_play_tracking`
  (`play_tracking.rs:51-97`) returns before `record_local_listen_event` when
  `stats::should_count_play` fails, and that predicate is "half the track" (`stats.rs:237`),
  stricter than the scrobble threshold "four minutes or half". A ten-minute track stopped at
  4:30 has a queue row but no listen event. Dropping the table would therefore lose data,
  which AGENTS.md forbids after public distribution. Options:
  (a) **no schema migration**: `lastfm_queue` and `scrobble.submitted.lastfm` stay in place,
      never read or written again (the baseline schema still creates the table, like the
      v18/v23 tables before v27); `module.lastfm.enabled` is consumed by the one-shot keyring
      purge (T2.6) and deleted after the purge succeeds;
  (b) a migration that drops the table and the two keys (cleaner schema, loses the
      undeliverable outbox rows).
  **Decided: (a).** It is the only option that is lossless, and it needs no migration
  number, so it cannot race another branch for v94.
- **D3 — The Scrobbling subpage.** With one provider, Plugins → Scrobbling → ListenBrainz is
  one hop more than needed. Inlining the expander into "Connected services" touches SET-10,
  SET-11a ("Scrobbling · needs online sources") and their tests.
  **Decided: keep the subpage in this plan**, update only its copy; inlining is a
  separate UX proposal.
- **D4 — A rejected submission (HTTP 4xx other than 401/408/429).** Options:
  (a) the worker stays alive, shows "Connection error", keeps the rows, logs status and reason,
      and retries on the next flush or Retry;
  (b) additionally isolate the offending listen (split the batch, drop the single rejected
      listen with a WARN).
  **Decided: (a).** It loses nothing, and the logged reason tells us which payload
  ListenBrainz refuses before we write a targeted fix.
  **Reversed for `submit` by #1535 (2026-12): bisect plus persistent quarantine.** (a) let one
  refused listen at the head of the queue block every newer one. A refused batch of more than
  one listen is now split in halves, down to single listens, and the accepted parts are
  submitted; only `Rejected` bisects, at most 64 extra requests per flush, and any other
  answer mid-bisect ends it and is handled as before. A single refused listen, or one whose
  metadata is invalid, is *kept* with `listenbrainz_queue.quarantined_at` set (schema v94), is
  never resubmitted automatically, is not counted as queued, and is logged with its row id and
  failure class. The app is publicly distributed, so nothing is deleted; Disconnect still
  clears the whole table, quarantined rows included. `Rejected` from `validate_token` still
  parks as (a) says.
  **Evidence rule.** A refusal that hits every listen of a batch points at something app-wide
  (a clock that is ahead, a payload regression, a proxy, a wrong API root), so refused singles
  are collected, not quarantined at once. They are quarantined only when at least one listen of
  the same top-level batch was accepted; otherwise the original refusal is returned and every
  row stays queued (Error and park, as under (a)). The search stops at once when the first
  split finds both halves refused with nothing accepted. A single listen whose artist or title
  is empty is bad data in that row alone and is quarantined without a request.

## Invariants the code must meet

- **Worker liveness.** `run_worker` (`scrobble_runtime.rs:314`) returns only on `Stop`, on
  cancellation, on a closed command channel, or when the database cannot be opened. Every
  return path logs (`debug` for Stop/cancel/closed, `warn` for the database). No transport
  error ends the worker:
  - `playing_now` is best-effort: any failure is logged (`warn` with service and status) and
    the worker continues; only `Unauthorized` additionally changes the status;
  - `Unauthorized` (from `validate_token`, `playing_now` or `submit`) publishes
    `Unauthorized`, clears the cached user name and **parks**: the worker blocks on the next
    command, and the next `PlayingNow` or `Flush` validates the token again;
  - `Rejected` and `InvalidMetadata` from `validate_token` or `submit` publish `Error`, keep
    every row and park the same way (D4 a; for `submit` the reversal under D4 applies: #1535);
  - `Retryable`, `Network`, `InvalidResponse` keep today's Offline-plus-backoff path;
  - queue errors and a missing queue id publish `Error`, log, and park.
- **Diagnosable rejections.** `ListenBrainzClient` reads a bounded error body (at most 1 KiB)
  on a non-2xx status and carries ListenBrainz's `error` text (truncated to 200 characters)
  in `TransportError::Rejected`. `handle_transport_error` logs provider, HTTP status and that
  reason for every error class. The token never appears in an error, a log line or a status.
- **A dead worker cannot look alive.** When `ScrobbleRuntime::send` fails (`:208`), the runtime
  drops its control, publishes `Error` with the current counts, and warns once — not once per
  command.
- **One writer for the visible status.** The status row and the expander subtitle render only
  `ScrobbleRuntime::status()`. Worker states (`Connecting`, `Connected`, `Offline`,
  `Unauthorized`, `Error`) come only from `configure()` and the worker. `report_status`
  (`:197`) is removed. The one UI-originated failure, an unreadable keyring, goes through a
  runtime method that stops any worker and bumps the generation before it sets `Error`.
- **One validation path.** Connect saves the token to the keyring and calls `configure()`; the
  worker's `validate_token` is the only validation. There is no validation on paste and no
  separate test request. Retry calls `configure()` again with the stored token.

## Tasks

### T1 — The worker stays alive (first commit; on the current two-provider code)

Files: `crates/reprise-gnome/src/ui/scrobbling/scrobble_runtime.rs`,
`crates/reprise-gnome/src/ui/scrobbling/tests/scrobble_runtime_worker_tests.rs`,
`crates/reprise-core/src/scrobbling.rs` (ListenBrainz client and `TransportError` only).
`scrobble_runtime.rs` is at 765 lines: move the worker loop (`run_worker`,
`handle_transport_error`, `wait_for_retry`, `flush_pending`) into a new sibling
`scrobble_worker.rs` before growing it, so both files stay under 800 lines.

Tests first (stub transport, temp database, as in `worker_validates_flushes_and_stops_on_command`):
1. `playing_now_rejection_keeps_the_worker_draining` — `playing_now` returns `Rejected(400)`;
   a later enqueue plus `Flush` submits the rows; the final status is `Connected`.
2. `playing_now_network_failure_does_not_block_the_drain`.
3. `submit_rejection_reports_error_keeps_rows_and_retries_on_flush` — first `submit` →
   `Rejected`, status `Error`, rows still queued; next `Flush` with a succeeding transport
   drains them.
4. Rename `unauthorized_worker_stops_without_deleting_offline_queue` to
   `unauthorized_worker_parks_without_deleting_offline_queue`: status `Unauthorized`, rows
   kept, the worker still accepts commands, and the next `Flush` calls `validate_token` again.
5. `validation_rejection_parks_instead_of_exiting`.
6. `a_dead_worker_surfaces_an_error_status_once` — a runtime whose command receiver is gone
   publishes `Error` on the next `flush()` and does not warn again on the following ones.
7. Core: `rejected_status_carries_a_bounded_reason_without_the_token`.

Then implement the invariants above. Run the worker tests, then the gate battery.

### T2 — Last.fm leaves Reprise

Core (`crates/reprise-core`):
1. Delete `src/scrobbling/lastfm.rs`, its re-exports in `src/scrobbling.rs:16`, the Last.fm
   tests in `scrobbling.rs`, and the `md-5` dependency (only user: `lastfm.rs:9`). `url` stays —
   `artist_news_links.rs` and `artist_portrait/deezer.rs` use it; fix its Cargo.toml comment.
2. `ScrobbleProvider::LastFm` goes (`scrobbling/queue.rs`, `scrobbling/eligibility.rs`,
   `LASTFM_BATCH_LIMIT`, `LASTFM_MIN_TRACK_DURATION_MS`). `ScrobbleProvider` keeps its single
   `ListenBrainz` variant: collapsing the provider parameter is churn outside this plan.
   Per D2 (a), the `lastfm_queue` table name and `scrobble.submitted.lastfm` key stay
   documented as retired constants in `queue.rs`, never read or written.
3. Delete `src/library/lastfm_stats.rs` and `StatsSource::LastFm` in
   `src/library/remote_stats.rs` — documented there as unwired since STATS-0, so no user
   feature is lost.
4. `src/modules.rs`: remove `LASTFM_MODULE` from `ALL_MODULES`/`ONLINE_MODULES` and its test;
   keep a `RETIRED_LASTFM_ENABLED_KEY = "module.lastfm.enabled"` constant for T2.6. Remove
   the entry in `crates/reprise-android-ffi/src/online_sources.rs:109`.
5. Concerts per D1 (a): move the key into the concerts module
   (`concerts::similar::BUNDLED_API_KEY = option_env!("REPRISE_LASTFM_API_KEY")`) and point
   `pipeline.rs:88,135` at it. The rest of `concerts/**` is unchanged.

GNOME (`crates/reprise-gnome`):
6. Keyring purge: reduce `ui/scrobbling/lastfm_secret.rs` to one
   `purge_retired_credentials()` that deletes `service=lastfm` items under the current and the
   legacy application id. Run it once in the background at startup **only when** the
   `module.lastfm.enabled` row exists; after a successful purge, delete that row; on failure
   warn and try again next start. Never search the keyring otherwise (a search can prompt
   for an unlock on host builds). Test: the purge decision as a pure function of
   "row present" and "purge result".
7. Delete `ui/preferences/preference_lastfm.rs`, `preference_lastfm_tests.rs`, the `lastfm`
   `ScrobbleRuntime` and its wiring (`window_runtime_setup.rs`, `window.rs:71,442`,
   `player_controller.rs:242`, `player_controller_build.rs:38,84`), the Last.fm arms in
   `play_tracking.rs`, `scrobble_runtime.rs:273` (or its new sibling), the Last.fm smoke hooks
   (`ui/scrobbling/smoke.rs`, `ui/window/window_smoke.rs`), the plugin-row mapping in
   `preference_plugins.rs:174,192`, and the Last.fm cases in mixed tests
   (`cue_track_frontend_tests.rs:216`, `session_restore.rs:412-421`,
   `playback/test_support.rs:48`, `external_media_artwork.rs:149`,
   `scrobble_runtime_worker_tests.rs`).
8. `strings_scrobbling.rs`: remove every `LASTFM_*` string, `PLUGIN_LASTFM_DESCRIPTION`,
   `SCROBBLING_LASTFM_ENABLED`, `SCROBBLING_BOTH_ENABLED`, `lastfm_connected`; change
   `SCROBBLING_CONNECT_SERVICES` to a ListenBrainz-only line. Regenerate `po/` with the repo's
   own gettext script and run its gettext gate.

Build, release and docs:
9. Remove `REPRISE_LASTFM_SHARED_SECRET` from `.github/workflows/release.yml:389-390` and
   `scripts/inject-build-credentials.py:26-27`; keep `REPRISE_LASTFM_API_KEY` there (D1 a).
   Update `RELEASING.md:275-284,326,355,497-500` accordingly.
10. `scripts/check-architecture.sh:293-294,497`: drop the deleted paths from its tables.
11. `scripts/cua-e2e/scrobbling.sh`, `scrobbling_api.py`, `scripts/tests/cua-e2e.sh:247-248`:
    ListenBrainz only.
12. `data/io.github.marvinbaudach.Reprise.metainfo.xml` (EN, DE, ES descriptions),
    `reprise.doap:11`, `docs/showcase.md`: ListenBrainz scrobbling only. The showroom privacy
    page (`showroom/public/privacy/index.html:422-425`) keeps `ws.audioscrobbler.com` only for
    Concerts "Similar" and drops the scrobbling paragraph for Last.fm.

Gate: `rg -i 'lastfm|last\.fm|audioscrobbler' crates scripts .github data` lists only the
retired constants, the purge, the concerts key and the baseline schema.

### T3 — One ListenBrainz status row (SET-6c)

Files: `ui/preferences/preference_listenbrainz.rs` (717 lines — put the new row model in a
sibling `preference_listenbrainz_row.rs`), `ui/preferences/preference_dependencies.rs`
(delete `TestConnectionRow`/`TestConnectionTrigger`; they have no other users),
`ui/preferences/preference_scrobbling.rs` (copy only, D3), `strings_scrobbling.rs`,
`docs/ux-rules.md`.

1. A pure `connection_row(status, entry_has_text) -> RowModel` (text, token entry visible,
   button kind and sensitivity). The states:

   | Runtime status | Row text (= expander subtitle) | Token entry | Button |
   |---|---|---|---|
   | `Disabled`, entry empty | Not connected — "Requires your ListenBrainz user token" | shown | Connect, insensitive |
   | `Disabled`, entry filled | Not connected | shown | Connect, suggested |
   | `Connecting` | Connecting… | shown, insensitive | Connecting…, insensitive |
   | `Connected` | Connected as X · N submitted · M queued | hidden | Disconnect |
   | `Offline` | Offline · counts | hidden | Retry |
   | `Error` | Connection error · counts | hidden | Retry |
   | `Unauthorized` | Token rejected | shown, empty | Connect |

   Unit tests cover every row, including that no state shows Connect as suggested while
   connected.
2. Rebuild the expander from the model: token entry, one status row with one suffix button,
   hint row. Delete the Connect row, the Test row, the Disconnect row and every
   `report_status` call (see "One writer"). Remove `TEST_CONNECTION*`,
   `LISTENBRAINZ_VALIDATION_ERROR` if unused, and add `RETRY`.
3. `docs/ux-rules.md`: add **SET-6c** `[active] [gtk]` next to SET-6b and mark SET-6b
   `[replaced by SET-6c]`. Text: ListenBrainz is the only scrobbling provider; its
   connection state appears in exactly one status row whose action follows the state (the
   table above, in prose); the expander subtitle shows the same text; there is no separate
   connection test; activation applies from the next track — a track already playing when
   ListenBrainz becomes active is not scrobbled. In the same commit re-hang
   `set_6b_scrobbling_detail_keeps_providers_independent` as
   `set_6c_scrobbling_detail_offers_listenbrainz_alone`, delete the Last.fm-only `set_6b_*`
   tests, and add the display tests `set_6c_status_row_follows_the_connection_state` and
   `set_6c_no_test_connection_action` (`#[ignore = "requires a display; run via xvfb-run"]`).
4. Window-only: the connection setup stays in the GTK frontend because the credential lives
   in the session keyring and the account link is a desktop-session action. This plan adds
   no capability an MCP caller could name and act on, so no MCP surface changes.

## Verification

- Per task: the named tests, then `cargo fmt --check`, `cargo clippy --all-targets
  --workspace -- -D warnings`, `cargo test --workspace`, `scripts/check-dependency-audit.sh`;
  at the end `scripts/check-merge-readiness.sh` on the clean worktree, including the ignored
  `set_6c_*` display tests under the isolated headless recipe from AGENTS.md.
- `cargo tree -p reprise-core | grep -E 'gtk4|libadwaita|gstreamer|zbus'` stays empty.
- Every edited code file ends under 800 lines.

## Out of scope

- A keyless source for Concerts "Similar" (D1 c, its own plan).
- Inlining ListenBrainz into "Connected services" (D3).
- Isolating a single rejected listen (D4 b; done later by #1535, see D4).
- Collapsing the single-variant `ScrobbleProvider`.
- Scrobbling on Android (it never had it).

## After landing (manual, not part of any task)

- Live check on the user's install after the user rebuilds it, read-only: `listenbrainz_queue`
  drains to 0, `scrobble.submitted.listenbrainz` rises, `run.log` has no
  `worker is unavailable`, and the listens appear on the user's ListenBrainz profile. If a
  rejection is logged, its reason names the payload problem for a follow-up.
- Release notes of the next desktop release: Last.fm scrobbling is removed; Reprise deletes
  its stored Last.fm credentials from the keyring; scrobbles already on Last.fm are untouched.
- GitHub secret `REPRISE_LASTFM_SHARED_SECRET` can be deleted — the user does that.

## Parallelität

**No cut — one strand.** The work cannot be split into disjoint file groups:

- Removing `ScrobbleProvider::LastFm`, `LASTFM_MODULE` and `BUNDLED_*` from `reprise-core`
  breaks the build of every GNOME file that names them, so the core and GNOME halves of the
  removal must sit in one branch; a strand holding only one half cannot go green on its own.
- T1 and T2 both edit `scrobble_runtime.rs` (the Last.fm batch-limit arm) and
  `scrobble_runtime_worker_tests.rs`; T2 and T3 both edit `strings_scrobbling.rs`,
  `preference_scrobbling.rs`, `docs/ux-rules.md` and `po/**`.
- The only disjoint group is the release/docs plumbing of T2.9–T2.12. It is a few minutes of
  work and its content depends on D1, so a second worktree and Codex run would add
  coordination without saving wall-clock time.

Order inside the strand: T1 → T2 → T3, one focused commit each. No post-merge cross-checks
beyond "After landing".
