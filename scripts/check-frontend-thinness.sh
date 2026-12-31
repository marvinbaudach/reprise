#!/usr/bin/env bash
#
# Measures how much application logic still lives in the GTK frontend and
# refuses to let it grow.
#
# The thin-core plan turns `reprise-gnome` into an adapter: snapshot to
# widget, signal to command. That is a long migration, so instead of one
# unenforceable rule this script pins the current numbers and treats every
# one of them as a ceiling. A commit that adds a direct database call to the
# frontend fails here; a commit that extracts one fails too, until it lowers
# the budget in the same change. A budget nobody lowers is a budget nobody
# believes.
#
# Two categories are not budgets but bans: `reprise-gnome` reaches zero
# GStreamer and zero zbus today, and it stays there.
#
# Comments are stripped before counting. Without that, `ui/mod.rs`'s own
# module documentation — which explains that the frontend must not touch
# GStreamer or zbus — would trip the check that enforces it.
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$repo_root"

frontend=crates/reprise-gnome/src
shared_view=crates/reprise-view/src
# PR #370 removed the obsolete FILTERS label and unscoped
# search_chip_label API; the search popover work (#385) then added the
# commit chip. On top of both, the app-wide column editing work moved
# layout, key and width code out of reprise-gnome into reprise-view.
# Dropping the phone-only podcast/YouTube preparation action removed five
# obsolete presentation lines. Removing the two-step preparation progress API
# that went with it — PreparationProgress, progress_copy and the four
# "Step 2 of 2" titles, none of which had a consumer left — removed 55 more.
# This floor is the measured sum; future migration waves raise it. Concerts
# saying where a ticket stands (#493) gave the column set a seventh entry —
# Source, its name arm and its default visibility, against the trailing pin
# that Tickets no longer needs: one production line net.
# The artist portrait leading the concert row (#600) added an eighth entry:
# ConcertColumn::Cover, its name arm, its leading pin and the two layout
# contracts that hold the default order — six production lines.
# The sync bar counting work units instead of bytes gave the progress copy the
# unit fields it needs — done, total and the running unit's bytes replacing the
# run-wide byte pair, plus the units and estimated remaining time the agent
# surface reads: nine production lines.
# The queue projection's tail diff (#853) — LastTail, TailChange, the hinted
# shape in change_from and the identity it is trusted against — 54 production
# lines.
# A dead-code sweep then removed 37 lines that no frontend could reach:
# oklch_light with its two chroma bounds (oklch_clamp is the one in use), and
# action_copy with the PageActionCopy it alone built, plus the two mnemonics
# only it read — the device-sync page calls projection::eject_sensitive
# instead. This lowers the floor for the same reason the preparation-progress
# API did: presentation code with no consumer left is not shared logic, and a
# floor held up by dead lines measures nothing.
# The filter pill's chip model (#909) removed two message functions this
# floor never noticed losing, because the GTK-only `ChipLead` and its
# lead/value/remove-label decisions still lived in reprise-gnome. Moving that
# model into `reprise-view::filter_chip` — the owned `ChipLead`, the
# `ChipRemoveLabel` split between shared and GTK-only remove text, the chip
# model itself and its three constructors — raised the floor by 28 lines.
# Dropping the `#[allow(clippy::enum_variant_names)]` on `QueueReorderOp`, which
# no longer silenced anything, removed one attribute line and lowered it by one.
# Quick Open's result model and the sleep timer's decisions moved into
# `reprise-view::{quick_open,sleep_timer}` (GNOME UX wave 1): +334 lines.
# The never-crash `cfg_attr` deny block at the crate root: +11 production lines.
# The Now Playing cover's shadow and ground cast moved their colour decisions
# into `reprise-view::{shadow_tone,ground_tint}` — the shadow's tone per pixel
# at a fixed OKLab lightness, and the ground's tint at the stylesheet ground's
# own luminance, so the colour rule exists once for every frontend: +133 lines.
# The smart playlist editor's form — value parsing and formatting per field
# kind, rule and draft validation (#1576) — lives in
# `reprise-view::smart_playlist`: +173 lines.
# Context-carrying plural forms for the device-sync counts: +36 lines.
view_floor=2882

