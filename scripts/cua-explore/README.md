# Exploratory UX agents

This opt-in harness lets a code-blind agent explore Reprise like a curious or
impatient user. It records every interaction as before/action/after CUA evidence
and applies deterministic UX oracles to the resulting accessibility snapshots,
geometry, timings, pointer results, and process logs.

It is intentionally not part of ordinary CI. A maintainer runs it on a clean
candidate snapshot before promoting `dev` to `main`, reviews the evidence, and
decides whether an observation is a defect. Timing and layout heuristics remain
advisory until a finding reproduces in two fresh profiles.

## What it probes

The mission deck gives agents different goals and user mindsets:

| Mission | Persona and pressure |
| --- | --- |
| `first-time-exploration` | A first-time listener with no Reprise vocabulary discovers local playback and reports unexplained states. |
| `hover-affordance-sweep` | A reviewer points at every named button-like control before clicking anything. |
| `section-search-isolation` | A curious source-switcher checks that search follows the visible section instead of silently affecting Music. |
| `pointer-layout-reachability` | An impatient pointer user changes window sizes and probes handlers, hit targets, overlays, misrouted clicks, scrolling, and late layout movement. |
| `offline-recovery` | A commuter loses and regains connectivity while local music and network-backed sources remain open. |
| `large-library-stress` | A power user works in 100,000 generated rows, selects 512 independent writable fixtures, changes metadata, cycles sorting, combines filters, and scrolls aggressively. |

The oracles look for runtime criticals and panics, inaccessible or invisible
actions, semantic actions with no visible effect, semantic/pointer disagreement,
pointer occlusion, misrouted clicks, reversed or jumping scroll, lost selection,
main-loop stalls, slow feedback, waiting without visible status, uninvited layout
shifts, and offline transitions that break local-music behavior.

These are anomaly detectors, not substitutes for product judgement. Expected
animation, resize adaptation, and progress movement are excluded by the oracle
contracts. Real Wayland rendering, physical input devices, audible playback,
portals, media keys, and actual network behavior still require the manual GNOME
pass in `RELEASING.md`.

## Run it

List or validate missions without building or launching the app:

```sh
scripts/cua-explore/run.sh --list-missions
scripts/cua-explore/run.sh --validate-only \
  scripts/cua-explore/missions/offline-recovery.json
```

Run the built-in seeded, code-blind explorer from a clean worktree:

```sh
evidence_root="$PWD/target/cua-explore-evidence"
scripts/cua-explore/run.sh \
  scripts/cua-explore/missions/first-time-exploration.json \
  "$evidence_root/first-time-seed-11" --seed 11
```

After every launch and every restart the runner polls `get_window_state` until
the snapshot is undegraded and holds more than the bare window element. The X11
window exists before the app registers with the AT-SPI registry, and a run that
starts in that gap stays blind for its whole duration. The wait is condition
based, capped at 60 seconds, and reports the driver's `degraded_reason` when the
cap is reached.

Element positions do not come from cua-driver. Under X11/Xvfb the AT-SPI SCREEN
coordinate space reports (0, 0) for every node - measured on Reprise (170 of
170) and on gnome-calculator (107 of 107) - so the driver adds the window origin
and lands every element on the same pixel. The harness therefore walks the
accessibility tree itself in WINDOW coordinates, starting at the frame child of
the application - the application node carries no component interface, and
starting there would shift both walks by one level - normalises against the
frame node, and adds the window origin from `list_windows`. The frame node's
own WINDOW rectangle is retained per snapshot in `summary.json` under
`geometry_measurements[].calibration`:
normalising against it is right exactly when it is the same rectangle as the
`list_windows` entry, and the sizes are the test for that. Geometry is resolved per element, not per tree: cua-driver returns one entry
per indexed row - measured 180 against 485 nodes in the full walk, and not a
cap, since its `max_elements` defaults to 5 000 - so the two trees are never
the same shape. Elements are grouped by their own key of role, label, width and height. A group
resolves only when the driver and the walk hold the same number of nodes for
that key, and they are then paired in walk order - sound because both enumerate
the same tree in pre-order and the driver's elements are a subset of the walk,
so equal counts on a subset mean the sets are identical. Anything else leaves
that group alone without geometry while the rest keep theirs. Pairings inside a
group are counted separately as `resolved_ordered`, because they rest on that
subset argument rather than on the key alone. `subset_violations` counts the
elements in groups where the driver reports *more* nodes than the walk can see:
those never pair, and a non-zero count is evidence against the subset argument
everywhere else too. The
position oracles skip untrusted elements. `summary.json` records one entry per
snapshot under `geometry_measurements`, named by executor generation and state.
Each successful entry carries its own resolution quota (resolved, unmatched,
ambiguous, degenerate, outside the window) and calibration; each failed entry
names the reason. The report renders generations separately, so a clean restart
cannot overwrite an earlier untrusted measurement.

