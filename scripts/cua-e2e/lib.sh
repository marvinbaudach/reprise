#!/usr/bin/env bash

# Shared CUA primitives for Reprise acceptance tests. Callers keep `set -e`
# ownership so this file can also be sourced by the small contract test.

CUA_DRIVER_BIN="${CUA_DRIVER_BIN:-cua-driver}"
CUA_E2E_OUT_DIR="${CUA_E2E_OUT_DIR:-/tmp/reprise-cua-e2e}"
CUA_E2E_SESSION="${CUA_E2E_SESSION:-reprise-acceptance}"
CUA_E2E_DRIVER_TIMEOUT_SECS="${CUA_E2E_DRIVER_TIMEOUT_SECS:-20}"

# PID of the app under test, set by the runner. Used only to fail fast when the
# app has died: the driver waits out its full 120s timeout on a dead peer, so a
# crash mid-run costs two minutes per remaining call instead of stopping at the
# real failure. That is how one segfault turned into a twelve-minute stall whose
# logs pointed at the driver rather than at the crash.
CUA_E2E_APP_PID="${CUA_E2E_APP_PID:-}"

# PID of the private window manager. It is only checked at startup otherwise,
# and when it dies mid-run nothing says so: keys are accepted by the driver and
# delivered nowhere, so scenarios log 48 identical no-op snapshots and then fail
# on their own assertions. One such death cost a full misdiagnosis — a suspected
# keyboard focus trap that turned out to be an `XIO: fatal IO error` in openbox.
CUA_E2E_WM_PID="${CUA_E2E_WM_PID:-}"

cua_driver() {
  if [[ -n "$CUA_E2E_APP_PID" ]] && ! kill -0 "$CUA_E2E_APP_PID" 2>/dev/null; then
    echo "app under test (pid $CUA_E2E_APP_PID) is gone; not calling the driver" >&2
    return 1
  fi
  if [[ -n "$CUA_E2E_WM_PID" ]] && ! kill -0 "$CUA_E2E_WM_PID" 2>/dev/null; then
    echo "window manager (pid $CUA_E2E_WM_PID) is gone; keys would go nowhere" >&2
    return 1
  fi
  if [[ -n "${CUA_DRIVER_SOCKET:-}" ]]; then
    timeout --signal=TERM --kill-after=2 \
      "${CUA_E2E_DRIVER_TIMEOUT_SECS}s" \
      "$CUA_DRIVER_BIN" "$@" --socket "$CUA_DRIVER_SOCKET"
  else
    timeout --signal=TERM --kill-after=2 \
      "${CUA_E2E_DRIVER_TIMEOUT_SECS}s" \
      "$CUA_DRIVER_BIN" "$@"
  fi
}

# Without `full_output` the driver answers with Markdown only and no `elements`.
# `timeout_ms` bounds its accessibility walk; the default of 1000 cuts Reprise's
# tree short.
cua_snapshot() {
  local pid=$1 window_id=$2 stem=$3
  local json_path="$CUA_E2E_OUT_DIR/$stem.json"
  local screenshot_path="$CUA_E2E_OUT_DIR/$stem.png"
  local payload

  mkdir -p "$CUA_E2E_OUT_DIR"
  payload=$(jq -nc \
    --argjson pid "$pid" \
    --argjson window_id "$window_id" \
    --arg session "$CUA_E2E_SESSION" \
    --arg screenshot_out_file "$screenshot_path" \
    '{pid: $pid, window_id: $window_id, session: $session,
      screenshot_out_file: $screenshot_out_file,
      full_output: true, timeout_ms: 10000}')
  if ! cua_driver get_window_state "$payload" >"$json_path"; then
    echo "CUA snapshot command failed: $stem" >&2
    return 1
  fi

  if jq -e '.degraded == true' "$json_path" >/dev/null; then
    echo "CUA snapshot is degraded; the private AT-SPI bridge is unavailable: $stem" >&2
    return 1
  fi
  if [[ ! -s "$screenshot_path" ]]; then
    echo "CUA snapshot did not retain screenshot evidence: $stem" >&2
    return 1
  fi
  if [[ -n "${CUA_E2E_FOCUS_STATE:-}" && -s "$CUA_E2E_FOCUS_STATE" ]]; then
    cp "$CUA_E2E_FOCUS_STATE" "${json_path%.json}-focus.txt"
  fi
  printf '%s\n' "$json_path"
}

