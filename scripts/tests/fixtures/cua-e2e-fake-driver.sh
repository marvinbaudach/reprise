#!/usr/bin/env bash
set -euo pipefail

tool=$1
payload=${2:-'{}'}
if [[ ${3:-} != --socket || ${4:-} != "$CUA_DRIVER_SOCKET" ]]; then
  echo "CUA calls must target the private daemon socket" >&2
  exit 2
fi
printf '%s\t%s\n' "$tool" "$payload" >>"$CUA_E2E_CALL_LOG"

# What cua-driver 0.88.2 refuses, recorded on a private Xvfb: its action tools
# list only `element_token`, and answer any other address with exit status 1.
if [[ $tool != get_window_state ]] \
  && jq -e 'has("element_index") or has("snapshot_id")' <<<"$payload" >/dev/null; then
  jq -n '{code: "invalid_arguments"}'
  echo "$tool accepts element_token only: $payload" >&2
  exit 1
fi

# A token names the snapshot that minted it, and the helpers snapshot
# immediately before they act, so only the latest snapshot's tokens are valid.
addresses_row() {
  local expected
  expected="$(printf 's%08x' "$(<"$CUA_E2E_SNAPSHOT_COUNT")"):$1"
  jq -e --arg token "$expected" '.element_token == $token' <<<"$payload" >/dev/null
}

# Keys and text without foreground delivery need X input hotplug, which Xvfb
# does not have.
require_foreground() {
  if ! jq -e '.delivery_mode == "foreground"' <<<"$payload" >/dev/null; then
    jq -n '{code: "operation_failed"}'
    echo "background $tool failed: $payload" >&2
    exit 1
  fi
}

case "$tool" in
  get_window_state)
    screenshot_path=$(jq -r '.screenshot_out_file' <<<"$payload")
    printf 'fake screenshot\n' >"$screenshot_path"
    count=0
    if [[ -f "$CUA_E2E_SNAPSHOT_COUNT" ]]; then
      count=$(<"$CUA_E2E_SNAPSHOT_COUNT")
    fi
    count=$((count + 1))
    printf '%s' "$count" >"$CUA_E2E_SNAPSHOT_COUNT"
    snapshot_id=$(printf 's%08x' "$count")
    # Without full_output the driver answers with Markdown only.
    if ! jq -e '.full_output == true and .timeout_ms == 10000' <<<"$payload" >/dev/null; then
      jq -n --arg snapshot_id "$snapshot_id" \
        '{degraded: false, snapshot_id: $snapshot_id, tree_markdown: ""}'
      exit 0
    fi
    case "$count" in
      1)
        label="Skip for Now"
        index=2
        ;;
      2)
        label="No music yet"
        index=3
        ;;
      3)
        label="Show search"
        index=4
        ;;
      4|5)
        label="Search all fields"
        index=5
        ;;
      6)
        label="No results"
        index=6
        ;;
      7|8|9|14|15|16|17)
        jq -n --arg snapshot_id "$snapshot_id" '{
          degraded: false,
          snapshot_id: $snapshot_id,
          structuredContent: {
            elements: [
              {element_index: 9, element_token: ($snapshot_id + ":9"), role: "panel", label: "Library", parent_index: null, depth: 0},
              {element_index: 10, element_token: ($snapshot_id + ":10"), role: "list item", label: "sine_01", parent_index: 9,
               depth: 1, focused: true, states: ["focused"]}
            ]
          },
          tree_markdown: "Library > sine_01"
        }'
        exit 0
        ;;
      10|11|12|13)
        jq -n --arg snapshot_id "$snapshot_id" --argjson show_no_results "$([[ "$count" == 12 || "$count" == 13 ]] && echo true || echo false)" '{
          degraded: false,
          snapshot_id: $snapshot_id,
          structuredContent: {
            elements: ([
              {element_index: 9, element_token: ($snapshot_id + ":9"), role: "panel", label: "Library", parent_index: null, depth: 0},
              {element_index: 11, element_token: ($snapshot_id + ":11"), role: "entry", label: "Search all fields", parent_index: 9,
               depth: 1, focused: true, states: ["focused"]}
            ] + if $show_no_results then [
              {element_index: 12, element_token: ($snapshot_id + ":12"), role: "label", label: "No results", parent_index: 9, depth: 1}
            ] else [] end)
          },
          tree_markdown: "Library > Search all fields"
        }'
        exit 0
        ;;
    esac
    jq -n --arg label "$label" --arg snapshot_id "$snapshot_id" \
      --argjson index "$index" '{
      degraded: false,
      snapshot_id: $snapshot_id,
      structuredContent: {
        elements: [{element_index: $index, element_token: ($snapshot_id + ":" + ($index | tostring)), role: "button", label: $label,
          frame: {x: 10, y: 20, w: 100, h: 30}}]
      },
      tree_markdown: ("[element_index " + ($index | tostring) + "] " + $label)
    }'
    ;;
  click)
    if addresses_row 2 || addresses_row 10; then
      # The background route to these needs a pointer Xvfb cannot offer.
      if ! jq -e '.delivery_mode == "foreground"' <<<"$payload" >/dev/null; then
        jq -n '{code: "background_unavailable", effect: "refused", status: "refused",
          reason: "background_pointer_failed",
          escalation: {recommended: "foreground", reason: "the agent'"'"'s own pointer failed"}}'
        exit 1
      fi
      if addresses_row 10 && ! jq -e '.count == 2' <<<"$payload" >/dev/null; then
        echo "activating a row needs count 2: $payload" >&2
        exit 2
      fi
      jq -n '{delivery: {mode: "foreground"}, effect: "unverifiable", route: "global_input"}'
    elif addresses_row 4; then
      jq -n '{delivery: {mode: "background"}, effect: "unverifiable", route: "accessibility"}'
    else
      echo "unexpected click payload: $payload" >&2
      exit 2
    fi
    jq -e '.pid == 42 and .window_id == 7' <<<"$payload" >/dev/null
    ;;
  type_text)
    if addresses_row 5 && jq -e '.text == "nomatch"' <<<"$payload" >/dev/null; then
      jq -n '{delivery: {mode: "background"}, effect: "confirmed", route: "accessibility"}'
    elif jq -e '(has("element_token") | not) and .text == "nomatch"' <<<"$payload" >/dev/null; then
      require_foreground
      jq -n '{delivery: {mode: "foreground"}, effect: "unverifiable", route: "global_input"}'
    else
      echo "unexpected type_text payload: $payload" >&2
      exit 2
    fi
    jq -e '.pid == 42 and .window_id == 7' <<<"$payload" >/dev/null
    ;;
  press_key)
    if jq -e 'has("element_token")' <<<"$payload" >/dev/null; then
      # GTK4 does not implement the focus grab an element-addressed key needs.
      jq -n '{code: "operation_failed"}'
      echo "Component.GrabFocus failed: NotSupported" >&2
      exit 1
    fi
    require_foreground
    if ! jq -e '.key == "enter" or .key == "escape"
      or (.key == "f" and .modifiers == ["ctrl"])' <<<"$payload" >/dev/null; then
      echo "unexpected press_key payload: $payload" >&2
      exit 2
    fi
    jq -n '{delivery: {mode: "foreground"}, effect: "unverifiable", route: "global_input"}'
    jq -e '.pid == 42 and .window_id == 7' <<<"$payload" >/dev/null
    ;;
  *)
    echo "unexpected fake cua-driver tool: $tool" >&2
    exit 2
    ;;
esac
