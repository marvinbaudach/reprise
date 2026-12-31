#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
manifest="$repo_root/scripts/cua-e2e/keyboard-surfaces.tsv"

# shellcheck source=lib.sh
source "$repo_root/scripts/cua-e2e/lib.sh"

SPACE_TOGGLE_REGRESSION_COUNT=6

assert_after_has_focus() {
  local stem=$1
  assert_unique_focus "$CUA_E2E_OUT_DIR/$stem-after.json"
}

# Returns the app to the state every scenario assumes: the canonical TrackList
# visible, no search filter, nothing popped up.
#
# The manifest drives ten scenarios against ONE app instance. Nothing used to
# reset between them, and it stayed invisible only because the runner died on
# the first red surface. Once it ran the whole list, one leaked search filter
# from `app-shell` cascaded: `tracks` searched a list filtered to zero rows,
# later scenarios then acted on a list filtered to zero rows.
#
# This must verify rather than hope. A reset that silently fails would make the
# next surface fail for a reason that has nothing to do with what it tests —
# exactly the confusion it exists to prevent.
reset_surface_baseline() {
  local pid=$1 window_id=$2 stem=$3 state_path

  # Escape closes a popover or dialog — including the search popover, which
  # since SEARCH-4a closes in one stage and keeps its query rather than
  # clearing it. The second press is a no-op when nothing is left open, and is
  # kept because a dialog can sit over a popover.
  cua_press_key_window "$pid" "$window_id" escape "$stem-reset-1" || return 1
  cua_press_key_window "$pid" "$window_id" escape "$stem-reset-2" || return 1

  # Escape does not undo navigation, and several scenarios end on a different
  # view — `issues-import` finishes inside Missing files. Use the documented
  # Back accelerator (help.rs lists <Alt>Left as "Back to previous view"),
  # but stop as soon as the canonical TrackList is present. Sending four blind
  # no-op Back events at the root needlessly exercises an unavailable command
  # and has wedged older accessibility drivers.
  #
  # An earlier version of this comment claimed the sidebar is absent from the
  # accessibility tree on that view and therefore cannot be tabbed to. That was
  # wrong — Music, Queue and My Stats are all present, at the same counts as in
  # the working sidebar scenario. The tab-based reset failed because the run's
  # window manager had died and no key was reaching the app at all, not because
  # of anything about this view. Alt+Left remains the better reset; the reason
  # given for it was not.
  if reset_surface_is_at_baseline "$pid" "$window_id" "$stem"; then
    return 0
  fi
  reset_surface_clear_filters "$pid" "$window_id" "$stem" 1 || true
  if reset_surface_is_at_baseline "$pid" "$window_id" "$stem"; then
    return 0
  fi
  local attempt
  for attempt in 1 2 3 4; do
    cua_hotkey "$pid" "$window_id" "$stem-reset-back-$attempt" alt left || return 1
    if reset_surface_is_at_baseline "$pid" "$window_id" "$stem"; then
      return 0
    fi
  done

  reset_surface_clear_filters "$pid" "$window_id" "$stem" 2 || true
  if reset_surface_is_at_baseline "$pid" "$window_id" "$stem"; then
    return 0
  fi

  echo "reset before '$stem' did not restore the TrackList baseline; the previous" >&2
  echo "surface left state behind that this scenario cannot run against; evidence: $CUA_E2E_OUT_DIR/$stem-reset-state.json" >&2
  echo "[cua-keyboard] reset before '$stem' failed; evidence: $CUA_E2E_OUT_DIR/$stem-reset-state.json"
  return 1
}

reset_surface_clear_filters() {
  local pid=$1 window_id=$2 stem=$3 pass=$4 state_path

  state_path=$(cua_snapshot "$pid" "$window_id" "$stem-reset-filters-$pass") || return 1
  if ! snapshot_exposes_label "$state_path" "Clear all ×"; then
    return 0
  fi

  # Escape keeps the query by design since SEARCH-4a, while Alt+Left is a
  # navigation action. The visible Clear all control drops search and filter
  # chips together, so reach it by keyboard and activate it with Enter.
  cua_focus_label_via_tab \
    "$pid" "$window_id" "Clear all ×" "$stem-reset-clear-focus-$pass" >/dev/null \
    || return 1
  cua_press_key_focused \
    "$pid" "$window_id" enter "$stem-reset-clear-activate-$pass" || return 1
  cua_wait_for_label_absent \
    "$pid" "$window_id" "Clear all ×" "$stem-reset-clear-absent-$pass" >/dev/null
}

