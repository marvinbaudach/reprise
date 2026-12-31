#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$repo_root"

if output=$(scripts/performance-runtime-baseline.sh 2>&1); then
  echo "runtime performance baseline must require an explicit output directory" >&2
  exit 1
fi
if [[ $output != *"usage: scripts/performance-runtime-baseline.sh OUTPUT_DIR [--quick]"* ]]; then
  echo "missing runtime performance usage text" >&2
  exit 1
fi

help=$(scripts/performance-runtime-baseline.sh --help)
for required in "installed app" "10,000" "100,000" "GTK" "queue memory" "scroll"; do
  if [[ $help != *"$required"* ]]; then
    echo "runtime performance help must mention: $required" >&2
    exit 1
  fi
done

existing_output=$(mktemp -d /tmp/reprise-runtime-performance-existing.XXXXXX)
trap 'rmdir "$existing_output"' EXIT
if output=$(scripts/performance-runtime-baseline.sh "$existing_output" --quick 2>&1); then
  echo "runtime performance baseline must not overwrite an existing output directory" >&2
  exit 1
fi
if [[ $output != *"output directory already exists"* ]]; then
  echo "existing runtime output rejection must explain the conflict" >&2
  exit 1
fi

for required_pattern in \
  'runtime_driver get_window_state' \
  'runtime_driver scroll' \
  'full_output: true' \
  'element_token: $element_token' \
  'delivery_mode: "foreground"' \
  'suspected_noop' \
  '    wait_for_scrolled_tracks \' \
  'visible track labels did not change'; do
  if ! rg --quiet --fixed-strings "$required_pattern" scripts/performance-runtime-baseline.sh; then
    echo "runtime performance runner is missing CUA scroll contract: $required_pattern" >&2
    exit 1
  fi
done

# A driver call without the private socket reaches the desktop's own daemon.
if rg '\bcua-driver (call|stop|status|scroll|list_windows|get_window_state|start_session|end_session)\b' \
  scripts/performance-runtime-baseline.sh; then
  echo "runtime performance runner must call the driver through runtime_driver" >&2
  exit 1
fi
if ! rg --quiet --fixed-strings 'cua-driver serve --no-overlay --socket "$RUNTIME_CUA_SOCKET"' \
  scripts/performance-runtime-baseline.sh; then
  echo "runtime performance runner must serve on its private socket" >&2
  exit 1
fi

load_function() {
  local source
  source=$(sed -n "/^$1()/,/^}/p" scripts/performance-runtime-baseline.sh)
  if [[ -z $source ]]; then
    echo "runtime performance runner has no function $1" >&2
    exit 1
  fi
  eval "$source"
}

load_function runtime_driver
driver_arguments=$(
  cua-driver() { printf '%s\n' "$@"; }
  export RUNTIME_CUA_SOCKET=/private/cua.sock
  runtime_driver scroll '{"pid": 1}'
)
if [[ $driver_arguments != $'scroll\n{"pid": 1}\n--socket\n/private/cua.sock' ]]; then
  echo "runtime_driver must pass its arguments and the private socket, got: $driver_arguments" >&2
  exit 1
fi

# Every environment block that isolates the app's data must isolate its run log.
data_homes=$(rg --count --fixed-strings 'XDG_DATA_HOME=' scripts/performance-runtime-baseline.sh)
state_homes=$(rg --count --fixed-strings 'XDG_STATE_HOME=' scripts/performance-runtime-baseline.sh || true)
if [[ $data_homes != "$state_homes" ]]; then
  echo "runtime performance runner must set a private XDG_STATE_HOME beside each XDG_DATA_HOME" >&2
  exit 1
fi

# The scroll must aim at a cell in the middle of the list: the outer ones can lie
# under the column header or the player bar, and the player bar names a track too.
load_function middle_track_element_token
scroll_token=$(middle_track_element_token <(jq -n '{elements: [
  {role: "grid cell", label: "Track 000001", element_token: "under-header"},
  {role: "grid cell", label: "Artist 0001", element_token: "artist"},
  {role: "grid cell", label: "Track 000002", element_token: "middle"},
  {role: "grid cell", label: "Track 000003", element_token: "last"},
  {role: "label", label: "Track 000004", element_token: "player-bar"},
  {role: "label", label: "Track 000004", element_token: "player-panel"}
]}'))
if [[ $scroll_token != middle ]]; then
  echo "runtime performance scroll must aim at the middle track cell, got: $scroll_token" >&2
  exit 1
fi
if [[ -n $(middle_track_element_token <(echo '{"elements": []}')) ]]; then
  echo "a snapshot without tracks must yield no scroll target" >&2
  exit 1
fi

