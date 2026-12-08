---
slug: load-more-episode-artwork
worktree: /home/marvin/Projects/reprise-load-more-episode-artwork
branch: feature/load-more-episode-artwork
phase: refactored
codex_session:
created: 2026-12-08
---
# "Load more" keeps an episode's cached image when YouTube rotates its URL (#1554)

## Problem

#1559 made the periodic refresh keep an episode's stored image URL while that
image is cached and the feed's new URL is not (`plan_episode_artwork` in
`crates/reprise-core/src/podcasts/pipeline_episode_artwork.rs`, applied in
`pipeline_sync.rs` by writing the episode with `image_url: None`, which
`upsert_episode_in` reads as "leave the column alone").

`load_more_youtube` (`crates/reprise-core/src/podcasts/pipeline_load_more.rs`)
calls `store::upsert_episode_in` directly with the listed episodes. A YouTube
listing that rotated a thumbnail token therefore overwrites the stored URL, the
artwork cache (keyed by the whole URL) misses, and the episode shows the
placeholder.

## Fix

1. In `load_more_youtube`, before the upsert loop, call
   `plan_episode_artwork(conn, subscription.id, &feed.episodes, &abort, &mut fetch)`
   with a never-cancelled `SyncAbort` and a `fetch` closure that always returns
   `Err(..)` without touching the network. `YoutubeFetcher` has no
   `fetch_artwork`, and "Load more" is not an artwork-fetching path. Effect:
   a new URL whose image is already cached is adopted; otherwise the stored URL
   is kept, and the next regular refresh adopts the new URL through the gated
   path.
2. For each episode with `plan.keeps_stored_image(&guid)`, upsert a clone with
   `image_url: None`, exactly as `pipeline_sync.rs` does. Extract a tiny shared
   helper only if it stays clearer than the duplication; otherwise mirror the
   sync code.
3. `declined_while_gate_closed` is irrelevant here (load-more stores no feed
   validators); ignore it.
4. Visibility: `plan_episode_artwork`/`EpisodeArtwork` are `pub(super)` in the
   `pipeline` module; `load_more` is a sibling module, so they are reachable.
   Check how `SyncAbort` is constructed (it is public from `sync`).

## Tests (write first, see them fail)

Add to `crates/reprise-core/src/podcasts/pipeline_youtube_window_tests.rs` (or
a new sibling test file if that one nears 800 lines), modelled on the fixtures
in `pipeline_episode_artwork_tests.rs`:

- An already stored YouTube episode with a cached image at URL A; "Load more"
  lists it with URL B (not cached) → stored URL stays A, and no fetch happens.
- Same, but URL B's image is already cached → stored URL becomes B.
- A newly listed episode (not stored yet) gets its listed URL.

## Gates

`cargo fmt --check`, `cargo clippy --all-targets --workspace -- -D warnings`,
`cargo test -p reprise-core` (full workspace test is optional for this
core-only change), and the core purity proof. Files stay under 800 lines. No
`unwrap`/`expect` in production code.

## Parallelität

Cannot be cut: one production file plus its tests, a single strand.