echo "== Frontend thinness =="

# Every budget below is a ceiling AND a floor: it must equal the measured
# count. Lower it in the same commit that removes a use. Never raise one
# without a reason recorded in the commit message.
# The Db-handle migration removed shared `Rc<RefCell<Connection>>` ownership
# from GTK, moved public Core calls to `&Db`, and sealed `Db::conn()` inside
# Core. The remaining rusqlite count includes error types and domain names
# containing `Connection`; direct access to the owned connection is a
# separate zero-tolerance ban below.
# The wizard becoming the only question (#930) deleted the online-discovery
# banner, and with it the frontend's last `rusqlite::Error` return type: its
# `initial_visibility` asked the Db whether to show the banner at all. The
# wizard answers that now, so the count drops by one.
# Deleting the Artist News fetch worker, whose last request path was already
# gone, took its `reprise-artist-news` thread with it: threads drop by one.
# Quick Open names `ActionOutcome::NoConnectionRetry` in its radio dispatch, as
# the radio view does. The pattern's bare `Connection` counts that variant name,
# not a database handle: rusqlite rises by one without any new Db access.
# Last.fm's removal deleted `preference_lastfm.rs`, its keyring handling and
# the Last.fm half of `preference_dependencies.rs`, and the single ListenBrainz
# status row replaced the connect/test/disconnect rows: rusqlite drops by
# twenty-seven, from 115 to 88 (the count is `ConnectionStatus` names).
# The ListenBrainz scrobbling loop was split out of `scrobble_runtime.rs` into
# `scrobble_worker.rs` to keep both files under the 800-line cap; it is the
# same loop, so workers rise by that one file.
# The refused-listen quarantine (#1535) moved the flush out of
# `scrobble_worker.rs` into `scrobble_flush.rs`; the reshaped worker names
# one rusqlite-counted identifier fewer: rusqlite goes from 88 to 87.
# The set-aside listens row (#1548) keeps its count through "Connecting…" and
# names that status twice in the row model: rusqlite rises by two, both of them
# `ConnectionStatus` names, not database access.
# The rusqlite pattern was corrected: bare `Connection` matched as a substring,
# so it also counted `ConnectionStatus`, `NoConnectionRetry` and the "Connection
# error" string literal, none of them database access. It now matches
# `Connection` only as a whole word that is not opening a string literal.
# Counts before and after this correction are not comparable: 89 became 46, all
# of the difference being those false matches (40 `ConnectionStatus`, 2
# `NoConnectionRetry`, 1 literal); the 46 left are all `rusqlite::` paths.
declare -A budget=(
  [rusqlite]=46
  [filesystem]=13
  [threads]=14
  [workers]=8
)

# Prints the frontend's *production* lines as `path:line:code`.
#
# Three exclusions, all deliberate:
#
#   - Comment-only lines. Without this, `ui/mod.rs`'s module documentation —
#     which explains that the frontend must not touch GStreamer or zbus —
#     would trip the check that enforces it.
#   - `#[cfg(test)]` blocks at column zero, up to their closing brace at
#     column zero. Test code legitimately opens databases and files;
#     counting it would punish writing tests. Skipping the block rather than
#     truncating the file matters: production code that happens to sit after
#     the test module stays measured.
#   - `test_db.rs`, whose entire module is declared behind `#[cfg(test)]` in
#     `main.rs`. This scanner reads files independently and cannot infer that
#     crate-level module gate from the helper file itself.
frontend_code() {
  local file
  while IFS= read -r file; do
    awk -v path="$file" '
      /^#\[cfg\(test\)\]/ { skipping = 1; next }
      skipping && /^\}/      { skipping = 0; next }
      skipping                { next }
      { print path ":" FNR ":" $0 }
    ' "$file"
  done < <(
    find "$frontend" -name '*.rs' -type f \
      ! -name '*_tests.rs' \
      ! -name 'test_db.rs' \
      | sort
  ) \
    | rg --invert-match ':[0-9]+:[[:space:]]*(//|/\*|\*)'
}

count() {
  local pattern=$1
  frontend_code | rg --count-matches "$pattern" || true
}

failed=0

