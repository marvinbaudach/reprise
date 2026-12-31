#!/usr/bin/env bash
set -euo pipefail

# This suite builds its fixtures with jq, and it runs in the merge gate — and
# so on every `git push` through the pre-push hook. Without this the first jq
# call dies a hundred lines in as "jq: command not found", exit 127, with
# nothing naming the tool that is actually missing.
if ! command -v jq >/dev/null; then
  echo "cua-e2e self-tests need jq (they build their snapshot fixtures with it)" >&2
  exit 1
fi

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)

runner="$repo_root/scripts/cua-e2e/run.sh"
if [[ ! -x "$runner" ]]; then
  echo "$runner must exist and be executable" >&2
  exit 1
fi
session_library="$repo_root/scripts/cua-common/session.sh"
if [[ ! -f "$session_library" ]]; then
  echo "$session_library must exist" >&2
  exit 1
fi
for pattern in \
  'cua_common_start_display' \
  'cua_common_stop_display' \
  'cua_common_start_driver' \
  'cua_common_stop_driver' \
  'XDG_DATA_HOME=' \
  'XDG_CACHE_HOME=' \
  'XDG_STATE_HOME="$root_profile/state"' \
  'GDK_BACKEND=x11' \
  'WAYLAND_DISPLAY=' \
  'REPRISE_AUDIO_SINK=fakesink'
do
  if ! rg --quiet --fixed-strings "$pattern" "$session_library"; then
    echo "$session_library must contain reusable isolation contract: $pattern" >&2
    exit 1
  fi
done
if ! rg --quiet --fixed-strings \
  'source "$repo_root/scripts/cua-common/session.sh"' "$runner"; then
  echo "$runner must use the shared isolated CUA session" >&2
  exit 1
fi
if (( $(wc -l <"$runner") >= 800 )); then
  echo "$runner must remain below the 800-line code-file limit" >&2
  exit 1
fi
sort_scenario="$repo_root/scripts/cua-e2e/track_sort.sh"
tag_autocomplete_scenario="$repo_root/scripts/cua-e2e/tag_autocomplete.sh"
responsive_window_scenario="$repo_root/scripts/cua-e2e/responsive_window.sh"
library_doctor_scenario="$repo_root/scripts/cua-e2e/library_doctor.sh"
selection_anchor_scenario="$repo_root/scripts/cua-e2e/selection_anchor.sh"
helper_library="$repo_root/scripts/cua-e2e/lib.sh"
if [[ ! -f "$sort_scenario" ]]; then
  echo "$sort_scenario must exist" >&2
  exit 1
fi
for pattern in \
  'run_track_sort_playing_marker_scenario' \
  'TRACK_SORT_TOGGLE_COUNT=24' \
  'cua_click_window_point' \
  'assert_snapshot_contains "$ascending_path" "Playing Sentinel"' \
  'assert_snapshot_contains "$descending_path" "Sort Track 24"'
do
  if ! rg --quiet --fixed-strings "$pattern" "$sort_scenario"; then
    echo "$sort_scenario must contain sort-regression contract: $pattern" >&2
    exit 1
  fi
done
if [[ ! -f "$responsive_window_scenario" ]]; then
  echo "$responsive_window_scenario must exist" >&2
  exit 1
fi
for pattern in \
  'run_responsive_window_scenario' \
  '720 760 responsive-narrow' \
  '1600 550 responsive-short' \
  '440 86 "compact window"' \
  '720 550 responsive-combined' \
  'assert_full_player_controls_are_reachable' \
  'assert_only_track_table_overflows' \
  'responsive-play-long-title' \
  'The info panel was closed to fit the window' \
  'responsive-undo-side-panels' \
  'Show columns' \
  'Use Compact Mode' \
  'responsive-short-panel' \
  'responsive-restore-library ctrl m'