The two driver tools take pixels in different spaces, measured from their own
schemas: `move_cursor` with `scope=desktop` takes desktop coordinates, while
`click` takes x/y together with `window_id` in window-local pixels of the screenshot
the driver returned. On cua-driver 0.33 that screenshot is shrunk when the window
exceeds about 1.15 megapixels (`frame_scale` 0.8475 for the 1600x1000 mission
windows), so those pixels are the window pixels times `frame_scale`. Every pixel
click therefore goes through `window_pointer_point`, which subtracts the window
origin exactly once, asserts the point lands inside the target's own rectangle, and
only then applies `frame_scale`. A point outside its target is a coordinate-space error in the
harness, not a measurement, so it fails loudly rather than returning a number
that looks like a finding. The retained screenshots are the same shrunken pixels, so every
rectangle compared against them (hover oracle, hover probe, click probe) goes through
`to_screenshot_rect` with the snapshot's `frame_scale`; an unscaled rectangle
reported 39 `hover-affordance-missing` errors on 0.73, 37 of which were real hover changes.

Positions are only ever compared where both sides were measured. An element
whose geometry could not be resolved carries the driver's placeholder frame at
the window origin, and comparing that against a real measurement reported a
toast's buttons as moving 1051 px while they had not moved at all - six
reproduced `uninvited-layout-shift` findings that were entirely that artefact.
The same guard applies to the scroll-direction median, where a single
placeholder row is enough to invert the verdict.

Tests for the explorer start from `scripts/tests/fixtures/hover-sweep-observe.json`,
a verbatim recording of cua-driver output from a live run, and drive the public
`propose` entry point with the action gateway in the loop. Hand-written
fixtures disagreed with the driver three times running - role spellings, the
element container, the missing `actions` list - and each time the suite stayed
green while the real run did nothing. Role spellings live in exactly one place,
`ui_vocabulary.ROLE_ALIASES`; an unknown one still falls through unchanged and
fails where it is used.

On cua-driver 0.28 the sidebar sections were not exposed to accessibility at all; with
complete walks on 0.33 they appear as list items without actions. `Playlists` is the
exception: it is a heading, and the heading is not in the tree - neither is the
new-playlist button beside it. The section is reached through a playlist row, so the
generated `mixed-sources-128` profile carries one playlist (`Fixture Playlist`, four
tracks) and the mission maps the section to it with `section_handles`, a fixture-token
name that both the explorer and the audit resolve through `section_handles.py`. The sweep
measures the view it starts in first and records any section it cannot reach as
`reachable: false` instead of aborting the run.

The hover sweep points at every visible, enabled, actionable element whose role
has a hover contract - buttons and links strictly, rows, cells, tabs, chips and
tiles softly - and only when its position was actually measured, since a
placeholder frame would hover some other part of the window. Role spelling
comes from the hover rulebook rather than the mission's list, because the driver
answers with its own ("push button" for "button"). The sweep is bounded by the
mission's action budget, spread across the sections that actually have an
accessible handle - a section that can never be visited gets no share. The
reserve is the free exploration before the workload starts, one activation per
reachable section, the checkpoint and the finish, plus a small margin. On the
recorded snapshot that is 31 distinct targets in 44 actions against a budget of
220, so the mission budget already covers the surface; `summary.json` records
`hover_coverage` per section - candidates, reached, how many were left to
the budget, how many had no measured geometry, and how many vanished from the
window between being queued and being hovered (`skipped_vanished`; a target that
is no longer offered is dropped, not sent to the gateway) - so a partial sweep
is a stated result and never a silent one.

The cursor exclusion box is switched by measurement, not by assumption. Once
per launch the runner parks the pointer, moves it away and parks it again,
comparing the parked region across the three captures: a drawn pointer
disappears and comes back, a moving interface does not return to the same
pixels. Only when the pointer really lands in the capture does the hover oracle
exclude it - a blanket 48 px box blinds every icon button smaller than itself,
which is exactly what the hover rule is about. The measurement is retained as
`cursor-visibility.json` and in `summary.json` under `cursor_visibility`.

The same label appears several times in the tree - a cell, a button and a
toggle button can all read "Add filter" - and only one of them carries the
AT-SPI action. cua-driver reports no actions at all, so picking a target by
role landed on a shell that never had one and the app was blamed for it. The
accessibility walk reads the Action interface per node and the matcher hangs it
on the driver element that owns it, over the same bridge as the geometry.
Exactly one candidate with an action is the target; several refuse the choice;
none is its own finding, `no-accessible-action`, because a control that offers
assistive technology nothing to invoke is a real fault and a different one from
an action that fires and does nothing. `suspected-no-handler` now means only
the latter.

`suspected-no-handler` cannot tell two different faults apart, because the
explorer activates over AT-SPI: either the control does nothing at all, or only
its accessibility action is unwired while a real click works. The click probe
drives one control both ways and contrasts what each changed - state signature,
changed pixels inside the element, and the rating stars, which are individual
buttons labelled with a glyph:

```sh
scripts/cua-explore/run.sh --click-probe "☆" \
  scripts/cua-explore/missions/first-time-exploration.json \
  "$evidence_root/click-probe-1"
```

Neither row changing means the control does nothing. Only the pixel row changing
means assistive technology is offered an action that goes nowhere. The pixel
route is refused outright when the element's position was not measured, and a
target below 8 px carries a warning rather than a silent coin toss. Retained as
`click-probe.json` with two screenshots per route.

Every element-addressed action carries the `element_token` from the exact
`get_window_state` response that exposed its target. If a driver snapshot lacks
that preferred handle, the harness sends `element_index` together with the same
snapshot's `snapshot_id`; it never sends a bare index. This contract also covers
targeted `type_text`, `press_key`, and `scroll` calls. A token whose embedded
snapshot disagrees with the response's `snapshot_id` fails before dispatch, so
a stale handle cannot be rewritten to look current - and so does a token from a
response that carries no `snapshot_id` at all, because there is nothing to
check it against. The click probe marks `dispatched` only when the returned
action payload actually confirms dispatch; a row that was never dispatched says
so in its note and carries no verdict about the product.

