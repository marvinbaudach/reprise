#!/usr/bin/env bash

# Clearing the filter hands a filter-born snapshot over to the whole library, by
# one of two paths that exclude each other per run — so each gets its own scenario:
#
#   * the last hit is playing            -> continuation bound in at once (PLAY-11)
#   * there are still hits ahead         -> snapshot rebound at once (PLAY-15)
#
# Each scenario asserts its own marker and the absence of the others, because
# "the right path ran" and "the other path did not" are different claims. The
# third marker, a handoff at the end of the title, must show up in neither.
PLAY_11_BOUND_MARKER="library filter cleared on an exhausted queue; bound in a random library continuation"
PLAY_15_REBOUND_MARKER="library filter cleared with titles ahead; rebound to the visible library snapshot"
PLAY_11_EXHAUSTED_MARKER="filtered queue exhausted after filter clear; continuing from random library snapshot"

# Waits for a log marker to show up, so the assertion that follows fails on a
# missing marker rather than on a race.
wait_for_app_log_marker() {
  local log_path=$1 marker=$2 attempts=${3:-80}

  for _ in $(seq 1 "$attempts"); do
    if rg --quiet --fixed-strings "$marker" "$log_path"; then
      return 0
    fi
    sleep 0.25
  done
  return 0
}

# Waits until the track table lists a title, or no longer does. The player bar
# shows a library title from the start, so only a cell of the table counts.
wait_for_table_title() {
  local expected=$1 title=$2 stem=$3 snapshot_path

  for attempt in $(seq 1 24); do
    if snapshot_path=$(cua_snapshot "$APP_PID" "$WINDOW_ID" "$stem-$attempt") \
      && jq -e --arg expected "$expected" --arg title "$title" '
        [(.structuredContent // .).elements[] | select(.role == "grid cell") | .label]
        | length > 0 and (any(.[]; . == $title) == ($expected == "present"))
      ' "$snapshot_path" >/dev/null; then
      return 0
    fi
    sleep 0.25
  done
  echo "track table never had the title '$title' $expected" >&2
  return 1
}

run_play_11_filter_clear_continuation_scenario() {
  local fixture_dir="$CUA_E2E_SCRATCH_ROOT/filter-clear-playback-fixture"
  local continued_path app_log

  echo "[cua-e2e] play-11: clearing the filter binds the continuation in at once"
  mkdir -p "$fixture_dir"
  for fixture in \
    "Filtered Needle|440|needle.flac" \
    "Library Alpha|550|alpha.flac" \
    "Library Beta|660|beta.flac"; do
    IFS='|' read -r title frequency filename <<<"$fixture"
    ffmpeg -hide_banner -loglevel error -y \
      -f lavfi -i "sine=frequency=$frequency:duration=12" \
      -metadata title="$title" -metadata artist="Reprise E2E" \
      -c:a flac "$fixture_dir/$filename"
  done

  start_scenario_app \
    play-11-filter-clear "$fixture_dir" "" 35
  wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Filtered Needle" play-11-library >/dev/null

  cua_click_label \
    "$APP_PID" "$WINDOW_ID" "Show search" play-11-search-open
  wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Search all fields" play-11-search-ready >/dev/null
  cua_type_text_label \
    "$APP_PID" "$WINDOW_ID" "Search all fields" "needle" play-11-search-type
  wait_for_table_title absent "Library Alpha" play-11-filtered

  # The one hit is also the last one, so the snapshot is exhausted from the
  # first frame — the state PLAY-11's immediate binding is about.
  # SEARCH-14: Enter closes the popover and keeps the query. With it open, the
  # first press of a double-click only dismisses it.
  cua_press_key_window "$APP_PID" "$WINDOW_ID" enter play-11-search-accept
  cua_double_click_row_title \
    "$APP_PID" "$WINDOW_ID" "Filtered Needle" play-11-start-filtered
  wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Pause (Space)" play-11-filtered-playing >/dev/null

  cua_press_key_window \
    "$APP_PID" "$WINDOW_ID" escape play-11-search-clear
  wait_for_table_title present "Library Alpha" play-11-unfiltered

  wait_for_app_log_marker "$APP_LOG" "$PLAY_11_BOUND_MARKER"
  assert_app_log_contains \
    "$APP_LOG" "$PLAY_11_BOUND_MARKER" "play-11-filter-clear"
  continued_path=$(wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Pause (Space)" play-11-random-playing)
  assert_snapshot_contains "$continued_path" "Library Alpha"
  assert_snapshot_contains "$continued_path" "Library Beta"

  app_log=$APP_LOG
  finish_scenario play-11-filter-clear \
    "dev scan complete" \
    "queue set from view" \
    "$PLAY_11_BOUND_MARKER"

  # The fixture is 12s and the smoke timer 35s, so the title really ran out
  # inside this run: the end-of-title handoff had every chance to fire and
  # must not have, because the queue it would have rebuilt was already there.
  assert_app_log_absent \
    "$app_log" "$PLAY_11_EXHAUSTED_MARKER" "play-11-filter-clear"
  assert_app_log_absent \
    "$app_log" "$PLAY_15_REBOUND_MARKER" "play-11-filter-clear"
}

run_play_11_late_filter_clear_scenario() {
  local fixture_dir="$CUA_E2E_SCRATCH_ROOT/filter-clear-late-fixture"
  local app_log

  echo "[cua-e2e] play-15: a filter cleared with hits ahead rebinds the queue at once"
  mkdir -p "$fixture_dir"
  # Track numbers fix the row order: without them all four tie, and the scan
  # order decides which needle comes first.
  for fixture in \
    "Needle One|440|needle-one.flac|1" \
    "Needle Two|470|needle-two.flac|2" \
    "Library Alpha|550|alpha.flac|3" \
    "Library Beta|660|beta.flac|4"; do
    IFS='|' read -r title frequency filename track_number <<<"$fixture"
    ffmpeg -hide_banner -loglevel error -y \
      -f lavfi -i "sine=frequency=$frequency:duration=6" \
      -metadata title="$title" -metadata artist="Reprise E2E" \
      -metadata track="$track_number" \
      -c:a flac "$fixture_dir/$filename"
  done

  start_scenario_app \
    play-11-late-filter-clear "$fixture_dir" "" 45
  wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Needle One" play-11-late-library >/dev/null

  cua_click_label \
    "$APP_PID" "$WINDOW_ID" "Show search" play-11-late-search-open
  wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Search all fields" play-11-late-search-ready >/dev/null
  cua_type_text_label \
    "$APP_PID" "$WINDOW_ID" "Search all fields" "needle" play-11-late-search-type
  wait_for_table_title absent "Library Alpha" play-11-late-filtered

  # Two hits, started at the first: the snapshot still has a future, so
  # clearing the filter now rebinds it to the unfiltered list.
  # SEARCH-14: Enter closes the popover and keeps the query. With it open, the
  # first press of a double-click only dismisses it.
  cua_press_key_window "$APP_PID" "$WINDOW_ID" enter play-11-late-search-accept
  cua_double_click_row_title \
    "$APP_PID" "$WINDOW_ID" "Needle One" play-11-late-start-filtered
  wait_for_label \
    "$APP_PID" "$WINDOW_ID" "Pause (Space)" play-11-late-playing >/dev/null

  cua_press_key_window \
    "$APP_PID" "$WINDOW_ID" escape play-11-late-search-clear
  wait_for_table_title present "Library Alpha" play-11-late-unfiltered

  wait_for_app_log_marker "$APP_LOG" "$PLAY_15_REBOUND_MARKER"
  assert_app_log_contains \
    "$APP_LOG" "$PLAY_15_REBOUND_MARKER" "play-11-late-filter-clear"
  # The second hit is followed by the next library title in the view's order.
  wait_for_app_log_marker "$APP_LOG" "file://$fixture_dir/alpha.flac" 120

  app_log=$APP_LOG
  finish_scenario play-11-late-filter-clear \
    "dev scan complete" \
    "queue set from view" \
    "$PLAY_15_REBOUND_MARKER" \
    "file://$fixture_dir/alpha.flac"

  # Nothing was exhausted when the filter went away, nor later.
  assert_app_log_absent \
    "$app_log" "$PLAY_11_BOUND_MARKER" "play-11-late-filter-clear"
  assert_app_log_absent \
    "$app_log" "$PLAY_11_EXHAUSTED_MARKER" "play-11-late-filter-clear"
}