do
  if ! rg --quiet --fixed-strings "$pattern" "$responsive_window_scenario"; then
    echo "$responsive_window_scenario must contain responsive geometry contract: $pattern" >&2
    exit 1
  fi
done
if [[ ! -f "$tag_autocomplete_scenario" ]]; then
  echo "$tag_autocomplete_scenario must exist" >&2
  exit 1
fi
for scenario_file in "$library_doctor_scenario" "$selection_anchor_scenario"; do
  if [[ ! -f "$scenario_file" ]]; then
    echo "$scenario_file must exist" >&2
    exit 1
  fi
done
for scenario_source in \
  'source "$repo_root/scripts/cua-e2e/library_doctor.sh"' \
  'source "$repo_root/scripts/cua-e2e/selection_anchor.sh"'; do
  if ! rg --quiet --fixed-strings "$scenario_source" "$runner"; then
    echo "$runner must load focused scenario module: $scenario_source" >&2
    exit 1
  fi
done
runner_contract_files=(
  "$runner"
  "$session_library"
  "$library_doctor_scenario"
  "$selection_anchor_scenario"
)
for pattern in \
  'run_tag_autocomplete_surface_scenario' \
  'Cogitations' \
  'Cognitive Dissonance' \
  'Radio Cognac' \
  'cua_hotkey_focused' \
  'backspace tag-autocomplete-clear' \
  'cua_type_text_window' \
  'tag-autocomplete-open-display.png' \
  'import -window root'
do
  if ! rg --quiet --fixed-strings "$pattern" "$tag_autocomplete_scenario"; then
    echo "$tag_autocomplete_scenario must contain autocomplete rendering contract: $pattern" >&2
    exit 1
  fi
done
window_point_helper=$(sed -n '/^cua_click_window_point() {/,/^}/p' "$helper_library")
if ! rg --quiet --fixed-strings 'delivery_mode: "foreground"' \
  <<<"$window_point_helper"; then
  echo "window-point clicks must use foreground delivery for non-actionable headers" >&2
  exit 1
fi
scrobbling_runner="$repo_root/scripts/cua-e2e/scrobbling.sh"
if [[ ! -f "$scrobbling_runner" ]]; then
  echo "$scrobbling_runner must exist" >&2
  exit 1
fi
for pattern in \
  'source "\$repo_root/scripts/cua-e2e/scrobbling.sh"' \
  'dbus-run-session' \
  '-u GNOME_KEYRING_CONTROL' \
  '-u GNOME_KEYRING_PID' \
  'XDG_DATA_HOME=' \
  'XDG_CACHE_HOME=' \
  'GDK_BACKEND=x11' \
  'WAYLAND_DISPLAY=' \
  'GTK_A11Y=atspi' \
  'NO_AT_BRIDGE=0' \
  'REPRISE_AUDIO_SINK=fakesink' \
  'Xvfb did not allocate a private display' \
  'first-run wizard presented' \
  'first-run setup completed' \
  'dev scan complete' \
  'smoke-quit timer fired' \
  'run-manifest.txt' \
  'run_fresh_install_scenario' \
  'run_populated_library_scenario' \
  'run_android_sync_page_scenario' \
  'run_private_scenario_group' \
  'CUA_E2E_PRIVATE_GROUP=' \
  'for scenario_group in' \
  'dbus-run-session ffmpeg gdbus gnome-keyring-daemon import jq python3 rg sqlite3 timeout wmctrl' \
  'CUA_DRIVER_SOCKET=' \
  'CUA_DRIVER_RS_UPDATE_CHECK=0' \
  'CUA_E2E_DRIVER_TIMEOUT_SECS=' \
  'CUA_E2E_KEYBOARD_GROUP=primary' \
  'CUA_E2E_KEYBOARD_GROUP=secondary' \
  '"\$CUA_DRIVER_BIN" serve --no-overlay' \
  'cua_driver status' \
  'cua_driver list_windows' \
  'sine=frequency=440:duration=120' \
  'CUA_E2E_KEYBOARD_QUIT_DELAY_SECS=.*150' \
  'restart_private_cua_daemon' \
  'wmctrl' \
  'REPRISE_SMOKE_TAG_EDIT=' \
  'REPRISE_SMOKE_DEVICE_ROOT=' \
  'REPRISE_SMOKE_DEVICE_PLAYLIST=' \
  'REPRISE_SMOKE_FOCUS_STATE=' \
  'CUA_E2E_APP_PID=""' \
  'run_tag_1_no_jump_after_save_scenario' \
  'run_tag_3_multi_dialog_structure_scenario' \
  'run_tag_autocomplete_surface_scenario' \
  'run_library_doctor_scenario' \
  'run_android_sync_page_scenario' \
  'run_song_visuals_scenario' \
  'run_scrobbling_scenario' \
  'run_responsive_window_scenario' \
  'Audio-reactive song visual' \
  'song-visuals-visual-focus' \
  '"Play \(Space\)"' \
  'song-visuals-space-paused' \
  'cua_activate_main_menu_item' \
  'Enable Library Doctor' \
  'safe_change_count' \
  'browse-3-sidebar-escapes-doctor' \
  'Revert Last Cleanup'