Before trusting any hover verdict, settle whether a pointer move reaches the
app at all. The probe places the pointer on one named control twice - once
through cua-driver's `move_cursor`, once through a real X11 warp - and prints
the changed-pixel ratio inside the element's rectangle plus where X actually
reports the pointer:

```sh
scripts/cua-explore/run.sh --hover-probe "Add filter" \
  scripts/cua-explore/missions/hover-affordance-sweep.json \
  "$evidence_root/hover-probe-1"
```

The table puts `driver_frame` next to `measured_frame`: if two differently
sized controls share a `driver_frame`, that column is a placeholder rather than
a position. `x11_cursor` is the ground truth. If `move_cursor` leaves it at the park point,
the driver never moved the real pointer. If both routes land on the target but
only the X11 row changes pixels, `move_cursor` draws an overlay and the hover
path needs `xdotool`. The table is printed and retained as `hover-probe.json`
next to the two screenshots per route.

Every output directory must be new. Repeat a suspicious observation with a
second seed and fresh generated profile before treating it as confirmed:

```sh
scripts/cua-explore/run.sh \
  scripts/cua-explore/missions/first-time-exploration.json \
  "$evidence_root/first-time-seed-29" --seed 29
```

The built-in explorer is useful for reproducible first-time and pointer coverage
and regression baselines. It follows an activation of a visibly asynchronous
control with an explicit waiting-status observation, and uses real pixel
dispatch for the pointer mission. The large-library, section-search, and
offline-recovery missions refuse to start without a reasoning agent. Their
structured batch/sort/filter work, source routes, offline/restart/reconnect
sequence, and distinct seeded Music, Podcast, and Radio rows are audited from
retained actions and states rather than accepted as agent claims. Attach one
with an explicit JSON argument vector; the harness never invokes a shell:

```sh
agent_argv='["/absolute/path/to/reprise-ux-agent","--jsonl"]'
scripts/cua-explore/run.sh \
  scripts/cua-explore/missions/large-library-stress.json \
  "$evidence_root/large-agent-1" \
  --profile release --agent-command-json "$agent_argv"
```

The external process receives one JSON object per line containing the mission,
persona, latest normalized observation, and at most 20 recent actions. It must
return exactly one typed action per line. The accepted action vocabulary is
`activate`, `type` using named fixture tokens, `press`, bounded `hotkey`,
`scroll`, `resize`, `restart`, `set-connectivity`, explicit `wait`,
`complete-workload`, and `finish`. A checkpoint is accepted only when the
retained trajectory satisfies that workload's required action pattern. Offline
checks additionally require each cached source row exactly once during the
offline visit and after reconnect. The batch checkpoint is audited
independently: exactly 512 private database rows must carry the pinned genre and
year, exactly 512 disposable FLAC copies must have changed, and no other row may
carry those values. Reprise does not show a selection count outside the tag dialog; the batch audit therefore accepts the dialog title, read from the tree labels, as evidence—the missing display is an open UX finding, not a harness property. Exhausting the action budget without an explicit `finish`
is a failed run. Arbitrary text,
shell commands, destructive targets, stale element indices, unknown actions,
URLs, and exhausted budgets fail closed. The agent process receives only a
small allowlisted environment and a disposable `HOME`; it is nevertheless an
explicitly trusted executable, not a filesystem sandbox.

## The bundled reasoning agent

`agents/reprise_ux_agent.py` is the credential-free agent for
`section-search-isolation`, `offline-recovery`, and `large-library-stress`. It is a
seeded deterministic state machine: declarative workload phases are resolved against each
fresh observation, every action passes a local copy of the protocol gate, and missing
affordances get two observations plus a bounded alternate before a named note is retained.
It does not use a model, network transport, API key, or credential environment variable.

Pass the seed in the explicit agent argv; `run.sh --seed` controls only the built-in
explorer:

```sh
agent_argv="[\"/usr/bin/python3\",\"$PWD/scripts/cua-explore/agents/reprise_ux_agent.py\",\"--seed\",\"11\"]"
scripts/cua-explore/run.sh \
  scripts/cua-explore/missions/section-search-isolation.json \
  "$evidence_root/section-search-agent-11" \
  --agent-command-json "$agent_argv"
```

Agent observations and findings are condensed into the finish reason and written in full
to the disposable `HOME` as `agent-notes.jsonl`; the runner retains that file under
`evidence/agent/`. The vocabulary-only `agents/probe_agent.py` records up to 15 normalized
observations for the maintainer calibration run without attempting workload coverage.

## What counts as a search result

`search_results.py` decides which elements of a snapshot are results, because the driver
gives a sidebar entry, the column-header row, a table row and a source card nearly the
same shape (`ui_vocabulary` folds a list item onto `row`). The snapshot names every
element's parent, and the window's one `group` child is the page; inside it a result is a
data row (a `row` whose parent is a `list`, so the column-header row is not one) or a
text-only button (a `button` with no action and no toggle child, such as an episode
inside a source card - controls are buttons that carry a click or wrap a menu toggle).
The driver marks each element `result` in the observation; a snapshot without parent
links marks none and every consumer falls back to its rows. The trace projection, the
`section-search` and `combined-filter` audits and the agent's own scope and
duplicate-row checks all read the same list. The mission file lists routes in one order
and the agent, which reads it with sorted keys, walks them in another, so the
`section-search` audit looks each route up on its own.