reset_surface_is_at_baseline() {
  local pid=$1 window_id=$2 stem=$3 state_path
  # The canonical TrackList has no inner mode switch to normalize. Its column
  # header is the unambiguous baseline after Back has restored the root place.
  state_path=$(cua_snapshot "$pid" "$window_id" "$stem-reset-state") || return 1
  assert_snapshot_contains "$state_path" "Title" 2>/dev/null \
    && assert_snapshot_contains "$state_path" "sine_01" 2>/dev/null
}

keyboard_app_shell() {
  local pid=$1 window_id=$2 search_result_path
  cua_hotkey "$pid" "$window_id" acc-shell-search ctrl f
  cua_type_text_window "$pid" "$window_id" nomatch acc-shell-search-type
  search_result_path=$(cua_wait_for_label \
    "$pid" "$window_id" "No results" acc-shell-search-results)
  assert_snapshot_contains "$search_result_path" "No results"
  cua_press_key_window "$pid" "$window_id" escape acc-shell-search-clear
  cua_wait_for_label_absent \
    "$pid" "$window_id" "No results" acc-shell-search-cleared >/dev/null
  cua_press_key_window "$pid" "$window_id" escape acc-shell-escape
  assert_after_has_focus acc-shell-escape
  assert_focus_evidence_not \
    "$CUA_E2E_OUT_DIR/acc-shell-escape-after.json" \
    GtkText
}

keyboard_sidebar() {
  local pid=$1 window_id=$2 focus_path
  focus_path=$(cua_focus_label_via_tab \
    "$pid" "$window_id" "Music" acc-sidebar-focus)
  assert_focus_evidence_label "$focus_path" "Music"
  cua_press_key_window "$pid" "$window_id" down acc-sidebar-roving
  assert_after_has_focus acc-sidebar-roving
  assert_focus_evidence_label \
    "$CUA_E2E_OUT_DIR/acc-sidebar-roving-after.json" \
    "Queue"
}

keyboard_tracks_playlist_queue() {
  local pid=$1 window_id=$2 focus_path state_path
  focus_path=$(cua_focus_label_via_tab \
    "$pid" "$window_id" sine_01 acc-tracks-focus)
  assert_focus_evidence_label "$focus_path" sine_01
  cua_press_key_window "$pid" "$window_id" enter acc-tracks-enter
  assert_after_has_focus acc-tracks-enter
  cua_wait_for_label "$pid" "$window_id" "Pause (Space)" acc-tracks-playing >/dev/null
  cua_press_key_window "$pid" "$window_id" space acc-tracks-space-pause
  state_path=$(cua_wait_for_label \
    "$pid" "$window_id" "Play (Space)" acc-tracks-paused)
  assert_snapshot_contains "$state_path" "Play (Space)"
  assert_focus_evidence_label \
    "$CUA_E2E_OUT_DIR/acc-tracks-space-pause-after.json" \
    sine_01
  cua_press_key_window "$pid" "$window_id" space acc-tracks-space-resume
  cua_wait_for_label "$pid" "$window_id" "Pause (Space)" acc-tracks-resumed >/dev/null
  cua_hotkey "$pid" "$window_id" acc-tracks-context shift f10
  assert_after_has_focus acc-tracks-context
  cua_press_key_focused "$pid" "$window_id" escape acc-tracks-context-close
  assert_after_has_focus acc-tracks-context-close
}