do
  if ! rg --quiet -- "$pattern" "${runner_contract_files[@]}"; then
    echo "CUA runner/session must contain isolation/coverage pattern: $pattern" >&2
    exit 1
  fi
done
for android_sync_contract in \
  '"Simulated MTP Phone"' \
  '"Music transfer profile"' \
  '"Recently Added"' \
  '"Playlist changes"' \
  '"On this device"' \
  '"Never synchronized"' \
  '"1 unique track · 2.4 MiB on device"' \
  '"Sync now"' \
  '"Device files"' \
  '"Entire library"'; do
  if ! rg --quiet --fixed-strings "$android_sync_contract" "$runner"; then
    echo "$runner must cover the Android sync full-page contract: $android_sync_contract" >&2
    exit 1
  fi
done
for obsolete_visual_mode in '"Grid"' '"Bars"' '"Flow"' '"Pulse"'; do
  if rg --quiet --fixed-strings "$obsolete_visual_mode" "$runner"; then
    echo "$runner must not require the removed visual mode selector: $obsolete_visual_mode" >&2
    exit 1
  fi
done
for obsolete_song_visuals_contract in \
  '"Rings"' \
  '"F11 Fullscreen · color follows the cover accent"' \
  '"Song analysis"'; do
  if rg --quiet --fixed-strings "$obsolete_song_visuals_contract" "$runner"; then
    echo "$runner must not retain removed Song Visuals contract: $obsolete_song_visuals_contract" >&2
    exit 1
  fi
done
for pattern in \
  'start_scrobbling_keyring' \
  'start_scrobbling_api' \
  'REPRISE_SMOKE_LISTENBRAINZ_API_ROOT=' \
  'ListenBrainz connected after restart' \
  'Reprise Smoke Track' \
  'ListenBrainz disconnected after restart'; do
  if ! rg --quiet --fixed-strings "$pattern" "$scrobbling_runner"; then
    echo "$scrobbling_runner must cover the ListenBrainz lifecycle: $pattern" >&2
    exit 1
  fi
done
python3 "$repo_root/scripts/cua-e2e/scrobbling_api.py" --self-test
if rg --quiet 'cua_click_label .*"Main menu"' "$runner"; then
  echo "$runner must open the main menu through its F10 keyboard contract" >&2
  exit 1
fi
if ! rg --quiet 'cua_hotkey "\$pid" "\$window_id" "\$stem-f10" f10' "$runner"; then
  echo "$runner must deliver F10 through the proven foreground key transport" >&2
  exit 1
fi
if ! rg --quiet 'cua_focus_label_via_key .*"\$label" down "\$stem-focus"' "$runner"; then
  echo "$runner must discover detached main-menu popups through GTK focus evidence" >&2
  exit 1