## What the harness adds to the driver's tree

`get_window_state` indexes the nodes a client can act on. Four things the audits and the
plans need are not among them, and the harness reads them itself.

- **Unindexed labels.** A dialog title, the two halves of a filter chip ("Genre", "Genre 00")
  and the list's own counter ("4,974 of 100,000 tracks") appear only in `tree_markdown`, on
  lines that read `- label = "..."`. `tree_labels.py` parses them, in tree order, and the
  observation carries them as `tree_labels`; `ActionTrace` keeps them before and after each
  action. The batch audit reads the tag dialog title ("Edit 512 Tracks") there, the filter audit
  reads a chip as the facet name followed directly by its value, and a facet counts as applied
  when its chip is new and the rows or the counter changed (sorted by artist, the first page
  can be identical before and after a genre filter).
- **Column headers.** The headers are `column header` nodes in `tree_markdown` with no element
  index, and the header row is one `row` labelled with all six names, so a click addressed to
  it lands on the middle of the row. A mission that sorts (`sort-cycle`, or a batch edit with
  `sort_by`) asks the executor for the headers: it adds one element per header from its own
  walk, labelled `<Name> column header` (the bare name is also a facet in the Add filter popover
  and a field in the tag dialog), with the walk's rectangle and no AT-SPI action, so a click goes
  by pixel inside that header. The sort audit credits a column only for a click on its own header.
- **Popups.** The driver reports an open popover as its own window (`popups`), and the tree lists
  every row of a scrolled list at the position it would have, below the popover. The observation
  carries the popup rectangles, a matcher can ask for elements `in_popup`, and the filter plan
  scrolls the value list (`POPOVER_SCROLL_STEPS` pages at most, aimed at an item that is visible)
  until the wanted value is inside the popover before it clicks. A value is matched by pattern
  against its count ("1993 (106)"), because `contains` also takes a track row that holds the digits.

- **Source cards.** Podcasts and YouTube list a show or a channel as one card, a
  `gtk::Expander` whose header is a button with an `activate` action, and keep the episode
  behind it; the cached episode is in the tree only once the card is open. The offline plan
  therefore opens a card after it opens its section, while the page lists no result (the app
  keeps a card open across visits, and a second click would fold it again), and the offline
  audit reads the whole visit, from the section click to the next section, connectivity
  change or restart, instead of the state right after the section click.

The batch workload names its anchor: `anchor_title_pattern` picks the title cell out of a row label
(a row label is every cell, and the edit rewrites the year), and `sort_by` sorts by a column the
edit leaves alone first. The scroll anchor holds only when at least five rows are on both sides and
every one of them kept its position; a few rows that happen to keep theirs prove nothing.

## Evidence

Each retained run contains:

- `run-manifest.txt`: commit, mission, profile, seed, isolation facts;
- `summary.json`: counts and the explicit advisory status;
- `report.md`: human-readable findings with confidence and evidence;
- `trajectory.jsonl`: replayable typed actions and state identifiers;
- `states/`: normalized CUA snapshots and screenshots around interactions;
- `app-*.log`: one application log per launch or restart.
- `agent/*.jsonl`: retained bundled-agent notes or vocabulary observations, when present.

## Hover acceptance

The `hover` action moves the real desktop pointer after a driver preflight, captures a
baseline and hovered PNG, compares only the target rectangle, and returns the pointer to a
safe park point. Buttons and links without a visible change are errors; rows and cells are
warnings, while unsupported images or geometry produce informational evidence. Run the
single-dispatch safety check with `run.sh --hover-smoke MISSION OUTPUT`. Authoritative
sweeps use `--gtk-animations off`; compare an optional `on` run with `hover_compare.py` to
find affordances that disappear when GTK animations are disabled. Icon buttons without an
accessible name remain outside the sweep and are reported by the accessibility oracle.

The agent-free `hover-affordance-sweep` mission visits Music, Queue, Playlists (through the
fixture playlist), Podcasts, YouTube, Radio, and My Stats in that order. In each section it hovers at most 28 named,
actionable, enabled, visible button-like elements, sorted by geometry and label. Its
workload is complete when every section was reached, the configured minimum target count
was hovered, and at least one hover per section produced measurable screenshots. Hover
findings are the mission result and do not themselves make the workload incomplete.

Start review with `report.md`, then inspect the referenced before/action/after
states. A report with no findings means only that no anomaly was observed within
that persona, seed, action budget, and headless environment. It is not proof that
the feature is correct.

`report.py` also exposes pure confirmation and delta-minimization helpers for an
agent adapter that replays a candidate sequence. Confirmation retains only the
same evidence-bearing finding reproduced in at least two independent runs;
minimization removes actions only while the remaining sequence stays valid and
still reproduces the finding.

## What counts as an affordance

GTK4 hangs `listitem.scroll-to` on *every* row and *every* cell of a
`GtkColumnView`, `list.select-all` on every list, and the `win.*` / `window.*` /
`default.*` GActions on the window itself. None of those is a thing a user can
do; they are the instructions assistive technology uses to move around. Counting
them as affordances made all 52 table cells "actionable", and the first two
cells sharing a label then ended the run.