# Print the `element_token` of the element carrying a label. A token names the
# snapshot that minted it, and it is the only element address the driver takes.
element_token_for_label() {
  local snapshot_path=$1 label=$2
  local token

  token=$(jq -r --arg label "$label" '
    [(.structuredContent.elements // .elements // [])[]
      | select(.label == $label)] as $labelled
    | [$labelled[]
        | select(.role == "button" or .role == "text" or .role == "toggle button"
                 or .role == "check box" or .role == "entry" or .role == "switch"
                 or .role == "text box" or .role == "search box"
                 or (.actions // [] | any(. == "click")))]
      + $labelled
    | .[0].element_token // empty
  ' "$snapshot_path")
  if [[ -z "$token" ]]; then
    echo "snapshot does not expose any element labelled '$label': $snapshot_path" >&2
    return 1
  fi
  printf '%s\n' "$token"
}

snapshot_exposes_label() {
  local snapshot_path=$1 label=$2

  jq -e --arg label "$label" '
    any((.structuredContent.elements // .elements // [])[]; .label == $label)
    or (
      (.structuredContent.tree_markdown // .tree_markdown // "")
      | contains("\"" + $label + "\"")
    )
  ' "$snapshot_path" >/dev/null
}

assert_snapshot_contains() {
  local snapshot_path=$1 label=$2

  if ! snapshot_exposes_label "$snapshot_path" "$label"; then
    echo "snapshot does not expose expected label '$label': $snapshot_path" >&2
    return 1
  fi
}

assert_snapshot_absent() {
  local snapshot_path=$1 label=$2

  if snapshot_exposes_label "$snapshot_path" "$label"; then
    echo "snapshot unexpectedly still exposes label '$label': $snapshot_path" >&2
    return 1
  fi
}

cua_wait_for_label() {
  local pid=$1 window_id=$2 label=$3 stem=$4 snapshot_path

  for attempt in $(seq 1 24); do
    # A GTK4 app registers its AT-SPI bridge seconds after its X11 window
    # (measured: window ~1.3s, usable tree ~2.8s), so the first snapshots come
    # back degraded. `cua_snapshot` refuses those on purpose — they are not
    # evidence — but under `set -e` that refusal used to abort the very poll
    # written to wait them out. Keep refusing them; just keep polling.
    if ! snapshot_path=$(cua_snapshot "$pid" "$window_id" "$stem-$attempt"); then
      sleep 0.25
      continue
    fi
    if assert_snapshot_contains "$snapshot_path" "$label" 2>/dev/null; then
      printf '%s\n' "$snapshot_path"
      return 0
    fi
    sleep 0.25
  done
  echo "window never exposed expected accessible label '$label'" >&2
  return 1
}

cua_wait_for_label_absent() {
  local pid=$1 window_id=$2 label=$3 stem=$4 snapshot_path

  for attempt in $(seq 1 24); do
    if ! snapshot_path=$(cua_snapshot "$pid" "$window_id" "$stem-$attempt"); then
      sleep 0.25
      continue
    fi
    if assert_snapshot_absent "$snapshot_path" "$label" 2>/dev/null; then
      printf '%s\n' "$snapshot_path"
      return 0
    fi
    sleep 0.25
  done
  echo "window still exposes unexpected accessible label '$label'" >&2
  return 1
}

assert_action_landed() {
  local action_path=$1

  if ! jq -e . "$action_path" >/dev/null 2>&1; then
    if [[ $(wc -l <"$action_path") -eq 1 ]] \
      && rg --quiet '^✅ .+\.$' "$action_path"; then
      return 0
    fi
    echo "CUA action did not land cleanly: $action_path" >&2
    return 1
  fi
  if ! jq -e '
    (
      .effect == "confirmed"
      or .effect == "unverifiable"
      or (
        .effect? == null
        and .delivery_mode? == "foreground"
        and .verified? == false
        and .code? == null
        and .error? == null
      )
    )
    and .escalation? == null
  ' \
    "$action_path" >/dev/null; then
    echo "CUA action did not land cleanly: $action_path" >&2
    return 1
  fi
}

assert_focused_label() {
  local snapshot_path=$1 label=$2

  if ! jq -e --arg label "$label" '
    [(.structuredContent.elements // .elements // [])[]
      | select(.label == $label)
      | select(.focused == true or ((.states // []) | any(. == "focused")))]
    | length == 1
  ' "$snapshot_path" >/dev/null; then
    echo "snapshot does not expose exactly one focused '$label': $snapshot_path" >&2
    return 1
  fi
}

assert_unique_focus() {
  local snapshot_path=$1

  if jq -e '
    [(.structuredContent.elements // .elements // [])[]
      | select(.focused == true or ((.states // []) | any(. == "focused")))]
    | length == 1
  ' "$snapshot_path" >/dev/null; then
    return 0
  fi
  local focus_path="${snapshot_path%.json}-focus.txt"
  if [[ -s "$focus_path" ]] && rg --quiet '^widget=.+$' "$focus_path" \
    && ! rg --quiet '^widget=none$' "$focus_path"; then
    return 0
  fi
  echo "snapshot does not expose exactly one focused element: $snapshot_path" >&2
  return 1
}

assert_focus_evidence_not() {
  local snapshot_path=$1 excluded_type=$2
  local focus_path="${snapshot_path%.json}-focus.txt"

  if [[ ! -s "$focus_path" ]] \
    || rg --quiet '^widget=none$' "$focus_path" \
    || rg --quiet --fixed-strings "widget=$excluded_type" "$focus_path"; then
    echo "GTK focus evidence is missing or still on $excluded_type: $focus_path" >&2
    return 1
  fi
}

assert_focus_evidence_label() {
  local snapshot_path=$1 expected_label=$2
  local focus_path="${snapshot_path%.json}-focus.txt"

  if [[ ! -s "$focus_path" ]] \
    || ! rg --quiet --fixed-strings --line-regexp \
      "label=$expected_label" "$focus_path"; then
    echo "GTK focus evidence does not identify '$expected_label': $focus_path" >&2
    return 1
  fi
}

cua_focus_label_via_tab() {
  local pid=$1 window_id=$2 expected_label=$3 stem=$4
  local snapshot_path

  snapshot_path=$(cua_snapshot "$pid" "$window_id" "$stem-initial")
  if assert_focus_evidence_label "$snapshot_path" "$expected_label" 2>/dev/null; then
    printf '%s\n' "$snapshot_path"
    return 0
  fi
  for attempt in $(seq 1 48); do
    cua_press_key_window "$pid" "$window_id" tab "$stem-tab-$attempt"
    snapshot_path="$CUA_E2E_OUT_DIR/$stem-tab-$attempt-after.json"
    if assert_focus_evidence_label "$snapshot_path" "$expected_label" 2>/dev/null; then
      printf '%s\n' "$snapshot_path"
      return 0
    fi
  done
  echo "Tab traversal never focused '$expected_label'" >&2
  return 1
}

cua_focus_label_via_key() {
  local pid=$1 window_id=$2 expected_label=$3 key=$4 stem=$5
  local snapshot_path

  snapshot_path=$(cua_snapshot "$pid" "$window_id" "$stem-initial")
  if assert_focus_evidence_label "$snapshot_path" "$expected_label" 2>/dev/null; then
    printf '%s\n' "$snapshot_path"
    return 0
  fi
  for attempt in $(seq 1 32); do
    cua_press_key_window "$pid" "$window_id" "$key" "$stem-key-$attempt"
    snapshot_path="$CUA_E2E_OUT_DIR/$stem-key-$attempt-after.json"
    if assert_focus_evidence_label "$snapshot_path" "$expected_label" 2>/dev/null; then
      printf '%s\n' "$snapshot_path"
      return 0
    fi
  done
  echo "Key traversal with '$key' never focused '$expected_label'" >&2
  return 1
}

cua_resize_window() {
  local pid=$1 window_id=$2 width=$3 height=$4 stem=$5
  local x_window_id

  x_window_id=$(printf '0x%x' "$window_id")
  if ! wmctrl -i -r "$x_window_id" -e "0,-1,-1,$width,$height"; then
    echo "could not resize CUA window to ${width}x${height}: $window_id" >&2
    return 1
  fi
  sleep 0.25
  cua_snapshot "$pid" "$window_id" "$stem-after-resize" >/dev/null
}

# Compact Mode is a window of its own, so switching modes closes the window the
# caller knows. Prints the id of the Reprise window that took its place.
cua_wait_for_replacement_window() {
  local pid=$1 old_window_id=$2 response window_id

  for _ in $(seq 1 24); do
    if response=$(cua_driver list_windows "$(jq -nc --argjson pid "$pid" '{pid: $pid}')"); then
      window_id=$(jq -r --argjson old "$old_window_id" '
        [.. | objects
          | select(.window_id? != null and .window_id != $old and .title? == "Reprise")
          | .window_id][0] // empty
      ' <<<"$response")
      if [[ -n "$window_id" ]]; then
        printf '%s\n' "$window_id"
        return 0
      fi
    fi
    sleep 0.25
  done
  echo "no Reprise window took the place of window $old_window_id" >&2
  return 1
}

assert_focus_within() {
  local snapshot_path=$1 container_label=$2

  if ! jq -e --arg label "$container_label" '
    (.structuredContent.elements // .elements // []) as $elements
    | [$elements[]
        | select(.focused == true or ((.states // []) | any(. == "focused")))] as $focused
    | [$elements[] | select(.label == $label)] as $containers
    | def parent_chain($index):
        [$index] + (
          [$elements[] | select(.element_index == $index) | .parent_index][0] as $parent
          | if $parent == null then [] else parent_chain($parent) end
        );
      if ($focused | length) != 1 or ($containers | length) != 1 then
        false
      else
        parent_chain($focused[0].element_index)
        | index($containers[0].element_index) != null
      end
  ' "$snapshot_path" >/dev/null; then
    echo "focused element is not within '$container_label': $snapshot_path" >&2
    return 1
  fi
}

assert_focus_returns_to() {
  local before_path=$1 after_path=$2 label=$3

  assert_focused_label "$before_path" "$label"
  assert_focused_label "$after_path" "$label"
}

# Send an element-addressed action in the background, and once more in the
# foreground when the driver refuses: `background_unavailable` means that nothing
# was done, so the repeat cannot act twice.
cua_deliver_to_element() {
  local tool=$1 payload=$2 stem=$3
  local action_path="$CUA_E2E_OUT_DIR/$stem-action.json"

  if cua_driver "$tool" "$payload" >"$action_path"; then
    return 0
  fi
  if ! jq -e '.code == "background_unavailable"' "$action_path" >/dev/null 2>&1; then
    echo "CUA $tool command failed: $stem" >&2
    return 1
  fi
  mv "$action_path" "$CUA_E2E_OUT_DIR/$stem-background-action.json"
  payload=$(jq -c '. + {delivery_mode: "foreground"}' <<<"$payload")
  if ! cua_driver "$tool" "$payload" >"$action_path"; then
    echo "CUA foreground $tool command failed: $stem" >&2
    return 1
  fi
}

# Click an element of an existing snapshot, then retain the after snapshot.
# `extra` is a JSON object merged into the payload.
cua_click_token() {
  local pid=$1 window_id=$2 token=$3 stem=$4 extra=${5:-'{}'}
  local payload

  payload=$(jq -nc \
    --argjson pid "$pid" \
    --argjson window_id "$window_id" \
    --arg element_token "$token" \
    --arg session "$CUA_E2E_SESSION" \
    --argjson extra "$extra" \
    '{pid: $pid, window_id: $window_id, element_token: $element_token,
      session: $session} + $extra')
  cua_deliver_to_element click "$payload" "$stem" || return 1
  assert_action_landed "$CUA_E2E_OUT_DIR/$stem-action.json" || return 1
  cua_snapshot "$pid" "$window_id" "$stem-after" >/dev/null || return 1
}

# A list row's only accessibility action scrolls it into view, so a click on it
# needs the pointer.
element_needs_pointer() {
  local snapshot_path=$1 token=$2

  jq -e --arg token "$token" '
    any((.structuredContent.elements // .elements // [])[];
      .element_token == $token and .actions == ["listitem.scroll-to"])
  ' "$snapshot_path" >/dev/null
}

# Click a labelled element, snapshotting before and after so the caller has
# evidence either way. A target that needs the pointer is clicked in the
# foreground from the first attempt: before it refuses the background route, the
# driver creates a uinput pointer on the host.
cua_pointer_action_label() {
  local extra=$1 pid=$2 window_id=$3 label=$4 stem=$5
  local before_path token

  before_path=$(cua_snapshot "$pid" "$window_id" "$stem-before") || return 1
  token=$(element_token_for_label "$before_path" "$label") || return 1
  if element_needs_pointer "$before_path" "$token"; then
    extra=$(jq -c '. + {delivery_mode: "foreground"}' <<<"$extra") || return 1
  fi
  cua_click_token "$pid" "$window_id" "$token" "$stem" "$extra"
}

cua_click_label() {
  cua_pointer_action_label '{}' "$@"
}

# Click a known window-local screenshot point when AT-SPI flattens every
# descendant to the native window's origin. cua-driver converts this local
# coordinate to the window's screen position because the payload includes
# window_id. Keep this escape hatch explicit at the scenario call site instead
# of silently trusting bad accessibility bounds. `extra` is a JSON object merged
# into the payload.
cua_click_window_point() {
  local pid=$1 window_id=$2 x=$3 y=$4 stem=$5 extra=${6:-'{}'}
  local action_path payload

  cua_snapshot "$pid" "$window_id" "$stem-before" >/dev/null || return 1
  action_path="$CUA_E2E_OUT_DIR/$stem-action.json"
  payload=$(jq -nc \
    --argjson pid "$pid" \
    --argjson window_id "$window_id" \
    --argjson x "$x" \
    --argjson y "$y" \
    --arg session "$CUA_E2E_SESSION" \
    --argjson extra "$extra" \
    '{pid: $pid, window_id: $window_id, x: $x, y: $y, session: $session} + $extra')
  payload=$(jq -c '. + {delivery_mode: "foreground"}' <<<"$payload")
  if ! cua_driver click "$payload" >"$action_path"; then
    echo "CUA window-point click command failed: $stem" >&2
    return 1
  fi
  assert_action_landed "$action_path" || return 1
  cua_snapshot "$pid" "$window_id" "$stem-after" >/dev/null || return 1
}

# Foreground from the first attempt: list rows offer no accessibility click, so
# the background route is always refused for them on Xvfb.
cua_double_click_label() {
  cua_pointer_action_label '{"count": 2, "delivery_mode": "foreground"}' "$@"
}

# A row is addressed by its title cell: the first cell carrying the same label is
# the cover, which is its own click surface. It is clicked as a point, because the
# driver refuses the cell of a playing row: an unnamed child owns its centre.
# Frames are in screen coordinates, the click takes screenshot pixels.
cua_double_click_row_title() {
  local pid=$1 window_id=$2 label=$3 stem=$4 state_path point x y

  state_path=$(cua_snapshot "$pid" "$window_id" "$stem-row") || return 1
  if ! point=$(jq -er --arg label "$label" '
    (.structuredContent // .)
    | .window_bounds as $window
    | (.frame_scale // 1) as $scale
    | [.elements[] | select(.role == "grid cell" and .label == $label) | .frame]
    | max_by(.w)
    | select(. != null)
    | [((.x + .w / 2 - $window.x) * $scale | round),
       ((.y + .h / 2 - $window.y) * $scale | round)]
    | @tsv
  ' "$state_path"); then
    echo "snapshot does not expose a row titled '$label': $state_path" >&2
    return 1
  fi
  read -r x y <<<"$point"
  cua_click_window_point "$pid" "$window_id" "$x" "$y" "$stem" '{"count": 2}'
}

assert_type_text_landed() {
  local action_path=$1

  # The driver reads the entry back to verify typed text. A password entry
  # answers with bullets only, which it reports as a suspected no-op although
  # the text arrived. The retained after snapshot and the control becoming
  # sensitive provide the end-to-end confirmation instead.
  if jq -e '
    .effect == "suspected_noop"
    and any(.evidence[]?; .kind == "value_readback"
      and (.detail | test("reads back \u0027●+\u0027")))
  ' "$action_path" >/dev/null 2>&1; then
    return 0
  fi
  assert_action_landed "$action_path"
}

cua_type_text_label() {
  local pid=$1 window_id=$2 label=$3 value=$4 stem=$5
  local before_path token payload

  before_path=$(cua_snapshot "$pid" "$window_id" "$stem-before") || return 1
  token=$(element_token_for_label "$before_path" "$label") || return 1
  payload=$(jq -nc \
    --argjson pid "$pid" \
    --argjson window_id "$window_id" \
    --arg element_token "$token" \
    --arg text "$value" \
    --arg session "$CUA_E2E_SESSION" \
    '{pid: $pid, window_id: $window_id, element_token: $element_token,
      text: $text, session: $session}')
  cua_deliver_to_element type_text "$payload" "$stem" || return 1
  assert_type_text_landed "$CUA_E2E_OUT_DIR/$stem-action.json" || return 1
  cua_snapshot "$pid" "$window_id" "$stem-after" >/dev/null || return 1
}

cua_type_text_window() {
  local pid=$1 window_id=$2 value=$3 stem=$4
  local action_path payload

  cua_snapshot "$pid" "$window_id" "$stem-before" >/dev/null || return 1
  action_path="$CUA_E2E_OUT_DIR/$stem-action.json"
  payload=$(jq -nc \
    --argjson pid "$pid" \
    --argjson window_id "$window_id" \
    --arg text "$value" \
    --arg session "$CUA_E2E_SESSION" \
    '{pid: $pid, window_id: $window_id, text: $text, session: $session,
      delivery_mode: "foreground"}')
  if ! cua_driver type_text "$payload" >"$action_path"; then
    echo "CUA focused type_text command failed: $stem" >&2
    return 1
  fi
  assert_type_text_landed "$action_path" || return 1
  cua_snapshot "$pid" "$window_id" "$stem-after" >/dev/null || return 1
}

cua_press_key_focused() {
  local pid=$1 window_id=$2 key=$3 stem=$4
  local before_path action_path payload

  before_path=$(cua_snapshot "$pid" "$window_id" "$stem-before")
  if ! assert_unique_focus "$before_path"; then
    echo "cannot deliver '$key': snapshot has no unique focused element" >&2
    return 1
  fi
  action_path="$CUA_E2E_OUT_DIR/$stem-action.json"
  payload=$(jq -nc \
    --argjson pid "$pid" \
    --argjson window_id "$window_id" \
    --arg key "$key" \
    --arg session "$CUA_E2E_SESSION" \
    '{pid: $pid, window_id: $window_id, key: $key, session: $session,
      delivery_mode: "foreground"}')
  if ! cua_driver press_key "$payload" >"$action_path"; then
    echo "CUA press_key command failed: $stem" >&2
    return 1
  fi
  assert_action_landed "$action_path" || return 1
  cua_snapshot "$pid" "$window_id" "$stem-after" >/dev/null || return 1
}

cua_press_key_window() {
  local pid=$1 window_id=$2 key=$3 stem=$4
  local action_path payload

  cua_snapshot "$pid" "$window_id" "$stem-before" >/dev/null || return 1
  action_path="$CUA_E2E_OUT_DIR/$stem-action.json"
  payload=$(jq -nc \
    --argjson pid "$pid" \
    --argjson window_id "$window_id" \
    --arg key "$key" \
    --arg session "$CUA_E2E_SESSION" \
    '{pid: $pid, window_id: $window_id, key: $key, session: $session,
      delivery_mode: "foreground"}')
  if ! cua_driver press_key "$payload" >"$action_path"; then
    echo "CUA focused press_key command failed: $stem" >&2
    return 1
  fi
  assert_action_landed "$action_path" || return 1
  cua_snapshot "$pid" "$window_id" "$stem-after" >/dev/null || return 1
}

# Foreground from the first attempt: the background route needs an X server with
# input hotplug, and on Xvfb cua-driver 0.88.2 fails it with exit status 1.
cua_hotkey() {
  local pid=$1 window_id=$2 stem=$3
  shift 3
  local action_path keys payload

  if (($# == 0)); then
    echo "cua_hotkey requires at least one key" >&2
    return 1
  fi
  cua_snapshot "$pid" "$window_id" "$stem-before" >/dev/null || return 1
  action_path="$CUA_E2E_OUT_DIR/$stem-action.json"
  keys=$(printf '%s\n' "$@" | jq -R . | jq -s .)
  payload=$(jq -nc \
    --argjson pid "$pid" \
    --argjson window_id "$window_id" \
    --argjson keys "$keys" \
    --arg session "$CUA_E2E_SESSION" \
    '{pid: $pid, window_id: $window_id, key: $keys[-1], modifiers: $keys[:-1],
      session: $session, delivery_mode: "foreground"}')
  if ! cua_driver press_key "$payload" >"$action_path"; then
    echo "CUA hotkey command failed: $stem" >&2
    return 1
  fi
  assert_action_landed "$action_path" || return 1
  cua_snapshot "$pid" "$window_id" "$stem-after" >/dev/null || return 1
}

# Deliver a chord to the currently focused transient without asking the
# driver to reactivate its parent native window. Modal libadwaita pages reject
# that activation even though their focused control can receive Ctrl+W.
cua_hotkey_focused() {
  local pid=$1 window_id=$2 stem=$3
  shift 3
  local before_path action_path keys payload

  before_path=$(cua_snapshot "$pid" "$window_id" "$stem-before")
  assert_unique_focus "$before_path" || return 1
  keys=$(printf '%s\n' "$@" | jq -R . | jq -s .)
  action_path="$CUA_E2E_OUT_DIR/$stem-action.json"
  payload=$(jq -nc \
    --argjson pid "$pid" \
    --argjson window_id "$window_id" \
    --argjson keys "$keys" \
    --arg session "$CUA_E2E_SESSION" \
    '{pid: $pid, window_id: $window_id, key: $keys[-1], modifiers: $keys[:-1],
      session: $session, delivery_mode: "foreground"}')
  if ! cua_driver press_key "$payload" >"$action_path"; then
    echo "CUA focused hotkey command failed: $stem" >&2
    return 1
  fi
  assert_action_landed "$action_path" || return 1
  cua_snapshot "$pid" "$window_id" "$stem-after" >/dev/null || return 1
}
