---
slug: playlist-name-commit-keeps-navigation
worktree: /home/marvin/Projects/reprise-playlist-name-commit-keeps-navigation
branch: feature/playlist-name-commit-keeps-navigation
phase: refactored
codex_session:
created: 2026-12-06
---
# Naming a new playlist no longer pulls the view into it (#1500)

## Problem

Found by the exploratory UX deck for 0.1.388 (missions `first-time-exploration` and
`hover-affordance-sweep`, seed 29, reproduced in both):

1. The PLAYLISTS `+` button creates "Untitled playlist" and puts its sidebar row into inline
   rename (NAV-14).
2. Without confirming the name, the user clicks an artist link on My Stats.
3. The app navigates to the artist (`history nav … artist:… (stats artist link)`). About 70 ms
   later the inline editor loses focus and commits (`sidebar refresh #3 (playlist inline name
   committed)`), followed by `model query set source=playlist:1`.

The user lands in the new, empty playlist instead of the artist they clicked.

## Root cause (read from code, checked against `origin/dev`)

None of the 24 commits `origin/dev` holds past the local `dev` touch `crates/reprise-gnome`.

- `sidebar_playlist_quick_add.rs::wire_editor` commits on three paths: Enter or Tab (via
  `connect_editing_notify`, with `CommitFocus::Row` or `Next`), and focus leaving the editor
  (`EventControllerFocus::connect_leave`, and `connect_editing_notify` again, because
  `GtkEditableLabel` stops editing on focus loss; both with `CommitFocus::Preserve`). Every path
  defers to an idle and calls `commit_and_rebuild`.
- `commit_and_rebuild` calls `rebuild(shared, Some(ViewSource::Playlist(id)), "playlist inline
  name committed")`: a forced selection.
- The artist route (`library_shell::route_to_place_with_viewport`, artist/album/genre branch)
  calls `sidebar_session::sync_current_source`, so `current_source` is already the artist when the
  idle commit runs.
- `sidebar_rebuild::prepare_forced_source` sees `current_source != Playlist(id)`, sets
  `changed = true`, and `rebuild` fires `on_select(Playlist(id))`, which routes the track list
  to the playlist.

