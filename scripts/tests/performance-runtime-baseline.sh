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
if printf '%s\n' "$within" "$beyond" | queue_budget_holds; then
  echo "queue memory budget must reject a sample beyond the budget" >&2
  exit 1
fi

echo "Runtime performance baseline CLI checks passed"
