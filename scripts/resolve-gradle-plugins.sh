#!/usr/bin/env bash
# Resolves the Android build's Gradle plugins up front, retrying a flaky fetch (#1451).
#
# On a cold Gradle cache, plugin resolution intermittently fails within seconds
# with "Plugin [id: ...] was not found", and the log names no HTTP status. Each
# attempt here runs `gradlew help --info` into a file, so the job log stays
# short. A failed attempt prints a bounded excerpt of that file plus one curl
# probe per plugin repository, so the next occurrence shows which repository
# answered what. A retry that succeeds still raises a ::warning:: annotation.
#
# Usage: scripts/resolve-gradle-plugins.sh
# REPRISE_GRADLE_BIN overrides the wrapper (the retry test points it at a stub).
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
gradle_bin=${REPRISE_GRADLE_BIN:-"$repo_root/android/gradlew"}

readonly MAX_ATTEMPTS=3
readonly RETRY_PAUSES=(10 30)
readonly EXCERPT_LINES=80
readonly PROBE_TIMEOUT_SECONDS=20
readonly FALLBACK_TAIL_LINES=40
# The repositories of android/settings.gradle.kts pluginManagement, in order.
readonly PLUGIN_REPOSITORIES=(
  "Google|https://dl.google.com/dl/android/maven2"
  "MavenRepo|https://repo.maven.apache.org/maven2"
  "Gradle Central Plugin Repository|https://plugins.gradle.org/m2"
)
readonly FAILURE_PATTERN='HTTP/[0-9.]+ [0-9]{3}|HTTP (GET|HEAD)|status code|Could not|Failed to|timed out|Resource missing'

log_dir=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/gradle-plugin-resolution.XXXXXX")

# Prints the plugin id and version from Gradle's "Plugin [id: 'x', version: 'y'"
# error line, space separated, or nothing when the log has no such line.
failed_plugin() {
  sed -n -E "s/.*Plugin \[id: '([^']+)', version: '([^']+)'.*/\1 \2/p" "$1" | head -n 1
}

diagnose() {
  local log=$1
  local plugin_id plugin_version pattern=$FAILURE_PATTERN
  read -r plugin_id plugin_version < <(failed_plugin "$log") || true

  if [[ -n $plugin_id ]]; then
    pattern="$pattern|$(printf '%s' "$plugin_id" | sed 's/[.]/[.]/g')"
  fi
  echo "::group::Gradle plugin resolution diagnostics (full log: $log)"
  if ! grep -E -m "$EXCERPT_LINES" -- "$pattern" "$log"; then
    echo "No line of the attempt log matched the failure pattern; last $FALLBACK_TAIL_LINES lines:"
    tail -n "$FALLBACK_TAIL_LINES" -- "$log"
  fi

  if [[ -z $plugin_id || -z $plugin_version ]]; then
    echo "The Gradle error names no plugin id and version; skipping the repository probes."
  else
    local marker entry name base
    marker="$plugin_id.gradle.plugin"
    for entry in "${PLUGIN_REPOSITORIES[@]}"; do
      name=${entry%%|*}
      base=${entry#*|}
      printf '%s: ' "$name"
      curl -sS -o /dev/null -w '%{http_code} %{time_total}s %{url_effective}\n' \
        --max-time "$PROBE_TIMEOUT_SECONDS" \
        "$base/${plugin_id//.//}/$marker/$plugin_version/$marker-$plugin_version.pom" || true
    done
  fi
  echo "::endgroup::"
}

cd "$repo_root"
for ((attempt = 1; attempt <= MAX_ATTEMPTS; attempt++)); do
  log="$log_dir/attempt-$attempt.log"
  echo "Resolving Gradle plugins, attempt $attempt of $MAX_ATTEMPTS (log: $log)"
  if "$gradle_bin" --project-dir android --no-daemon --console=plain --info help >"$log" 2>&1; then
    if ((attempt > 1)); then
      echo "::warning::Gradle plugin resolution needed $attempt attempts (#1451); see the diagnostics above"
    fi
    exit 0
  fi

  echo "Attempt $attempt failed."
  diagnose "$log"
  if ((attempt < MAX_ATTEMPTS)); then
    pause=${RETRY_PAUSES[attempt - 1]}
    echo "Retrying in ${pause}s."
    sleep "$pause"
  fi
done

echo "Gradle plugin resolution failed after $MAX_ATTEMPTS attempts; logs are in $log_dir" >&2
exit 1
