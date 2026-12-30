#!/usr/bin/env bash
# Resolves the Android build's Gradle plugins up front, retrying a flaky fetch (#1451).
#
# On a cold Gradle cache, plugin resolution intermittently fails within seconds
# with "Plugin [id: ...] was not found", and that line names no HTTP status.
# Each attempt here runs `gradlew help --info` into a file, so the job log stays
# short. A failed attempt prints Gradle's own failure block, a bounded excerpt of
# that file and one curl probe per plugin repository, so the next occurrence
# shows which repository answered what. A retry that succeeds still raises a
# ::warning:: annotation.
#
# Maven Central answers HTTP 429 to a cold release build, and Gradle does not
# fall through to the plugin portal on a 429. android/settings.gradle.kts asks
# Google's mirror of Maven Central first, so Central only sees what the mirror
# lacks. A 429, seen in the --info log or
# in a probe, is therefore retried with longer, escalating pauses (and a
# Retry-After the probe saw, capped), for more attempts than any other failure.
# Every other failure keeps three attempts with short pauses.
#
# Usage: scripts/resolve-gradle-plugins.sh
# REPRISE_GRADLE_BIN overrides the wrapper. The test puts a stub gradlew, curl
# and sleep in front of the real ones (scripts/tests/resolve-gradle-plugins.sh).
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
gradle_bin=${REPRISE_GRADLE_BIN:-"$repo_root/android/gradlew"}

readonly MAX_ATTEMPTS=3
readonly RETRY_PAUSES=(10 30)
# One pause per retry after an HTTP 429: 390 s in all, inside every job timeout.
readonly RATE_LIMIT_PAUSES=(30 60 120 180)
readonly RATE_LIMIT_PAUSE_CAP_SECONDS=180
readonly EXCERPT_LINES=80
readonly FAILURE_BLOCK_LINES=30
readonly PROBE_TIMEOUT_SECONDS=20
readonly FALLBACK_TAIL_LINES=40
readonly BUILD_FILE="$repo_root/android/build.gradle.kts"
# The repositories of android/settings.gradle.kts pluginManagement, in order.
readonly PLUGIN_REPOSITORIES=(
  "Google|https://dl.google.com/dl/android/maven2"
  "Maven Central mirror|https://maven-central.storage-download.googleapis.com/maven2"
  "MavenRepo|https://repo.maven.apache.org/maven2"
  "Gradle Central Plugin Repository|https://plugins.gradle.org/m2"
)
readonly MAVEN_CENTRAL_URL_PATTERN='https://repo[.]maven[.]apache[.]org/[^] )]+'
readonly FAILURE_PATTERN='HTTP/[0-9.]+ [0-9]{3}|HTTP (GET|HEAD)|status code|Could not|Failed to|timed out|Resource missing'
readonly RATE_LIMIT_PATTERN='HTTP 429|HTTP/[0-9.]+ 429|status code 429|Too Many Requests'
# Google answers 404 for every plugin it does not host, one line per artifact,
# which floods the excerpt (run 47495924018) and says nothing.
readonly GOOGLE_MISSING_PATTERN='Resource missing.*https://dl[.]google[.]com/'

log_dir=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/gradle-plugin-resolution.XXXXXX")
header_file="$log_dir/probe-headers.txt"

# Set by diagnose(): 1 when the log or a probe saw HTTP 429, and the probe's
# Retry-After in whole seconds (empty when absent or not a plain integer).
rate_limited=0
retry_after=""

# Prints the plugin id and version from Gradle's "Plugin [id: 'x', version: 'y'"
# error line, space separated, or nothing when the log has no such line.
failed_plugin() {
  sed -n -E "s/.*Plugin \[id: '([^']+)', version: '([^']+)'.*/\1 \2/p" "$1" | head -n 1
}

# Prints "id version" for each plugin declared as id("x") version "y" in the
# root build file: the probe targets when the log names none.
declared_plugins() {
  sed -n -E 's/.*id\("([^"]+)"\)[[:space:]]+version[[:space:]]+"([^"]+)".*/\1 \2/p' "$BUILD_FILE"
}

# Probes one URL, prints "<label>: <status> <seconds> <url>", and records a 429
# and its Retry-After. A failed curl prints its own error and counts as no answer.
probe() {
  local label=$1 url=$2 status
  printf '%s: ' "$label"
  if status=$(curl -sS -o /dev/null -D "$header_file" \
    -w '%{http_code} %{time_total}s %{url_effective}\n' \
    --max-time "$PROBE_TIMEOUT_SECONDS" "$url"); then
    echo "$status"
  else
    echo "no answer for $url"
    return 0
  fi
  if [[ $status == 429\ * ]]; then
    rate_limited=1
    local seconds
    seconds=$(tr -d '\r' <"$header_file" | sed -n -E 's/^[Rr]etry-[Aa]fter:[[:space:]]*([0-9]+)[[:space:]]*$/\1/p' | head -n 1)
    if [[ -n $seconds ]]; then
      retry_after=$seconds
      echo "  Retry-After: ${seconds}s"
    fi
  fi
}