fi
if ! rg --quiet 'CUA_E2E_FOCUS_STATE="\$focus_state"' "$runner"; then
  echo "$runner must expose each scenario focus probe to CUA snapshots" >&2
  exit 1
fi
if rg --quiet 'wait_for_label .*"Library Doctor" .*menu' "$runner"; then
  echo "$runner must not expect detached popup labels in the main-window snapshot" >&2
  exit 1
fi
if ! rg --quiet --fixed-strings \
  'safe_change_count=$((fixture_count * 3))' "$library_doctor_scenario"; then
  echo "$library_doctor_scenario must derive the safe-review label from its fixture" >&2
  exit 1
fi
if ! rg --quiet --fixed-strings \
  '"$APP_PID" "$WINDOW_ID" 110 115 browse-3-sidebar-escapes-doctor' \
  "$library_doctor_scenario"; then
  echo "$library_doctor_scenario must use window-local screenshot coordinates for the Music row" >&2
  exit 1
fi
if rg --quiet --fixed-strings '"Review Safe Fixes"' "$library_doctor_scenario"; then
  echo "$library_doctor_scenario must not wait for the obsolete static review label" >&2
  exit 1
fi
if rg --quiet --fixed-strings \
  'assert_snapshot_contains "$reverted_path" "Library Doctor"' \
  "$library_doctor_scenario"; then
  echo "$library_doctor_scenario must verify the completed revert result" >&2
  exit 1
fi
if ! rg --quiet --fixed-strings \
  '"$APP_PID" "$WINDOW_ID" "Tags reverted · $fixture_count tracks" doctor-reverted' \
  "$library_doctor_scenario"; then
  echo "$library_doctor_scenario must wait for the completed revert result" >&2
  exit 1
fi
if rg --quiet --fixed-strings \
  'cua_click_label "$APP_PID" "$WINDOW_ID" "Plugins" doctor-plugins-page' \
  "$library_doctor_scenario"; then
  echo "$library_doctor_scenario must not pixel-click the geometry-less Plugins label" >&2
  exit 1
fi
for pattern in \
  'cua_focus_label_via_key "$APP_PID" "$WINDOW_ID" "Plugins" down doctor-plugins-focus' \
  'cua_press_key_window "$APP_PID" "$WINDOW_ID" enter doctor-plugins-enter'; do
  if ! rg --quiet --fixed-strings "$pattern" "$library_doctor_scenario"; then
    echo "$library_doctor_scenario must activate Plugins through GTK focus: $pattern" >&2
    exit 1
  fi
done
doctor_scenario=$(sed -n \
  '/^run_library_doctor_scenario() {/,/^}/p' "$library_doctor_scenario")
for pattern in \
  'doctor-plugin-no-toggle' \
  'doctor-tool-close' \
  'doctor-tool-entry' \
  'doctor-revert-available'; do
  if ! rg --quiet --fixed-strings "$pattern" <<<"$doctor_scenario"; then
    echo "the always-available Library Doctor path must reopen its tool page: $pattern" >&2
    exit 1
  fi
done
line_for_doctor_step() {
  rg --line-number --max-count 1 --fixed-strings "$1" <<<"$doctor_scenario" \
    | sed 's/:.*//'
}
no_toggle_line=$(line_for_doctor_step doctor-plugin-no-toggle)
close_line=$(line_for_doctor_step doctor-tool-close)
entry_line=$(line_for_doctor_step doctor-tool-entry)
revert_line=$(line_for_doctor_step doctor-revert-available)
if ! ((no_toggle_line < close_line && close_line < entry_line && entry_line < revert_line)); then
  echo "the Library Doctor path must verify no toggle, close, reopen, then expose Revert" >&2
  exit 1