keyboard_player_now_playing() {
  local pid=$1 window_id=$2 focus_path state_path attempt expected stem
  # This scenario waits for "Pause (Space)", which only exists while something
  # plays — nothing here started playback, so it depended on a previous surface
  # having left a track running. Establish the precondition instead: focus a
  # track and activate it.
  focus_path=$(cua_focus_label_via_tab \
    "$pid" "$window_id" sine_01 acc-player-precondition)
  assert_focus_evidence_label "$focus_path" sine_01
  cua_press_key_window "$pid" "$window_id" enter acc-player-precondition-play
  cua_wait_for_label "$pid" "$window_id" "Pause (Space)" acc-player-playing >/dev/null

  focus_path=$(cua_focus_label_via_tab \
    "$pid" "$window_id" "Pause (Space)" acc-player-focus)
  assert_focus_evidence_label "$focus_path" "Pause (Space)"
  cua_press_key_window "$pid" "$window_id" space acc-player-toggle
  state_path=$(cua_wait_for_label \
    "$pid" "$window_id" "Play (Space)" acc-player-paused)
  assert_snapshot_contains "$state_path" "Play (Space)"
  assert_after_has_focus acc-player-toggle

  focus_path=$(cua_focus_label_via_tab \
    "$pid" "$window_id" "Toggle sidebar" acc-player-sidebar-toggle-focus)
  assert_focus_evidence_label "$focus_path" "Toggle sidebar"
  for ((attempt = 1; attempt <= SPACE_TOGGLE_REGRESSION_COUNT; attempt++)); do
    if ((attempt % 2 == 1)); then
      expected="Pause (Space)"
    else
      expected="Play (Space)"
    fi
    stem="acc-player-sidebar-space-$attempt"
    cua_press_key_window "$pid" "$window_id" space "$stem"
    state_path=$(cua_wait_for_label \
      "$pid" "$window_id" "$expected" "$stem-state")
    assert_snapshot_contains "$state_path" "$expected"
    assert_snapshot_contains "$state_path" "Music"
    assert_focus_evidence_label "$state_path" "Toggle sidebar"
  done

  cua_hotkey "$pid" "$window_id" acc-player-now-playing ctrl l
  assert_after_has_focus acc-player-now-playing
}

keyboard_issues_import() {
  local pid=$1 window_id=$2 collection_path focus_path
  collection_path=$(cua_focus_label_via_tab \
    "$pid" "$window_id" "Music" acc-issues-main-collection)
  assert_focus_evidence_label "$collection_path" "Music"
  focus_path=$(cua_focus_label_via_key \
    "$pid" "$window_id" "Missing Files" down acc-issues-focus)
  assert_focus_evidence_label "$focus_path" "Missing Files"
  cua_press_key_window "$pid" "$window_id" enter acc-issues-open
  assert_after_has_focus acc-issues-open
}

keyboard_device_sync() {
  local pid=$1 window_id=$2 focus_path
  # DOC-8a: the main menu has no device item, the sidebar card is the way in.
  focus_path=$(cua_focus_label_via_tab \
    "$pid" "$window_id" "Simulated MTP Phone" acc-device-focus)
  assert_focus_evidence_label "$focus_path" "Simulated MTP Phone"
  cua_press_key_window "$pid" "$window_id" enter acc-device-open
  cua_wait_for_label \
    "$pid" "$window_id" "Music transfer profile" acc-device-page >/dev/null
  assert_after_has_focus acc-device-open
  # BROWSE-4a: the device page is not in Back history, a sidebar entry leaves it.
  # Tab enters the sidebar at the card that had the focus last, so go up from there.
  cua_focus_label_via_tab \
    "$pid" "$window_id" "Simulated MTP Phone" acc-device-card >/dev/null
  cua_hotkey "$pid" "$window_id" acc-device-places shift tab
  cua_focus_label_via_key "$pid" "$window_id" "Music" up acc-device-leave >/dev/null
  cua_press_key_window "$pid" "$window_id" enter acc-device-close
  cua_wait_for_label "$pid" "$window_id" Title acc-device-closed >/dev/null
  assert_after_has_focus acc-device-close
}

