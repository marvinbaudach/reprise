#!/usr/bin/env bash

# Two-axis main-window geometry and visual evidence. Sourced by run.sh.

# run.sh assigns repo_root before sourcing this file; the fallback keeps the
# reference resolvable for shellcheck and for anyone sourcing it standalone.
repo_root=${repo_root:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}

assert_snapshot_fits_requested_size() {
  local snapshot_path=$1 max_width=$2 max_height=$3 label=$4
  local width height

  width=$(jq -er '(.structuredContent // .).window_bounds.width' "$snapshot_path")
  height=$(jq -er '(.structuredContent // .).window_bounds.height' "$snapshot_path")
  if ((width > max_width || height > max_height)); then
    echo "$label exceeded ${max_width}x${max_height}: ${width}x${height}" >&2
    return 1
  fi
}

# Without a compositor the compact window is a few pixels larger than its card,
# so the size contract is read from the card, the first element in the window.
# The window itself is bounded separately, with room for that margin.
assert_compact_card_fits() {
  local snapshot_path=$1 max_width=$2 max_height=$3 size width height

  if ! size=$(jq -er '
    [(.structuredContent.elements // .elements // [])[]
      | select(.role == "generic") | .frame][0]
    | select(. != null) | "\(.w) \(.h)"
  ' "$snapshot_path"); then
    echo "compact window exposes no card: $snapshot_path" >&2
    return 1
  fi
  read -r width height <<<"$size"
  if ((width > max_width || height > max_height)); then
    echo "compact card exceeded ${max_width}x${max_height}: ${width}x${height}" >&2
    return 1
  fi
}

assert_snapshot_content_stays_inside_window() {
  local snapshot_path=$1 label=$2

  if ! jq -e '
    (.structuredContent.elements // .elements // []) as $elements
    | [$elements[] | select(.role == "window")][0].frame as $window
    | all(
        $elements[];
        (.frame.x == null or .frame.y == null or .frame.w == null or .frame.h == null)
        or (
          .frame.x >= $window.x
          and .frame.y >= $window.y
          and .frame.x + .frame.w <= $window.x + $window.w
          and .frame.y + .frame.h <= $window.y + $window.h
        )
      )
  ' "$snapshot_path" >/dev/null; then
    echo "$label contains UI allocated outside the window" >&2
    jq -r '
      (.structuredContent.elements // .elements // []) as $elements
      | [$elements[] | select(.role == "window")][0].frame as $window
      | $elements[]
      | select(
          .frame.x != null and .frame.y != null
          and .frame.w != null and .frame.h != null
          and (
            .frame.x < $window.x
            or .frame.y < $window.y
            or .frame.x + .frame.w > $window.x + $window.w
            or .frame.y + .frame.h > $window.y + $window.h
          )
        )
      | "\(.role) \(.label | @json) \(.frame)"
    ' "$snapshot_path" >&2
    return 1
  fi
}

# Reads only the saved snapshot, so it is cheap enough to run at any time.
assert_player_controls_are_exposed() {
  local snapshot_path=$1 label

  for label in "Reveal playing album" "Playback position" "Volume"; do
    assert_snapshot_contains "$snapshot_path" "$label"
  done
  if ! snapshot_exposes_label "$snapshot_path" "Play (Space)" \
    && ! snapshot_exposes_label "$snapshot_path" "Pause (Space)"; then
    echo "snapshot exposes neither Play nor Pause: $snapshot_path" >&2
    return 1
  fi
}

assert_full_player_controls_are_reachable() {
  local snapshot_path=$1 atspi_dump

  assert_player_controls_are_exposed "$snapshot_path"
  # The elapsed/remaining readouts are static text. cua-driver's walk reports
  # only interactive and structural roles — measured on 0.21.0, `label` never
  # appears in any snapshot and `get_window_state` has no switch to include it
  # — so this claim cannot be decided from `$snapshot_path`. Read the a11y bus
  # directly instead of quietly weakening what the scenario asserts.
  atspi_dump="${snapshot_path%.json}-atspi.json"
  if ! "$repo_root/scripts/cua-e2e/atspi_probe.py" \
    --pid "$APP_PID" \
    --dump "$atspi_dump" \
    --name-matches '^[−-]?[0-9]+:[0-9]{2}$' \
    --min-count 2; then
    echo "app does not expose both player time labels to AT-SPI: $atspi_dump" >&2
    return 1
  fi
}

assert_player_controls_stay_inside_window() {
  local snapshot_path=$1 label=$2

  if ! jq -e '
    (.structuredContent.elements // .elements // []) as $elements
    | [$elements[] | select(.role == "window")][0].frame as $window
    | all(
        $elements[]
          | select(
              .label == "Reveal playing album"
              or .label == "Play (Space)"
              or .label == "Pause (Space)"
              or .label == "Playback position"
              or .label == "Volume"
            );
        .frame.x >= $window.x
        and .frame.y >= $window.y
        and .frame.x + .frame.w <= $window.x + $window.w
        and .frame.y + .frame.h <= $window.y + $window.h
      )
  ' "$snapshot_path" >/dev/null; then
    echo "$label clips a primary player control" >&2
    return 1
  fi
}

assert_only_track_table_overflows() {
  local snapshot_path=$1 label=$2

  if ! jq -e '
    (.structuredContent.elements // .elements // []) as $elements
    | [$elements[] | select(.role == "window")][0].frame as $window
    | [
        $elements[]
        | select(
            .frame.x != null and .frame.y != null
            and .frame.w != null and .frame.h != null
            and (
              .frame.x < $window.x
              or .frame.y < $window.y
              or .frame.x + .frame.w > $window.x + $window.w
              or .frame.y + .frame.h > $window.y + $window.h
            )
          )
      ]
    | all(.[]; .role == "row" or .role == "list" or .role == "grid cell")
  ' "$snapshot_path" >/dev/null; then
    echo "$label lets non-table UI overflow the window" >&2
    return 1
  fi
}

# Click a toast's button straight from the snapshot that shows it: the toast
# expires within seconds, and a second snapshot can take that long on a busy
# machine.
click_toast_button_in_snapshot() {
  local snapshot_path=$1 label=$2 stem=$3 token

  token=$(element_token_for_label "$snapshot_path" "$label") || return 1
  cua_click_token "$APP_PID" "$WINDOW_ID" "$token" "$stem"
}

run_responsive_window_scenario() {
  local fixture_dir="$CUA_E2E_SCRATCH_ROOT/responsive-window-fixture"
  local long_title="Siren's Lament Dark Melodic Metalcore Instrumental Mix Cinematic Heavy Atmospheric Metal"
  local wide_path panels_closed_path panels_restored_path
  local narrow_path reopened_path short_path compact_path combined_path restored_path
  local short_panel_path

  echo "[cua-e2e] style-5/style-6/mini-5: responsive window geometry"
  mkdir -p "$fixture_dir"
  ffmpeg -hide_banner -loglevel error -y \
    -f lavfi -i sine=frequency=440:duration=120 \
    -c:a flac "$fixture_dir/$long_title.flac"
  export REPRISE_SMOKE_FIRST_RUN=skip
  start_scenario_app responsive-window "$fixture_dir" "" "$CUA_E2E_KEYBOARD_QUIT_DELAY_SECS"
  wait_for_label "$APP_PID" "$WINDOW_ID" "Title" responsive-ready >/dev/null
  cua_double_click_label \
    "$APP_PID" "$WINDOW_ID" "$long_title" responsive-play-long-title
  cua_press_key_window \
    "$APP_PID" "$WINDOW_ID" enter responsive-activate-long-title
  wait_for_label "$APP_PID" "$WINDOW_ID" "Pause (Space)" responsive-playing >/dev/null

  cua_resize_window "$APP_PID" "$WINDOW_ID" 1600 550 responsive-short
  short_path="$CUA_E2E_OUT_DIR/responsive-short-after-resize.json"
  assert_snapshot_fits_requested_size "$short_path" 1600 550 "short window"
  assert_snapshot_content_stays_inside_window "$short_path" "short window"
  assert_player_controls_are_exposed "$short_path"
  assert_snapshot_contains "$short_path" "Use Compact Mode"

  # The time labels are checked once the library is back at the same size: that
  # live probe is too slow to come before this click.
  click_toast_button_in_snapshot "$short_path" "Use Compact Mode" responsive-use-compact
  # Each mode is a window of its own, so follow the switch in both directions.
  WINDOW_ID=$(cua_wait_for_replacement_window "$APP_PID" "$WINDOW_ID")
  compact_path=$(wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Pause (Space)" responsive-compact)
  assert_compact_card_fits "$compact_path" 430 76
  assert_snapshot_fits_requested_size "$compact_path" 440 86 "compact window"
  assert_snapshot_absent "$compact_path" "Show search"
  # The helper's after snapshot fails, because the key closes this very window.
  cua_hotkey "$APP_PID" "$WINDOW_ID" responsive-restore-library ctrl m || true
  assert_action_landed "$CUA_E2E_OUT_DIR/responsive-restore-library-action.json"
  WINDOW_ID=$(cua_wait_for_replacement_window "$APP_PID" "$WINDOW_ID")
  short_path=$(wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Title" responsive-library-restored)
  assert_snapshot_fits_requested_size "$short_path" 1600 550 "restored short window"
  assert_full_player_controls_are_reachable "$short_path"

  cua_resize_window "$APP_PID" "$WINDOW_ID" 1600 760 responsive-wide-panels
  wide_path="$CUA_E2E_OUT_DIR/responsive-wide-panels-after-resize.json"
  assert_snapshot_contains "$wide_path" "Recently Played"
  cua_click_label \
    "$APP_PID" "$WINDOW_ID" "Toggle info panel" responsive-open-wide-panel
  wait_for_label "$APP_PID" "$WINDOW_ID" "Up Next" responsive-wide-panel-open >/dev/null

  cua_resize_window "$APP_PID" "$WINDOW_ID" 1200 760 responsive-side-panels-closed
  panels_closed_path=$(wait_for_label \
    "$APP_PID" "$WINDOW_ID" "The info panel was closed to fit the window" \
    responsive-side-panels-toast)
  assert_snapshot_contains "$panels_closed_path" "Recently Played"
  assert_snapshot_absent "$panels_closed_path" "Up Next"
  assert_snapshot_contains "$panels_closed_path" "Undo"

  click_toast_button_in_snapshot "$panels_closed_path" "Undo" responsive-undo-side-panels
  wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Recently Played" responsive-sidebar-restored >/dev/null
  panels_restored_path=$(wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Up Next" responsive-now-playing-restored)
  assert_snapshot_contains "$panels_restored_path" "Recently Played"
  cua_click_label \
    "$APP_PID" "$WINDOW_ID" "Toggle info panel" responsive-close-restored-panel
  # While the library is analysed the button carries the progress text as its
  # name, so wait until it is called by its own name again.
  wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Toggle sidebar" responsive-sidebar-toggle-ready >/dev/null
  cua_click_label "$APP_PID" "$WINDOW_ID" "Toggle sidebar" responsive-close-restored-sidebar
  # The sidebar slides out; until it is gone its rows lie left of the window.
  cua_wait_for_label_absent \
    "$APP_PID" "$WINDOW_ID" "Recently Played" responsive-sidebar-gone >/dev/null

  cua_resize_window "$APP_PID" "$WINDOW_ID" 720 760 responsive-narrow
  narrow_path="$CUA_E2E_OUT_DIR/responsive-narrow-after-resize.json"
  assert_snapshot_fits_requested_size "$narrow_path" 720 760 "narrow window"
  assert_snapshot_content_stays_inside_window "$narrow_path" "narrow window"
  assert_player_controls_are_exposed "$narrow_path"
  assert_snapshot_contains "$narrow_path" "Title"
  assert_snapshot_contains "$narrow_path" "Artist"
  assert_snapshot_absent "$narrow_path" "Album"
  assert_snapshot_contains "$narrow_path" "Show columns"

  # This used to click a hardcoded window point, on the theory that the
  # collapsed toast frames (every descendant reports the window origin) ruled
  # out the element-index route. Measured 2026-08-22: the point is still on
  # the button, the click is delivered, and it activates nothing — neither the
  # toast action nor the seek bar underneath (remaining time moved 1:51 -> 1:50,
  # i.e. plain playback). The element route was refused for an unrelated reason
  # back then (`snapshot_id_required`), so take it now that it is addressed.
  # The live time-label probe follows the click, as above.
  click_toast_button_in_snapshot "$narrow_path" "Show columns" responsive-show-columns
  reopened_path=$(wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Album" responsive-columns-reopened)
  assert_snapshot_contains "$reopened_path" "Title"
  assert_snapshot_contains "$reopened_path" "Artist"
  assert_snapshot_fits_requested_size "$reopened_path" 720 760 "narrow window"
  assert_full_player_controls_are_reachable "$reopened_path"
  # The toast has to be gone before the next resize, by its button or by expiry.
  cua_wait_for_label_absent \
    "$APP_PID" "$WINDOW_ID" "Show columns" responsive-columns-toast-dismissed >/dev/null

  cua_resize_window "$APP_PID" "$WINDOW_ID" 720 550 responsive-combined
  combined_path="$CUA_E2E_OUT_DIR/responsive-combined-after-resize.json"
  assert_snapshot_fits_requested_size "$combined_path" 720 550 "combined window"
  assert_full_player_controls_are_reachable "$combined_path"
  assert_player_controls_stay_inside_window "$combined_path" "combined window"
  assert_only_track_table_overflows "$combined_path" "combined window"

  cua_resize_window "$APP_PID" "$WINDOW_ID" 1200 760 responsive-restored
  restored_path="$CUA_E2E_OUT_DIR/responsive-restored-after-resize.json"
  assert_snapshot_fits_requested_size "$restored_path" 1200 760 "restored window"
  assert_full_player_controls_are_reachable "$restored_path"

  cua_click_label \
    "$APP_PID" "$WINDOW_ID" "Toggle info panel" responsive-open-panel
  wait_for_label "$APP_PID" "$WINDOW_ID" "Up Next" responsive-panel-open >/dev/null
  cua_resize_window "$APP_PID" "$WINDOW_ID" 1200 550 responsive-short-panel
  short_panel_path="$CUA_E2E_OUT_DIR/responsive-short-panel-after-resize.json"
  assert_snapshot_fits_requested_size "$short_panel_path" 1200 550 "short window with panel"
  assert_full_player_controls_are_reachable "$short_panel_path"
  assert_player_controls_stay_inside_window \
    "$short_panel_path" "short window with panel"

  finish_scenario responsive-window \
    "dev scan complete" \
    "first-run decision"
}