fi
for scenario_case in \
  'fresh-install)' \
  'tag-1-no-jump-after-save)' \
  'tag-3-multi-dialog-structure)'; do
  if ! rg --quiet --fixed-strings "$scenario_case" "$runner"; then
    echo "$runner must support isolated scenario: $scenario_case" >&2
    exit 1
  fi
done
if ! rg --quiet --fixed-strings 'library-doctor)' "$runner"; then
  echo "$runner must support isolated scenario: library-doctor)" >&2
  exit 1
fi
if ! rg --quiet --fixed-strings 'song-visuals)' "$runner"; then
  echo "$runner must support isolated scenario: song-visuals)" >&2
  exit 1
fi
if ! rg --quiet --fixed-strings 'track-sort-playing-marker)' "$runner"; then
  echo "$runner must support isolated scenario: track-sort-playing-marker)" >&2
  exit 1
fi
if ! rg --quiet --fixed-strings 'scrobbling)' "$runner"; then
  echo "$runner must support isolated scenario: scrobbling)" >&2
  exit 1
fi
if ! rg --quiet --fixed-strings 'cargo build --locked -p reprise-gnome' "$runner"; then
  echo "$runner must rebuild Reprise from the commit recorded in its manifest" >&2
  exit 1
fi

keyboard_runner="$repo_root/scripts/cua-e2e/keyboard.sh"
keyboard_manifest="$repo_root/scripts/cua-e2e/keyboard-surfaces.tsv"
if [[ ! -x "$keyboard_runner" ]]; then
  echo "$keyboard_runner must exist and be executable" >&2
  exit 1
fi
if [[ ! -f "$keyboard_manifest" ]]; then
  echo "$keyboard_manifest must exist" >&2
  exit 1
fi

expected_surfaces=(
  app-shell
  sidebar
  tracks-playlist-queue
  issues-import
  player-now-playing
  device-sync
  preferences
  modals
  stats
  compact-minimal
)
mapfile -t actual_surfaces < <(awk -F '\t' '!/^#/ && NF {print $1}' "$keyboard_manifest")
if [[ "${actual_surfaces[*]}" != "${expected_surfaces[*]}" ]]; then
  echo "keyboard manifest must cover every GUI surface exactly once" >&2
  printf 'expected: %s\nactual:   %s\n' \
    "${expected_surfaces[*]}" "${actual_surfaces[*]}" >&2
  exit 1
fi
"$keyboard_runner" --check-manifest
if CUA_E2E_KEYBOARD_GROUP=unknown "$keyboard_runner" --check-manifest 2>/dev/null; then
  echo "$keyboard_runner must reject unknown keyboard surface groups" >&2
  exit 1
fi
for pattern in \
  'acc-1-keyboard-only-surface-sweep' \
  'acc-3-tab-order-and-roving-collections' \
  'acc-4a-space-routes-global-and-local-controls' \
  'acc-5-transients-and-navigation-restore-focus' \
  'acc-8-direct-manipulation-has-keyboard-equivalence' \
  'cua_hotkey' \
  'cua_hotkey_focused' \
  'cua_focus_label_via_tab' \
  'cua_focus_label_via_key' \
  'cua_resize_window' \
  'reset_surface_is_at_baseline' \
  'surface_in_group' \
  'assert_after_has_focus'; do
  if ! rg --quiet "$pattern" "$keyboard_runner"; then
    echo "$keyboard_runner must contain keyboard acceptance pattern: $pattern" >&2
    exit 1
  fi
done
for pattern in \
  'reset_surface_is_at_baseline "$pid" "$window_id" "$stem"' \
  'assert_snapshot_contains "$state_path" "sine_01"'; do
  if ! rg --quiet --fixed-strings "$pattern" "$keyboard_runner"; then
    echo "the keyboard reset must restore the canonical TrackList: $pattern" >&2
    exit 1
  fi
done
if rg --quiet 'focus_active_library_tab|keyboard_(albums|artists)' "$keyboard_runner"; then
  echo "$keyboard_runner must not retain removed Library mode-switch flows" >&2
  exit 1