keyboard_preferences() {
  local pid=$1 window_id=$2
  cua_hotkey_focused "$pid" "$window_id" acc-preferences-open ctrl comma
  assert_snapshot_contains "$CUA_E2E_OUT_DIR/acc-preferences-open-after.json" Preferences
  assert_after_has_focus acc-preferences-open
  cua_press_key_focused "$pid" "$window_id" tab acc-preferences-tab
  assert_snapshot_contains "$CUA_E2E_OUT_DIR/acc-preferences-tab-after.json" Preferences
  assert_after_has_focus acc-preferences-tab
  cua_hotkey_focused "$pid" "$window_id" acc-preferences-close ctrl w
  cua_wait_for_label "$pid" "$window_id" Title acc-preferences-closed >/dev/null
  assert_after_has_focus acc-preferences-close
}

keyboard_modals() {
  local pid=$1 window_id=$2
  cua_hotkey "$pid" "$window_id" acc-help-open ctrl shift /
  assert_snapshot_contains "$CUA_E2E_OUT_DIR/acc-help-open-after.json" Help
  assert_after_has_focus acc-help-open
  cua_hotkey_focused "$pid" "$window_id" acc-help-close ctrl w
  assert_after_has_focus acc-help-close
}

keyboard_stats() {
  local pid=$1 window_id=$2 collection_path focus_path
  collection_path=$(cua_focus_label_via_tab \
    "$pid" "$window_id" "Music" acc-stats-main-collection)
  assert_focus_evidence_label "$collection_path" Music
  focus_path=$(cua_focus_label_via_key \
    "$pid" "$window_id" "My Stats" down acc-stats-focus)
  assert_focus_evidence_label "$focus_path" "My Stats"
  cua_press_key_window "$pid" "$window_id" enter acc-stats-open
  assert_after_has_focus acc-stats-open
  cua_hotkey "$pid" "$window_id" acc-stats-return alt left
  assert_snapshot_contains "$CUA_E2E_OUT_DIR/acc-stats-return-after.json" Title
  assert_after_has_focus acc-stats-return
}

keyboard_compact_minimal() {
  local pid=$1 window_id=$2 compact_id library_id closed_path
  cua_resize_window "$pid" "$window_id" 700 650 acc-narrow-window
  cua_hotkey "$pid" "$window_id" acc-compact-open ctrl m
  assert_after_has_focus acc-compact-open
  assert_snapshot_absent "$CUA_E2E_OUT_DIR/acc-compact-open-after.json" "Show search"
  compact_id=$(cua_wait_for_replacement_window "$pid" "$window_id")
  # The helper's after snapshot fails, because the key closes this very window.
  cua_hotkey "$pid" "$compact_id" acc-compact-close ctrl m || true
  assert_action_landed "$CUA_E2E_OUT_DIR/acc-compact-close-action.json"
  library_id=$(cua_wait_for_replacement_window "$pid" "$compact_id")
  closed_path=$(cua_wait_for_label "$pid" "$library_id" Title acc-compact-closed)
  assert_unique_focus "$closed_path"
  cua_resize_window "$pid" "$library_id" 1200 760 acc-wide-window
  assert_unique_focus "$CUA_E2E_OUT_DIR/acc-wide-window-after-resize.json"
}

check_manifest() {
  local surface scenario claimed_groups
  local count=0
  declare -A seen=()

  check_keyboard_group

  while IFS=$'\t' read -r surface scenario; do
    [[ -z "$surface" || "$surface" == \#* ]] && continue
    if [[ -z "$scenario" ]] || ! declare -F "$scenario" >/dev/null; then
      echo "keyboard manifest scenario is missing: $surface -> $scenario" >&2
      return 1
    fi
    if [[ -n "${seen[$surface]:-}" ]]; then
      echo "keyboard manifest contains duplicate surface: $surface" >&2
      return 1
    fi
    claimed_groups=0
    if CUA_E2E_KEYBOARD_GROUP=primary surface_in_group "$surface"; then
      claimed_groups=$((claimed_groups + 1))
    fi
    if CUA_E2E_KEYBOARD_GROUP=secondary surface_in_group "$surface"; then
      claimed_groups=$((claimed_groups + 1))
    fi
    if ((claimed_groups != 1)); then
      echo "keyboard manifest surface must belong to exactly one group: $surface" >&2
      return 1
    fi
    seen[$surface]=1
    count=$((count + 1))
  done <"$manifest"

  if ((count == 0)); then
    echo "keyboard manifest is empty" >&2
    return 1
  fi
}

check_keyboard_group() {
  case "${CUA_E2E_KEYBOARD_GROUP:-all}" in
    all | primary | secondary)
      ;;
    *)
      echo "unknown keyboard surface group: $CUA_E2E_KEYBOARD_GROUP" >&2
      return 1
      ;;
  esac
}