check_budget() {
  local name=$1 pattern=$2
  local actual
  actual=$(count "$pattern")
  actual=${actual:-0}
  local allowed=${budget[$name]}
  if (( actual > allowed )); then
    echo "frontend thinness: $name grew from $allowed to $actual" >&2
    echo "  the frontend must get thinner, not thicker — move this into reprise-core" >&2
    failed=1
  elif (( actual < allowed )); then
    echo "frontend thinness: $name is down to $actual (budget still says $allowed)" >&2
    echo "  lower the budget in scripts/check-frontend-thinness.sh to $actual" >&2
    failed=1
  else
    echo "  $name: $actual (at budget)"
  fi
}

check_ban() {
  local name=$1 pattern=$2
  local actual
  actual=$(count "$pattern")
  actual=${actual:-0}
  if (( actual > 0 )); then
    echo "frontend thinness: $name is banned in the frontend, found $actual use(s)" >&2
    frontend_code | rg "$pattern" | head -5 >&2
    failed=1
  else
    echo "  $name: none (banned)"
  fi
}

check_budget rusqlite 'rusqlite::|use rusqlite|params!|\.prepare\(|\.query_row\(|(^|[^"[:alnum:]_])Connection\b'
check_ban db_handle_access '\.conn\('
check_budget filesystem 'std::fs::|use std::fs|File::open|File::create|create_dir|remove_file'
check_budget threads 'thread::spawn|thread::Builder'
check_ban gstreamer 'gstreamer|\bgst::|use gst\b'
check_ban zbus 'zbus'

echo "== Shared filter grammar =="

check_single_filter_definition() {
  local name=$1 matches actual
  matches=$(frontend_code | rg "const ${name}\\b" || true)
  actual=$(wc -l <<<"$matches")
  if [[ -z $matches ]]; then
    actual=0
  fi
  if (( actual != 1 )); then
    echo "frontend thinness: $name must have exactly one definition, found $actual" >&2
    if [[ -n $matches ]]; then
      echo "$matches" >&2
    fi
    failed=1
  else
    echo "  $name: one definition"
  fi
}

check_single_filter_definition FILTER_BAR_MIN_HEIGHT
check_single_filter_definition FACET_PAGE
check_single_filter_definition VALUE_PAGE

# Business workers are counted as whole files rather than call sites: the
# unit that has to move into the core is the worker, not the line.
worker_files=$(find "$frontend" -name '*worker*.rs' -not -name '*_tests.rs' | wc -l)
if (( worker_files > budget[workers] )); then
  echo "frontend thinness: ${worker_files} worker files, budget ${budget[workers]}" >&2
  failed=1
elif (( worker_files < budget[workers] )); then
  echo "frontend thinness: ${worker_files} worker files remain (budget says ${budget[workers]})" >&2
  echo "  lower the budget in scripts/check-frontend-thinness.sh to ${worker_files}" >&2
  failed=1
else
  echo "  workers: ${worker_files} files (at budget)"
fi

echo "== Shared view layer =="

# P1a moves production presentation logic from reprise-gnome into
# reprise-view. Unlike the frontend budgets above, this number is a floor:
# every migration wave raises it in the same commit that moves code. Tests,
# blank lines and comment-only lines do not count.
shared_view_code() {
  local file
  while IFS= read -r file; do
    awk '
      /^#\[cfg\(test\)\]/ { skipping = 1; next }
      skipping && /^\}/      { skipping = 0; next }
      skipping                { next }
      /^[[:space:]]*$/        { next }
      /^[[:space:]]*(\/\/|\/\*|\*)/ { next }
      { print }
    ' "$file"
  done < <(find "$shared_view" -name '*.rs' -type f | sort)
}