fi
for pattern in \
  'SPACE_TOGGLE_REGRESSION_COUNT=6' \
  '"$pid" "$window_id" "Toggle sidebar" acc-player-sidebar-toggle-focus' \
  'assert_focus_evidence_label "$state_path" "Toggle sidebar"' \
  'assert_snapshot_contains "$state_path" "Music"' \
  '"$pid" "$window_id" "Music" acc-issues-main-collection' \
  '"$pid" "$window_id" "Missing Files" down acc-issues-focus' \
  '"$pid" "$window_id" "Music" acc-stats-main-collection' \
  '"$pid" "$window_id" "My Stats" down acc-stats-focus' \
  'cua_press_key_window "$pid" "$window_id" enter acc-device-close' \
  'cua_hotkey_focused "$pid" "$window_id" acc-preferences-open ctrl comma' \
  'cua_hotkey "$pid" "$window_id" acc-stats-return alt left' \
  'assert_snapshot_absent "$CUA_E2E_OUT_DIR/acc-compact-open-after.json" "Show search"' \
  '(set -e; "$scenario" "$pid" "$window_id")' \
  'cua_wait_for_label "$pid" "$library_id" Title acc-compact-closed'; do
  if ! rg --quiet --fixed-strings "$pattern" "$keyboard_runner"; then
    echo "$keyboard_runner must preserve playback while traversing later surfaces: $pattern" >&2
    exit 1
  fi
done
if rg --quiet 'keyboard_pending' "$keyboard_runner"; then
  echo "$keyboard_runner must not retain pending keyboard surfaces" >&2
  exit 1
fi
if rg --quiet 'cua_(click|double_click|pointer_action)' "$keyboard_runner"; then
  echo "$keyboard_runner must remain keyboard-only" >&2
  exit 1
fi

# shellcheck source=../cua-e2e/lib.sh
source "$repo_root/scripts/cua-e2e/lib.sh"

tmp_root=$(mktemp -d)
trap 'rm -rf "$tmp_root"' EXIT

export CUA_E2E_OUT_DIR="$tmp_root/output"
export CUA_E2E_CALL_LOG="$tmp_root/calls.log"
export CUA_E2E_SNAPSHOT_COUNT="$tmp_root/snapshot-count"
export CUA_DRIVER_SOCKET="$tmp_root/private-cua-driver.sock"
mkdir -p "$CUA_E2E_OUT_DIR" "$tmp_root/bin"

# cua-driver indexes actionable nodes but keeps non-actionable semantic groups
# only in tree_markdown. Visible status text such as GtkColumnView's
# "No results" group must still participate in presence/absence waits.
jq -n '{
  degraded: false,
  elements: [],
  tree_markdown: "- group = \"No results\""
}' >"$tmp_root/tree-only-status.json"
if ! assert_snapshot_contains "$tmp_root/tree-only-status.json" "No results"; then
  echo "snapshot assertions must include non-indexed semantic tree nodes" >&2
  exit 1
fi
if assert_snapshot_absent "$tmp_root/tree-only-status.json" "No results" 2>/dev/null; then
  echo "absence assertions must reject non-indexed semantic tree nodes" >&2
  exit 1
fi

cp "$repo_root/scripts/tests/fixtures/cua-e2e-fake-driver.sh" \
  "$tmp_root/bin/cua-driver"
chmod +x "$tmp_root/bin/cua-driver"
export CUA_DRIVER_BIN="$tmp_root/bin/cua-driver"

cua_click_label 42 7 "Skip for Now" "fresh-install-skip"
if [[ ! -s "$CUA_E2E_OUT_DIR/fresh-install-skip-after.png" ]]; then
  echo "every real CUA snapshot must retain screenshot evidence" >&2
  exit 1
fi
assert_snapshot_contains \
  "$CUA_E2E_OUT_DIR/fresh-install-skip-after.json" \
  "No music yet"