surface_in_group() {
  local surface=$1
  case "${CUA_E2E_KEYBOARD_GROUP:-all}" in
    all)
      return 0
      ;;
    primary)
      [[ "$surface" == app-shell || "$surface" == sidebar \
        || "$surface" == tracks-playlist-queue || "$surface" == issues-import \
        || "$surface" == player-now-playing ]]
      ;;
    secondary)
      [[ "$surface" == device-sync || "$surface" == preferences \
        || "$surface" == modals || "$surface" == stats \
        || "$surface" == compact-minimal ]]
      ;;
    *) return 1 ;;
  esac
}

run_manifest() {
  local pid=$1 window_id=$2 surface scenario scenario_status

  check_manifest
  echo "[cua-keyboard] acc-1-keyboard-only-surface-sweep"
  echo "[cua-keyboard] acc-3-tab-order-and-roving-collections"
  echo "[cua-keyboard] acc-4a-space-routes-global-and-local-controls"
  echo "[cua-keyboard] acc-5-transients-and-navigation-restore-focus"
  echo "[cua-keyboard] acc-8-direct-manipulation-has-keyboard-equivalence"
  # Run every surface and report one balance sheet, rather than dying on the
  # first red one. Stopping early cannot establish how many of the remaining
  # surfaces pass, and it hid genuine failures for a long time: while the
  # app-shell Escape defect stood, `sidebar` onwards had never run once, so
  # "one failure" read as the whole story when it was the first of an unknown
  # number. Counting an un-run surface as failed hid the same thing one level
  # down: on 2026-08-12, `failed: 4` meant four surfaces were never tested, not
  # four defects. Same rule the Rust display runner follows (see RELEASING.md).
  local -a failed=()
  local -a not_exercised=()
  local passed=0
  local selected=0
  while IFS=$'\t' read -r surface scenario; do
    [[ -z "$surface" || "$surface" == \#* ]] && continue
    surface_in_group "$surface" || continue
    selected=$((selected + 1))
    echo "[cua-keyboard] $surface"
    if ! reset_surface_baseline "$pid" "$window_id" "$surface"; then
      echo "[cua-keyboard] $surface: reset failed, surface not exercised" >&2
      not_exercised+=("$surface")
      continue
    fi
    # Not `if "$scenario"`: a condition switches errexit off inside the function,
    # and then only its last command decides.
    set +e; (set -e; "$scenario" "$pid" "$window_id")
    scenario_status=$?; set -e
    if ((scenario_status == 0)); then
      passed=$((passed + 1))
    else
      failed+=("$surface")
    fi
  done <"$manifest"

  echo "[cua-keyboard] surfaces passed: $passed, failed: ${#failed[@]}, not exercised: ${#not_exercised[@]}"
  if ((selected == 0)); then
    echo "[cua-keyboard] no keyboard surfaces were selected" >&2
    return 1
  fi
  if ((${#failed[@]} > 0)); then
    printf '[cua-keyboard] FAILED surface: %s\n' "${failed[@]}" >&2
  fi
  if ((${#not_exercised[@]} > 0)); then
    printf '[cua-keyboard] NOT EXERCISED surface: %s\n' "${not_exercised[@]}" >&2
  fi
  # A harness that cannot reach a surface is a red run; it is not a verdict
  # about the app, so failed and not-exercised outcomes remain distinct.
  if ((${#failed[@]} > 0 || ${#not_exercised[@]} > 0)); then
    return 1
  fi
}

case "${1:-}" in
  --check-manifest)
    check_manifest
    ;;
  --run)
    if (($# != 3)); then
      echo "usage: $0 --run PID WINDOW_ID" >&2
      exit 2
    fi
    run_manifest "$2" "$3"
    ;;
  *)
    echo "usage: $0 --check-manifest | --run PID WINDOW_ID" >&2
    exit 2
    ;;
esac