view_lines=$(shared_view_code | wc -l)
view_lines=${view_lines//[[:space:]]/}
if (( view_lines < view_floor )); then
  echo "shared view layer: production lines fell from $view_floor to $view_lines" >&2
  echo "  the shared view layer must grow, not shrink — move presentation logic into reprise-view" >&2
  failed=1
elif (( view_lines > view_floor )); then
  echo "shared view layer: production lines are up to $view_lines (floor still says $view_floor)" >&2
  echo "  raise view_floor in scripts/check-frontend-thinness.sh to $view_lines" >&2
  failed=1
else
  echo "  production lines: $view_lines (at floor)"
fi

echo "== Dead-code allowlist =="

# A dead-code suppression is how an escape hatch survives review: it silences
# the one compiler warning that would have asked why the item still exists.
# The extraction ahead will produce plenty of candidates, so the existing
# ones are pinned per file. A new one has to justify itself by editing this
# list, in the commit that adds it.
#
# Every spelling counts, because a gate that catches one form and misses the
# others reads as coverage. Suppressions now carry a `reason = "..."`, which
# rustfmt lays out across several lines, so the pattern is multi-line (`-U`)
# and matches the lint name anywhere inside the attribute's argument list:
# `#[allow(dead_code, ...)]`, `#[expect(dead_code, ...)]`, the inner `#![...]`
# forms that silence a whole *file*, `#[cfg_attr(..., allow(dead_code, ...))]`
# and lists such as `allow(unused, dead_code)`. The count is per file, so
# swapping one suppression for another in the same file still has to be
# reviewed here. The pattern allows one level of nested parentheses, which is
# what a `cfg_attr(feature = "x", allow(...))` wrapper needs.
allowlist=$(cat <<'ALLOWLIST'
crates/reprise-cli/tests/common/mod.rs:1
crates/reprise-gnome/examples/row_loss_dump_repro.rs:2
crates/reprise-gnome/src/ui/browse/browse_bar.rs:1
crates/reprise-gnome/src/ui/stats/stats_band_card.rs:2
crates/reprise-gnome/src/ui/stats/stats_band_tile.rs:1
crates/reprise-gnome/src/ui/stats/stats_bands_card.rs:1
crates/reprise-gnome/src/ui/stats/stats_genre_card.rs:1
crates/reprise-gnome/src/ui/stats/stats_songs_card.rs:4
crates/reprise-gnome/src/ui/stats/stats_view.rs:3
crates/reprise-gnome/src/ui/table_selection/anchor.rs:3
crates/reprise-gnome/src/ui/tag_edit/tag_editor.rs:1
ALLOWLIST
)

# `LC_ALL=C`: the allowlist below is stored in byte order, and a
# locale-aware `sort` collates '.' and '_' differently — so without this
# the check passes or fails depending on the contributor's locale rather
# than on the code. It flip-flopped exactly once, between two commits
# whose authors' shells disagreed, before this line existed.
actual_allows=$(rg -U --no-heading --count '(allow|expect)\(([^()]|\([^()]*\))*\bdead_code\b' crates --glob '*.rs' | LC_ALL=C sort)

if [[ $actual_allows != "$allowlist" ]]; then
  echo "dead-code allowlist drifted:" >&2
  diff <(echo "$allowlist") <(echo "$actual_allows") >&2 || true
  echo "  a '<' line is an entry that disappeared — delete it from the allowlist here" >&2
  echo "  a '>' line is a new dead-code suppression — justify it in the commit and add it" >&2
  failed=1
else
  echo "  $(echo "$actual_allows" | wc -l) files, unchanged"
fi

echo "== Unused dependencies =="

# cargo-machete is not vendored; when it is missing this says so instead of
# passing quietly, because a skipped check that looks green is worse than a
# check that is honestly absent.
if command -v cargo-machete >/dev/null 2>&1; then
  # Metadata resolves package names such as `md-5` -> `md5` and
  # `gettext-rs` -> `gettextrs`, avoiding false unused-dependency reports.
  if ! cargo machete --with-metadata; then
    echo "cargo machete found unused dependencies" >&2
    failed=1
  fi
else
  echo "  SKIPPED: cargo-machete is not installed (cargo install cargo-machete)"
fi

# Not enforced here, and deliberately so: `-D unreachable-pub` sounds like a
# lint flip but measures 1240 sites in reprise-gnome, roughly 60% of them
# `pub const` string-table entries inside modules that are already private to
# `crate::ui`. Turning it on means a mechanical edit touching most of the
# crate, which would collide with every open branch for very little signal.
# It belongs in its own commit at a quiet moment, not bolted onto this gate.

if (( failed != 0 )); then
  exit 1
fi

echo "Frontend thinness lint passed"