The rule lives in exactly one place, `ui_vocabulary.py`:

- **structural** — matches `STRUCTURAL_ACTION_PREFIXES`. Never an affordance.
- **invocable** — everything else. `MEASURED_INVOCABLE_ACTIONS` documents what
  has actually been observed (`click`, and nothing else across 1020 recorded
  snapshots of the 2026-08-10 night run).

Reprise on cua-driver 0.73 adds `clipboard.*`, `selection.*`, `link.*`, `menu.popup`,
`navigation.pop`, `tracklist.*`, `podcasts.*`, `radio.*` and `seek.*`: widget-scope GActions on
headings, labels, the page group, the track list and the position slider, all structural.
`activate` (a source card's header button) and `clear` (the search box) are invocable.

An **unknown** name counts as invocable — the same choice `ROLE_ALIASES` makes
for unknown role spellings: visibly wrong beats silently blind. Every unknown
name is counted in `summary.json` under `unknown_action_names` and raises one
`unknown-action-name` finding per run, so the next measurement can classify it.
`app.*` is deliberately *not* in the prefix list: it never appeared in any
recording, and this list documents what the app emits, not what it might emit.

Note that a role can still make an element actionable on its own
(`ACTIONABLE_ROLES`). The table's column header keeps counting as a target
because its role is `row` — what changed is the accusation: with no invocable
action it now yields `no-accessible-action` ("there was nothing to invoke")
instead of `suspected-no-handler` ("the app did not react").

## Ambiguous accessible names

Two nodes can legitimately share a name — a rating column has 27 buttons called
`★`. Refusing to choose between them used to end the run, which cost five of
twelve runs and roughly 4500 unspent actions in the night of 2026-08-10.

For a *measurement* refusing is right: a position you cannot prove must not be
invented, which is why `atspi_geometry` stays strict. For a *navigation* there
is no wrong answer, only an unrecorded one. So `_target` picks the first match
in reading order (`y`, then `x`, then `element_index`), records which one it
took and which alternatives existed, and raises one
`ambiguous-accessible-name` finding per name and run — a finding about the app,
which is what a screen reader user faces too.

One divergence to know about: `stable_key`'s `occurrence` counter in
`oracles.normalize_snapshot` numbers identical labels in *column* order
(`x`, then `y`), not reading order. Unifying the two would move every element
identity in the harness and belongs with the optional `key` target, not here.

## The mission declares its window

`missions/*.json` may carry `"window": {"width": …, "height": …}`. The runner
applies it once after every launch and restart, before the window origin is
resolved, and measures back what the window manager granted
(`summary.json → window_setup`). More than two pixels of drift raises
`window-size-not-honoured` — a warning, not an abort. If the measurement itself
fails (wmctrl gone, hung, or the window not found) the record degrades to
`achieved: null` plus an `error`, and the same warning is raised: measuring is a
read and gets a bounded retry, resizing is a write and never gets a second one.

This exists because the window size used to be inherited from whatever the app
defaulted to, and that default was below the width at which Reprise closes both
side panels. Every mission that navigates the sidebar was testing a window that
had no sidebar.

`pointer-layout-reachability` declares `1200x800` on purpose: its persona is
"impatient pointer user on a small display". It starts wide and is resized down,
so the collapse and its undo toast are part of what that mission tests. The
other five declare `1600x1000`.

## Input delivery on Xvfb

Raw input is delivered with `delivery_mode: "foreground"` from the first attempt:
a pixel click, a scroll or `type_text` without an element, and every `press_key` and
`hotkey`. Calls that carry an `element_token` or `element_index` stay on the AT-SPI
route, which is focus-free and needs nothing else. The constant is
`RAW_INPUT_DELIVERY_MODE` in `driver_transport.py`.

The reason, measured on cua-driver 0.33.3 (issue 1092). The default background route
for raw input is the XInput2 MPX pointer: the driver creates a `/dev/uinput` device and
waits for the X server to attach it as a slave device. Xvfb has no input hotplug, so
the wait always times out after about 5 s with `background_pointer_failed` (a pixel
click that hits no AT-SPI action, exit status 1) or `virtual master keyboard delivery
failed: timed out waiting for X input slave device ... uinput pointer` (a key or text
without an element; a scroll waits the same 5 s). It is not host load. The driver's own
`LINUX.md` says this path "needs a real Xorg + `/dev/uinput`" and names foreground
delivery as the escalation; foreground uses XTest and works on Xvfb. A real Xorg with
udev hotplug is not an option here, because it would also attach the host's own
keyboard and mouse to the private session.

Choosing foreground up front matters for timing as well: a background attempt that
waits out the timeout and is then retried would put five seconds inside the measured
action time, and the feedback and stall oracles would blame the app. The
response-driven retry stays as a safety net for element-addressed calls.
`foreground-desktop` in a mission's `forbidden` list means the live desktop. Foreground
delivery here activates a window on the private Xvfb and nothing else.

A key press aimed at a named element - clearing the search box with Escape - used to
send `press_key` with that element's token, which makes the driver call AT-SPI
`Component.GrabFocus`. GTK4 accessibles do not implement it: a plain `Gtk.SearchEntry`
and a plain `Gtk.Button` both answer `org.freedesktop.DBus.Error.NotSupported`, so the
fault is not in Reprise. The harness now focuses the element with a click, as a user
does, sends the key without an element address, and records the click as `focus_click`
in the step response. Typing is the same when the target is not an entry: the
`Show search` toggle that opens the search box has no AT-SPI EditableText, so the
driver would fall back to key events and the same `GrabFocus` call. Typing into an
entry keeps the element-addressed AT-SPI route.

A click addressed to an element with no AT-SPI click action - a list row, whose only
action is `listitem.scroll-to` - falls to the pointer inside the driver. The executor
asks for foreground delivery for such targets straight away. cua-driver 0.33.3 then
refuses to aim at a row whose centre another element owns (exit 1,
`element_bounds_unavailable`, `point_owned_by_another_element`, `effect: none`); 0.88.2
names it `element_not_visible` with `effect: refused`. That
answer proves the input never arrived, so it is booked like the other undelivered
shell: retained in `driver-faults.jsonl`, reported as `driver-action-undelivered`, and
no product verdict is drawn. The same holds for the accessibility re-click that
follows a pointer click with no visible effect: an undelivered probe never counts as
`ax_probe_changed`, so it cannot produce a `suspected-occlusion` verdict.

Every `get_window_state` carries `timeout_ms: 10000` (`SNAPSHOT_WALK_BUDGET_MS`). The
driver's default is 1000 ms for the whole accessibility walk and a walk that runs out
returns a partial tree flagged `truncated: true`, with every element after the cut
silently missing. Reprise's tree is 600-700 nodes and the walk took 1.0-1.2 s on a
loaded host, so single snapshots lost the `Music` row at random and the run ended with
`target is not actionable in fresh observation`. The budget is a ceiling, not a delay.

Every `get_window_state` also carries `full_output: true` (`SNAPSHOT_FULL_OUTPUT`). cua-driver 0.73
answers with a Markdown tree only, capped at 250 nodes, and no `elements` array; `full_output`
restores the 0.33 response with the 5 000-node walker limit.

The hover sweep's time budget is 2700 s for 220 actions. Each action costs a before
snapshot, an after snapshot and three settling snapshots; with complete accessibility
walks those took about 9.5 s per action on a host at load 10-14 (cua-driver 0.33.3),
which ran the previous 1800 s out at action 190 with every section already visited. At
host load 2-3 the same sweep takes about 20 minutes, so the larger budget only matters
when the host is busy.

## Known gaps on cua-driver 0.33 and 0.34

The deck runs every mission to a finish instead of aborting. `offline-recovery`,
`large-library-stress` and `section-search-isolation` reach `mission_complete` on cua-driver 0.34.1
(every `run-manifest.txt` records the driver version); `first-time-exploration` and
`hover-affordance-sweep` were last measured on 0.33.3. The reruns on
2026-10-10 (`dev` at `f3ce23ddfe` plus this branch, seed 11, release build) ended with all four
stress workloads complete and both offline workloads complete. Four things stopped them before,
and all four were in the deck rather than in the app: the sort audit credited five columns for
24 clicks that all hit one pixel of the header row; the batch audit keyed its scroll anchor on a
label that holds the year the edit rewrites, on a list sorted by that year, and looked for the
dialog title among nodes the driver does not index; the filter plan clicked a value below the
fold of its popover; and the offline audit looked for an episode that a podcast card keeps
folded. What each of them needed is under "What the harness adds to the driver's tree" above.

What is still open:

- cua-driver cannot click an item of a popup menu through its own `click`: on 0.33.3 and
  0.34.0 `Edit tags…` answers `element_bounds_unavailable` and the MPX fallback times out,
  so the plan clicks it by pixel. The other items of that menu are not exercised, and the
  pixel click has not been compared with the driver's own on 0.34.1.
- `misrouted-click` and `invisible-actionable` used to misfire on the Add filter popover
  (#1503). Both are fixed in the oracle: a default selection or focus on a control that was
  not on screen before the click is not a misroute, and an element below the fold of its
  scroller, or inside a popup, is not outside the window. They are covered by recorded
  snapshots, not by a rerun of the deck.
- Ctrl+F did not close the search popover in any of the 2026-10-10 runs, although SEARCH-6
  says it toggles it. That was the app, not the injected key: a real X11 key did not close it
  either, because the window's `<Control>f` accelerator did not fire while the popover's entry
  had the focus (likely because the popover is its own native surface). The
  search popover now closes itself on Ctrl+F (`search_6_ctrl_f_closes_the_open_popover_while_its_entry_has_focus`,
  a real X11 key through xdotool, with the same key opening the closed popover as its
  control). The plan still spends one click on the header it is about to sort by
  (`dismiss-popover-before-sort-before-edit`) and opens the search box with its opener before
  typing into it, so it does not depend on the key; the deck has not been rerun on the fix.
- The sort audit counts every click on a column header that moved the rows, so the one that
  sorts the batch edit's list by Title is counted as well (25 matching of 24 required in the
  last run). A sort-cycle that missed one of its own clicks would not be noticed.
- A result shaped as a button that carries a click or an action is not counted as a result
  (`search_results.py`): the audit would read a list made of such buttons as empty. A source
  card, whose action is `activate`, is no result either, and is only checked for being
  listed once (`agent-duplicate-cached-row`). Every result seen on 0.33 is a data row or a
  text-only button.
- The sidebar headings (LIBRARY, PLAYLISTS, SMART) and the new-playlist button used to be
  missing from the accessibility tree - from cua-driver's walk and from a plain `Atspi`
  walk of the same session - although the screenshot drew them. On `f3ce23ddfe` they are
  there (`heading "PLAYLISTS"`, `button "New playlist"`, indexed), so the candidate NAV-11
  defect no longer holds on the `large-library-stress` profile. The hover sweep still
  reaches the Playlists section through the playlist the generated profile carries
  (`section_handles`); it has not been rerun against the heading since.
- The bundled agent's plans address list rows with `dispatch: ax`. A row offers no AT-SPI
  click, and the driver refuses to aim at it by element. The executor therefore sends such a
  click by pixel (`dispatch: px`, with the `frame_scale`-corrected point, no accessibility
  probe afterwards) and records the reroute as `dispatch_rerouted` in the step response. Only
  when there is no window origin or frame to aim at does the click stay undelivered; it is
  then a `driver-action-undelivered` note at confidence 0.3 with `blocks_gate: false`, never
  an app finding. `no-accessible-action` is reserved for a click that was delivered and did
  nothing.

## Semantic dispatch fallback

The reasoning agent switches its effective activation policy from `ax` to `px`
only after three semantic actions were accepted by the driver, produced no
observable effect, and the same targets then responded to pointer dispatch.
That is the `semantic-route-unavailable` environmental finding.

A driver refusal is categorically different. It is a harness contract failure,
raises `DriverError`, aborts the action path, and never reaches the agent as an
ineffective activation. The one bounded exception is a background-delivery
refusal from an action whose schema accepts `delivery_mode`: the exact
`background_unavailable` or `background_pointer_failed` code object, or the plain
text `virtual master keyboard delivery failed:`. The harness retains and counts
that fault, retries once with `delivery_mode: "foreground"`, and records the
escalation in the step response. Every other error shell still fails closed, as
does a failed foreground attempt.
No refusal can schedule a pointer retry, increment the three-attempt fallback
counter, emit `semantic-route-unavailable`, or supersede the accessibility
oracle.

## When a run ends

| Class | Example | Behaviour | Exit |
| --- | --- | --- | --- |
| Observation | ambiguous label, missing section, incomplete checkpoint, driver frame that survived a retry | finding, run continues | — |
| Incomplete | budget spent, `mission_complete: false` | full report, valid evidence | 0 |
| Aborted | app died, driver unusable, isolation broken | report as far as it got, `abort_reason` set | 1 |

The exit code answers the only question a shell can answer: did the tool work?
Whether the *mission* reached its goal is in `summary.json → outcome` and in the
aggregate report. An incomplete mission is a result, not a failure — treating it
as one buried every legitimate one in the sweep's failure list.

## Driver faults

`CliTransport` retries a **read-only** call twice (250 ms, 500 ms) on malformed
JSON or a timeout. An empty exit-zero `get_window_state` response is classified
separately and gets a 1 s, 2 s, 3 s readiness ladder: the six-second bound spans
M4's measured 4.841-second gap between a visible window and a usable AT-SPI tree
without consuming a material share of a mission. It never generically retries
an action: a second `click` would be a second user input and would falsify the
run. The sole action escape is the response-driven `background_unavailable`
route above, which makes the driver's requested foreground delivery explicit
rather than replaying an unknown failure.

A response counts as a success only when it carries the payload
`SUCCESS_CONTRACT` names for that tool - `effect` for an input action,
`elements` for `get_window_state`, `x`/`y` for `get_cursor_position`, and so
on. Listing the known failures was tried first and does not hold: cua-driver
0.19.3 answers exit 0 with at least four shells that are not proven successes:
`{"status":"refused","refusal":{...}}`, a bare code object with neither of
those keys, a plain human-readable line, and a normal-looking outcome carrying
`escalation.reason == "delivery_failed"`. The first and third end the call. A
bare `background_unavailable` code object takes only the bounded foreground
escape described above; every other code object ends the call. The fourth
answers the contract and reports in the same breath that the input never
arrived: it is retained as a fault and marked undelivered, and an undelivered
action never produces a product finding. A tool the harness calls without an
entry in `SUCCESS_CONTRACT` fails too, rather than passing unchecked.

Every failed attempt is retained in `evidence/driver-faults.jsonl` with the
first 2000 characters of stdout and stderr. A parsed response with a refusal or
non-success status is retained there in full even when the process exits 0.
An exhausted empty response is reported as empty, not as invalid JSON, and all
four attempts remain in the fault log.
Each failure is counted in `summary.json → transport_faults` and reported once
per run as `driver-transport-fault`. The point is the payload: one malformed
frame killed a 20-minute run on 2026-08-10 and left nothing behind to diagnose.

## Oracle noise the deck filters out (#1503)

None of these changes what a run explores; each stops a harness artefact from reading as an
app finding. All are proven against recorded snapshots or scripted evidence, none against a
live app.

- `invisible-actionable` is reported once per element, not per step. A control is outside
  the window only when no window or popup (`popups`, matched by the element's centre) shows it
  and it is not merely scrolled below the fold: wholly under the window, within its
  horizontal extent and inside a scroller (an ancestor that is a `scroll pane` or also holds a
  `scroll bar`, never the window root), so a dialog's Save button pushed past the bottom is
  still reported
  (`oracle_visibility.py`). A control to the side of every surface is still reported.
- `misrouted-click` counts only controls that were on screen before the click.
- `row-selection-unobservable` (`info`) replaces `click-no-visible-effect` for one pointer click
  on a row that offers no action: AT-SPI reports a row's `selected` as null, so the state
  signature cannot show a selection. A row with an action, or a click over the accessibility
  route, keeps `click-no-visible-effect`.
  It also explains a silent wait, so no `missing-waiting-feedback` is added.
- A wait that expects a status stops as soon as the app logs `tag-edit batch completed` during
  the activation that precedes it or the waits after it (a line arriving during any other step is
  discarded)
  (`completion_log.py`; the log is the app's `app-N.log`), draws no
  `missing-waiting-feedback`, and counts as the progress probe of the batch audit
  (`completion_logged` on the trace). The line is a contract with
  `tag_save_refresh.rs`; a test fails if the source stops emitting it.
- `main-loop-stall` is attributed to app CPU only beyond what the step's cheapest snapshot
  cost: the app serves the accessibility walk, so a 1.1-1.4 s snapshot burns about that much
  CPU itself. A gap whose extra wall time that CPU also accounts for (under the stall threshold left idle)
  is reported as `snapshot-cost` (`info`); a long gap the CPU cannot explain stays a suspicion, and every stall
  record carries `snapshot_cpu_ms` and `app_cpu_excess_ms`.
- One run is one oracle engine and one set of target notes across relaunches, so a name is
  reported once per run, not once per launch.

Still needing a live app: the stale-token retry that fires but meets a stale token again on a
live tree, and the scroll sweep that counts 0 pages when the scroll lands after the settle
window.

## Oracles that never fire

`summary.json → oracle_activity` counts, per declared oracle, how often it was
*evaluated* and how often it *fired*. An oracle that never evaluates looks
exactly like a clean product, and nothing used to say otherwise; it now raises
`oracle-never-evaluated`. An oracle that is legitimately superseded (the
`ax`-only branches, once a run has switched to pointer dispatch) carries
`superseded_by` and stays silent without complaint.

## Where the fixtures come from

Never hand-write a fixture. Every one of them is copied verbatim out of a real
run, and two of them exist because hand-written ones disagreed with the driver
three times running.

There are two kinds, and mixing them up is the trap
`cua-explore-fixture-integrity.py` guards:

- **measured** (`night-2026-08-10-*`, `postfix-2026-08-10-sidebar-open`) —
  recorded *after* `CuaExecutor.with_measured_geometry`. Exactly what `_target`,
  `normalize_snapshot`, the explorer and the agent see. Carries `actions` and
  real `frame` values.
- **raw** (`hover-sweep-observe`, `postfix-2026-08-10-search-open`) — straight
  cua-driver output. No `actions` key, every `frame.y` is 0. Good for roles and
  labels, useless for actions.

`hover-sweep-observe.json` predates action injection entirely (2026-08-07). That
is why the ambiguity trap could pass the suite while it was killing real runs.

## Isolation and test data

The launcher refuses a dirty worktree and an existing evidence directory. It
builds the `test-fixtures` feature, creates a private Xvfb display, Openbox,
D-Bus session, AT-SPI registry, CUA daemon, XDG data/cache/config roots, and a
fake audio sink. It never launches on the live Wayland session.

All catalog rows are generated. Writable tag targets are independent copies of
the committed sine-wave FLAC fixture, each tagged in place with `metaflac` (title,
artist, album, album artist, genre, year and track number) from the same values that
fill its database row, so the application reads back what the database says. The
launcher therefore requires `metaflac`, and the manifest records one sha256 per copy
(`writable_audio_sha256_by_file`) as the baseline `batch-edit` is audited against.
They live inside a disposable, disk-backed profile
under `~/.cache/reprise-scratch` or the ignored worktree scratch root. Fixture
creation rejects existing paths and every path outside those two approved
scratch roots, including the real Reprise data and Music directories. The 100,000-row
profile materializes only 512 audio copies; the other rows exist solely in the
disposable database to exercise query, sorting, filtering, and rendering limits.

Reprise itself runs in an unprivileged private network namespace, so it cannot
reach host or internet services; an attached reasoning-agent process stays
outside that namespace so its model transport can work. Offline transitions do
not alter host networking. With `test-fixtures` enabled,
the window connectivity boundary watches one file inside the disposable profile
and projects its explicit `online` or `offline` value to all source views and
device sync. This exercises Reprise's offline presentation and recovery without
accounts, credentials, or external requests from Reprise. The mission's online
phase exercises presentation and state transitions, not a successful real
service response.

## Before promoting `dev` to `main`

This is a deliberate maintainer check, not a merge gate. On the exact clean
candidate commit, run at least the five supplied missions in release mode and
attach a reasoning agent for `large-library-stress`,
`section-search-isolation`, and `offline-recovery`. Use two fresh seeds for a new or changed area,
retain the evidence paths with the release notes, and
review every error plus warning. A repeated error blocks promotion until fixed
or explicitly accepted with evidence; a one-off heuristic finding is recorded
for follow-up rather than silently discarded.

Do not add this harness to `.github/workflows`. Large exploratory runs are
expensive, seed-varying by design when an exploratory agent is attached, and
depend on human UX judgement.