The forced selection contradicts an earlier, explicit decision. `a7901bae34` ("repair playlist
interactions", 2026-07-12) made creation keep the current source on purpose:
`refresh_target_after_empty_creation()` returns `None`, with the comment "An empty playlist is
only a new destination. Refresh the sidebar while preserving its current source so the user can
keep selecting tracks to fill it." The inline-name commit added later (`6ce2b7a19f`, #302) forces
the selection anyway. The doc comment on `sidebar::rebuild` ("after creating a playlist (switch
straight to it)") is stale for the same reason.

A `None` rebuild is safe in every ordering. `apply_source_marking` only re-marks: for a source
without a sidebar row (artist, album, genre) it clears the marking and returns without routing.
Every routine counts refresh already takes that path on an artist page. If the idle commit runs
before the click's navigation instead, `current_source` is still the old view, the rebuild stays
silent, and the navigation proceeds normally.

## Decisions (grill, 2026-12-06)

1. **No commit path moves the view, Enter included.** Enter, Tab and focus loss all save the name
   and nothing else. This follows the July decision that an empty playlist is a destination to
   fill from where you stand. After Enter the new row keeps keyboard focus (`CommitFocus::Row`
   already grabs it); focusing a sidebar row does not route
   (`focus_driven_selection_browses_without_routing_but_activation_routes`), so the user opens
   the playlist with an ordinary click or a second Enter, like any other row.
2. **New sub-rule NAV-14a, `[active]` in the same commit as the fix and its tests.** NAV-14's
   meaning stays unchanged. The text is settled; see task 3.
3. **Proof:** two display tests, each red on the unchanged code first. A re-run of the UX deck is
   an optional check after landing, not a gate.
4. **Scope:** the sidebar-row click hazard under "Out of scope" is only recorded.

## Tasks (test-first)

**Implementer: a Sonnet `worker`, not Codex.** Codex is out of quota until 2027-01-02, so
`codex-run.sh` would fail. The worker runs in the worktree that `/code` creates and commits there.

### Task 1: red display tests

New file `crates/reprise-gnome/src/ui/sidebar/sidebar_playlist_quick_add_display_tests.rs`,
declared from `sidebar_playlist_quick_add.rs` as
`#[cfg(test)] #[path = "sidebar_playlist_quick_add_display_tests.rs"] mod display_tests;`, so it
can call the module's private `commit_and_rebuild` and `CommitFocus`. Do not use
`sidebar_tests.rs`, which is at 789 lines.

Both tests carry `#[ignore = "requires a display; run via xvfb-run"]`. They take
`crate::ui::test_main_context::lock_main_context()`, call `gtk4::init()`, and build their sidebar
from `crate::ui::sidebar::surface::test_shared`, presented in a `gtk4::Window` the way
`sidebar_a11y_tests.rs` `presented_sidebar()` does. A local copy of that helper is enough; do not
touch the a11y file.

**Test A: `nav_14a_clicking_away_from_a_new_playlist_name_keeps_the_place_the_click_led_to`.**
It walks the path from the starting state, as the rulebook's Reachability rule requires:

1. Build and present the sidebar, then call `rebuild(&shared, Some(ViewSource::MyStats), …)`
   before any `on_select` is wired. The user starts on My Stats.
2. Wire an `on_select` recorder (the pattern in
   `focus_driven_selection_browses_without_routing_but_activation_routes`).
3. Click the PLAYLISTS `+` button (`shared.playlist_add_button`, `emit_clicked`). Pump the main
   context until the new row's `gtk4::EditableLabel` reports `is_editing()`. Find the new id in
   the DB, and find the editor by descending from
   `find_row(&shared, &ViewSource::Playlist(id))`.
4. Set the editor's text to `"Road trip"`.
5. Navigate the way the stats artist link does: call
   `sidebar_session::sync_current_source(&shared, &<artist source>)`, as
   `library_shell::route_to_place_with_viewport` does for an artist.
6. End the edit the way a focus loss does: `editor.stop_editing(true)`. This runs the production
   `connect_editing_notify` closure with `CommitFocus::Preserve`, which is the click-away path.
   Do not move real focus to trigger it: under Xvfb without a window manager, anything tied to
   window activation is unreliable. First confirm that this call reaches `commit_and_rebuild`
   (the playlist name changes in the DB).
7. Pump, then assert:
   - the recorder saw no `Playlist(id)` (it should be empty);
   - `shared.current_source` is still the artist;
   - the DB name is `"Road trip"`;
   - the playlist row exists and is not the listbox's selected row.

**Test B: `nav_14a_enter_on_a_new_playlist_name_keeps_the_current_view`.** Same start (My Stats,
`+`, editing). Then call `commit_and_rebuild(&shared, id, "Road", CommitFocus::Row)` directly,
because a real Enter key cannot be delivered reliably without a window manager. Pump, and assert:
no `on_select` call, `current_source` is still My Stats, and the DB name is `"Road"`. Assert row
focus only if it is reliable headless; otherwise leave focus out and say so in a comment.

**Control arm (mandatory).** Run both tests on the unchanged code and record the failure:
`on_select` must have received `Playlist(id)`. A test that is green before the fix proves nothing
and must be rebuilt until it is red for the right reason. Commit the red tests on their own, so
the history shows the control arm.

Run them with the isolation recipe from AGENTS.md:

```
dbus-run-session -- xvfb-run -a env \
  XDG_DATA_HOME=$(mktemp -d) XDG_CACHE_HOME=$(mktemp -d) XDG_STATE_HOME=$(mktemp -d) \
  GDK_BACKEND=x11 WAYLAND_DISPLAY= REPRISE_AUDIO_SINK=fakesink \
  cargo test -p reprise-gnome --bins -- --ignored --exact <full::test::path>
```

Run it once per test, because two GTK tests in one process panic ("initialize GTK from two
different threads"). The full paths have the prefix
`ui::sidebar::sidebar_playlist_quick_add::display_tests::`, followed by the test name. Check a
path with `--list`. `scripts/check-display-tests.sh --rule-named` is the alternative: it runs
each ignored test in its own process.

Send the log to a file instead of the context, and read the verdict from the exit code.

### Task 2: the fix

In `commit_and_rebuild`, replace `Some(ViewSource::Playlist(playlist_id))` with `None`. Keep the
reason string, `notify_playlists_changed`, and the `CommitFocus` focus handling exactly as they
are. Remove the `ViewSource` import only if it is now unused (`find_row` still takes one). Both
tests go green.

### Task 3: rule and doc comment

- Insert directly after NAV-14 in `docs/ux-rules.md`:

  > - **NAV-14a** [active] [gtk] — **Naming a new playlist does not move the view.** Committing
  >   the inline name, whether by Enter, Tab, or focus moving away, saves the name and nothing
  >   else: the content stays on the view the user was on, or on the place a click elsewhere led
  >   to. The new row stays in the sidebar, not selected; opening the playlist takes an ordinary
  >   click on its row. *Tests:*
  >   `nav_14a_clicking_away_from_a_new_playlist_name_keeps_the_place_the_click_led_to`,
  >   `nav_14a_enter_on_a_new_playlist_name_keeps_the_current_view`.

  The owner settled the text in the grill, so the entry carries no `REVIEW` marker.
- Fix the doc comment on `sidebar::rebuild` (`sidebar.rs`, around lines 543–546) by dropping "and
  after creating a playlist (switch straight to it)". Neither creating nor naming a playlist
  forces a selection any more.

### Task 4: gates

Run `cargo fmt --check`, `cargo clippy --all-targets --workspace -- -D warnings`,
`cargo test --workspace`, `scripts/check-ux-traceability.sh`, and the rule-named display suite
(`scripts/check-display-tests.sh --rule-named`) under the isolation recipe. Logs go to files;
read every verdict from the exit code, never through a pipe. The full merge-readiness gate runs
before landing, on a clean worktree, through `heavy-run heavy`.

## Out of scope and observations

- **A related hazard, not this issue:** the commit rebuild recreates every sidebar row from an
  idle that can run between a pointer press and its release. A click on another *sidebar row*
  while the name is being edited may therefore lose its release on a destroyed row. This was read
  from code only and is unproven. If the tests or the deck show it, file it as a separate issue;
  do not fix it here.
- #1499 (`Gtk-CRITICAL gtk_adjustment_configure`) is a separate plan.

## Done when

- Test A and test B were red on the unchanged code for the right reason, and are green after the
  fix.
- NAV-14a is `[active]`, both tests are named after it, and `check-ux-traceability.sh` passes.
- The gates in task 4 pass.

## Parallelität

No cut: one strand. Every change sits in one small file group: `sidebar_playlist_quick_add.rs`,
its new display-test sibling, the doc comment in `sidebar.rs`, and the NAV-14a entry in
`docs/ux-rules.md`. The tests and the fix touch the same function, and the rule names the tests,
so no disjoint second group exists. The work is a few hours, not a wave.

- **Strand `playlist-name-commit-keeps-navigation`** owns
  `crates/reprise-gnome/src/ui/sidebar/sidebar_playlist_quick_add*.rs`,
  `crates/reprise-gnome/src/ui/sidebar/sidebar.rs` (doc comment only), and `docs/ux-rules.md`
  (the NAV-14a entry only).
- **Merge order:** not applicable.
- **Post-merge cross-checks:** none required. Optional: re-run the deck mission
  `first-time-exploration` with seed 29 and check that the artist click ends on
  `source=artist:…`.