probe_plugin() {
  local plugin_id=$1 plugin_version=$2 entry marker
  marker="$plugin_id.gradle.plugin"
  for entry in "${PLUGIN_REPOSITORIES[@]}"; do
    probe "${entry%%|*}" "${entry#*|}/${plugin_id//.//}/$marker/$plugin_version/$marker-$plugin_version.pom"
  done
}

diagnose() {
  local log=$1
  local plugin_id plugin_version pattern=$FAILURE_PATTERN
  rate_limited=0
  retry_after=""
  if grep -E -q -- "$RATE_LIMIT_PATTERN" "$log"; then
    rate_limited=1
  fi
  read -r plugin_id plugin_version < <(failed_plugin "$log") || true

  if [[ -n $plugin_id ]]; then
    pattern="$pattern|$(printf '%s' "$plugin_id" | sed 's/[.]/[.]/g')"
  fi
  echo "::group::Gradle plugin resolution diagnostics (full log: $log)"
  sed -n '/^\* What went wrong:/,/^\* Try:/p' "$log" | head -n "$FAILURE_BLOCK_LINES" || true

  local google_missing excerpt
  google_missing=$(grep -E -c -- "$GOOGLE_MISSING_PATTERN" "$log" || true)
  excerpt=$(grep -E -- "$pattern" "$log" | grep -E -v -- "$GOOGLE_MISSING_PATTERN" | head -n "$EXCERPT_LINES" || true)
  if [[ -n $excerpt ]]; then
    printf '%s\n' "$excerpt"
    echo "(${google_missing:-0} 'Resource missing' lines for dl.google.com left out)"
  else
    echo "No line of the attempt log matched the failure pattern; last $FALLBACK_TAIL_LINES lines:"
    tail -n "$FALLBACK_TAIL_LINES" -- "$log"
  fi

  if [[ -n $plugin_id && -n $plugin_version ]]; then
    probe_plugin "$plugin_id" "$plugin_version"
  else
    echo "The Gradle error names no plugin id and version; probing the plugins declared in $BUILD_FILE."
    local declared_id declared_version
    while read -r declared_id declared_version; do
      echo "Plugin $declared_id $declared_version"
      probe_plugin "$declared_id" "$declared_version"
    done < <(declared_plugins)
  fi

  # An artifact Maven Central is said to lack: shows whether it answers 404 or 429.
  local central_url
  central_url=$(grep -E -- 'Resource missing|HTTP [0-9]{3}|Failed to get resource' "$log" |
    grep -E -o -- "$MAVEN_CENTRAL_URL_PATTERN" | head -n 1 || true)
  if [[ -n $central_url ]]; then
    probe "Maven Central, first URL the log names" "$central_url"
  fi
  echo "::endgroup::"
}

cd "$repo_root"
attempt=1
other_failures=0
rate_limit_failures=0
while true; do
  log="$log_dir/attempt-$attempt.log"
  echo "Resolving Gradle plugins, attempt $attempt (log: $log)"
  if "$gradle_bin" --project-dir android --no-daemon --console=plain --info help >"$log" 2>&1; then
    if ((attempt > 1)); then
      echo "::warning::Gradle plugin resolution needed $attempt attempts (#1451); see the diagnostics above"
    fi
    exit 0
  fi

  echo "Attempt $attempt failed."
  diagnose "$log"
  if ((rate_limited)); then
    if ((rate_limit_failures >= ${#RATE_LIMIT_PAUSES[@]})); then
      break
    fi
    pause=${RATE_LIMIT_PAUSES[rate_limit_failures]}
    rate_limit_failures=$((rate_limit_failures + 1))
    if [[ -n $retry_after ]]; then
      # 10# keeps a leading zero from reading as octal.
      advised=$((10#$retry_after))
      if ((advised > RATE_LIMIT_PAUSE_CAP_SECONDS)); then
        advised=$RATE_LIMIT_PAUSE_CAP_SECONDS
      fi
      if ((advised > pause)); then
        pause=$advised
      fi
    fi
    echo "A repository answered HTTP 429 (rate limit); retrying in ${pause}s."
  else
    other_failures=$((other_failures + 1))
    if ((other_failures >= MAX_ATTEMPTS)); then
      break
    fi
    pause=${RETRY_PAUSES[other_failures - 1]}
    echo "Retrying in ${pause}s."
  fi
  sleep "$pause"
  attempt=$((attempt + 1))
done

echo "Gradle plugin resolution failed after $attempt attempts; logs are in $log_dir" >&2
exit 1