cua_click_label 42 7 "Show search" "populated-search-toggle"
cua_type_text_label 42 7 "Search all fields" "nomatch" "populated-search"
assert_snapshot_contains \
  "$CUA_E2E_OUT_DIR/populated-search-after.json" \
  "No results"

cua_press_key_focused 42 7 enter "keyboard-enter"
track_focused="$CUA_E2E_OUT_DIR/keyboard-enter-after.json"
assert_focused_label "$track_focused" "sine_01"
assert_focus_within "$track_focused" "Library"

cua_hotkey 42 7 "keyboard-search" ctrl f
assert_focused_label \
  "$CUA_E2E_OUT_DIR/keyboard-search-after.json" \
  "Search all fields"

cua_type_text_window 42 7 nomatch "keyboard-search-type"
assert_snapshot_contains \
  "$CUA_E2E_OUT_DIR/keyboard-search-type-after.json" \
  "No results"

cua_press_key_window 42 7 escape "keyboard-escape"
assert_snapshot_absent \
  "$CUA_E2E_OUT_DIR/keyboard-escape-after.json" \
  "No results"
assert_focus_returns_to \
  "$track_focused" \
  "$CUA_E2E_OUT_DIR/keyboard-escape-after.json" \
  "sine_01"

jq -n '{effect: "suspected_noop"}' >"$tmp_root/suspected-noop.json"
if assert_action_landed "$tmp_root/suspected-noop.json" 2>/dev/null; then
  echo "suspected CUA no-ops must fail closed" >&2
  exit 1
fi
jq -n '{effect: "unverifiable", path: "ax", verified: false}' \
  >"$tmp_root/unverifiable-ax.json"
if ! assert_action_landed "$tmp_root/unverifiable-ax.json"; then
  echo "dispatched AX actions may be verified by the required after snapshot" >&2
  exit 1
fi
jq -n '{effect: "confirmed", escalation: {reason: "delivery_failed", target: "foreground"}}' \
  >"$tmp_root/escalation.json"
if assert_action_landed "$tmp_root/escalation.json" 2>/dev/null; then
  echo "CUA escalation recommendations must fail closed" >&2
  exit 1
fi
printf '✅ Double-clicked element [38].\n' >"$tmp_root/text-success.txt"
if ! assert_action_landed "$tmp_root/text-success.txt"; then
  echo "successful human-readable CUA results must be accepted" >&2
  exit 1
fi
printf 'CUA action failed\n' >"$tmp_root/text-failure.txt"
if assert_action_landed "$tmp_root/text-failure.txt" 2>/dev/null; then
  echo "unknown human-readable CUA results must fail closed" >&2
  exit 1
fi
jq -n '{
  degraded: false,
  structuredContent: {
    elements: [{element_index: 1, role: "button", label: "Albums", states: []}]
  }
}' >"$tmp_root/missing-focus.json"
if assert_focused_label "$tmp_root/missing-focus.json" "Albums" 2>/dev/null; then
  echo "focus assertions must reject elements without focused state" >&2
  exit 1
fi
cp "$tmp_root/missing-focus.json" "$tmp_root/focus-fallback.json"
printf 'widget=GtkColumnView\n' >"$tmp_root/focus-fallback-focus.txt"
if ! assert_unique_focus "$tmp_root/focus-fallback.json"; then
  echo "GTK focus evidence must cover CUA versions without focused states" >&2
  exit 1
fi
if ! assert_focus_evidence_not "$tmp_root/focus-fallback.json" GtkText; then
  echo "focus evidence must distinguish active content from the search text" >&2
  exit 1
fi
printf 'widget=GtkListBoxRow\nlabel=Music\n' \
  >"$tmp_root/focus-fallback-focus.txt"
if ! assert_focus_evidence_label "$tmp_root/focus-fallback.json" Music; then
  echo "GTK focus evidence must identify the active collection item" >&2
  exit 1