# Stub driver: each get_window_state call takes the next line of the plan. "fail"
# answers in full but reports an error, "silent" answers with nothing, and a number
# names the track in a complete snapshot.
load_function runtime_snapshot
load_function visible_track_labels
load_function shows_tracks
load_function wait_for_accessible_tracks
load_function wait_for_scrolled_tracks
snapshot_scratch=$(mktemp -d /tmp/reprise-runtime-performance-snapshots.XXXXXX)
trap 'rm -r -- "$snapshot_scratch"; rmdir "$existing_output"' EXIT
export RUNTIME_OUTPUT_DIR=$snapshot_scratch RUNTIME_CUA_SESSION="test"
runtime_driver() {
  local calls step
  echo call >>"$snapshot_scratch/calls"
  calls=$(wc -l <"$snapshot_scratch/calls")
  step=$(sed -n "${calls}p" "$snapshot_scratch/plan")
  case $step in
    no-image) echo '{"elements": [{"label": "Track 000009"}]}'; return 0 ;;
  esac
  echo image >"$(jq -r .screenshot_out_file <<<"$2")"
  case $step in
    silent) ;;
    fail) echo '{"elements": [{"label": "Track 000009"}]}'; return 1 ;;
    degraded) echo '{"degraded": true, "elements": [{"label": "Track 000009"}]}' ;;
    blank) echo '{"elements": []}' ;;
    *) jq -nc --arg label "$step" '{elements: [{label: ("Track " + $label)}]}' ;;
  esac
}
plan_snapshots() {
  rm -f -- "${snapshot_scratch:?}"/*
  printf '%s\n' "$@" >"$snapshot_scratch/plan"
}
expect_calls() {
  local calls
  calls=$(wc -l <"$snapshot_scratch/calls")
  if [[ $calls != "$1" ]]; then
    echo "$2: expected $1 snapshots, took $calls" >&2
    exit 1
  fi
}

plan_snapshots silent
if runtime_snapshot "$$" 1 silent >/dev/null 2>&1; then
  echo "runtime snapshot must reject an empty driver answer" >&2
  exit 1
fi

# Nothing but a complete snapshot with seeded tracks ends the startup wait. The
# degraded and the blank one leave a screenshot that must not vouch for a later one.
plan_snapshots degraded fail blank fail silent no-image 000001 000002
# The wait lasts as long as the app, so a short-lived process stands in for it.
sleep 20 &
app_pid=$!
if ! ready_path=$(wait_for_accessible_tracks "$app_pid" 1 ready); then
  echo "startup wait must accept a snapshot that shows seeded tracks" >&2
  exit 1
fi
kill -TERM "$app_pid" 2>/dev/null || true
expect_calls 7 "startup wait"
if [[ $(visible_track_labels "$ready_path") != '["Track 000001"]' ]]; then
  echo "startup wait returned a snapshot without the seeded track" >&2
  exit 1
fi

# A list that is blank for a moment has not scrolled yet.
plan_snapshots 000001 blank 000002 000003
if ! wait_for_scrolled_tracks "$$" 1 after '["Track 000001"]'; then
  echo "scroll wait must accept changed track labels" >&2
  exit 1
fi
expect_calls 3 "scroll wait"
mapfile -t blank_plan < <(printf 'blank%.0s\n' {1..20})
plan_snapshots "${blank_plan[@]}"
if wait_for_scrolled_tracks "$$" 1 after '["Track 000001"]' 2>/dev/null; then
  echo "scroll wait must reject a list that stays blank" >&2
  exit 1
fi
plan_snapshots 000001 fail 000002
if wait_for_scrolled_tracks "$$" 1 after '["Track 000001"]' 2>/dev/null; then
  echo "scroll wait must fail when a snapshot fails" >&2
  exit 1
fi

# Cleanup talks to the driver only once the private socket exists.
load_function private_session_cleanup
cleanup_calls() {
  (
    trap - EXIT
    export RUNTIME_CUA_SOCKET=$1
    runtime_driver() { echo "$1" >&3; }
    private_session_cleanup
  ) 3>&1
}
if [[ -n $(cleanup_calls "$snapshot_scratch/absent.sock") ]]; then
  echo "cleanup must not call the driver without a private socket" >&2
  exit 1
fi
python3 -c 'import socket, sys; socket.socket(socket.AF_UNIX).bind(sys.argv[1])' \
  "$snapshot_scratch/cua.sock"
if [[ $(cleanup_calls "$snapshot_scratch/cua.sock") != $'end_session\nstop' ]]; then
  echo "cleanup must end the session and stop the private driver" >&2
  exit 1
fi

# The queue budget filter runs only after the release build, so exercise it here.
queue_filter=$(sed -n '/^    all(/,/--slurp/p' \
  scripts/performance-runtime-baseline.sh | sed '$d')
queue_budget_holds() {
  jq -e --argjson tracks 10000 "$queue_filter" --slurp >/dev/null 2>&1
}
within='{"generated_tracks":10000,"logical_payload_bytes":160000,"rss_delta_bytes":159744}'
beyond='{"generated_tracks":10000,"logical_payload_bytes":160000,"rss_delta_bytes":99999999}'
if ! printf '%s\n' "$within" "$within" | queue_budget_holds; then
  echo "queue memory budget must accept samples within the budget" >&2
  exit 1
fi
for samples in "$within"$'\n'"$beyond" "$beyond"$'\n'"$within"; do
  if queue_budget_holds <<<"$samples"; then
    echo "queue memory budget must reject a sample beyond the budget" >&2
    exit 1
  fi
done

echo "Runtime performance baseline CLI checks passed"