fi

if cua_press_key_focused 99 7 enter "wrong-pid" 2>/dev/null; then
  echo "keyboard delivery to the wrong PID must fail" >&2
  exit 1
fi

jq -n '{structuredContent: {elements: [
  {element_token: "s1:1", role: "row", actions: ["listitem.scroll-to"]},
  {element_token: "s1:2", role: "button", actions: ["click"]},
  {element_token: "s1:3", role: "list item"}]}}' >"$tmp_root/pointer-targets.json"
if ! element_needs_pointer "$tmp_root/pointer-targets.json" s1:1; then
  echo "a row that can only scroll into view must be clicked in the foreground" >&2
  exit 1
fi
for token in s1:2 s1:3; do
  if element_needs_pointer "$tmp_root/pointer-targets.json" "$token"; then
    echo "element $token must keep the background route first" >&2
    exit 1
  fi
done

# The first and only click on such a row is a foreground one; a button starts in
# the background. The subshell keeps the stand-ins away from the other tests.
for target in "Row:foreground" "Button:none"; do
  : >"$tmp_root/click-payloads.jsonl"
  (
    jq -n '{structuredContent: {elements: [
      {element_token: "s1:1", role: "row", label: "Row", actions: ["listitem.scroll-to"]},
      {element_token: "s1:2", role: "button", label: "Button", actions: ["click"]}]}}' \
      >"$tmp_root/click-targets.json"
    cua_snapshot() { printf '%s\n' "$tmp_root/click-targets.json"; }
    cua_driver() {
      jq -c . <<<"$2" >>"$tmp_root/click-payloads.jsonl"
      printf '{"effect":"confirmed"}\n'
    }
    cua_click_label 42 7 "${target%%:*}" "delivery-wiring"
  )
  delivery=$(jq -r '.delivery_mode // "none"' "$tmp_root/click-payloads.jsonl")
  if [[ $delivery != "${target#*:}" ]]; then
    echo "click on ${target%%:*} used the wrong delivery: $delivery" >&2
    exit 1
  fi
done

# Activating a row is one call: foreground from the first attempt.
cua_double_click_label 42 7 "sine_01" "row-activation"

# Recorded from cua-driver 0.88.2: a password entry took the text and reads back
# as bullets. Any other read-back without the text is a real no-op.
jq -n '{effect: "suspected_noop", escalation: {reason: "suspected_noop", target: "foreground"},
  evidence: [{kind: "value_readback",
    detail: "element [9] reads back \u0027●●\u0027, which does not contain the typed text"}]}' \
  >"$tmp_root/masked-text.json"
if ! assert_type_text_landed "$tmp_root/masked-text.json"; then
  echo "text typed into a password entry must be accepted" >&2
  exit 1
fi
sed 's/●●/●a/' "$tmp_root/masked-text.json" >"$tmp_root/unmasked-text.json"
if assert_type_text_landed "$tmp_root/unmasked-text.json" 2>/dev/null; then
  echo "text an ordinary entry did not take must fail closed" >&2
  exit 1
fi

mapfile -t calls < <(cut -f1 "$CUA_E2E_CALL_LOG")
expected=(
  get_window_state
  click
  click
  get_window_state
  get_window_state
  click
  get_window_state
  get_window_state
  type_text
  get_window_state
  get_window_state
  press_key
  get_window_state
  get_window_state
  press_key
  get_window_state
  get_window_state
  type_text
  get_window_state
  get_window_state
  press_key
  get_window_state
  get_window_state
  press_key
  get_window_state
  click
  get_window_state
)
if [[ "${calls[*]}" != "${expected[*]}" ]]; then
  echo "CUA actions must be bracketed by fresh before/after snapshots" >&2
  printf 'expected: %s\nactual:   %s\n' "${expected[*]}" "${calls[*]}" >&2
  exit 1
fi

echo "CUA E2E helper contract passed"
