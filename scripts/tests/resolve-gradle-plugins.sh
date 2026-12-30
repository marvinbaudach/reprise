#!/usr/bin/env bash
# Proves scripts/resolve-gradle-plugins.sh retries as #1451 needs, with no network:
#
#   * an HTTP 429 in the Gradle log is retried up to four times, with pauses of
#     30, 60, 120 and 180 s, where any other failure gets three attempts with
#     pauses of 10 and 30 s;
#   * a Retry-After the probe saw lengthens a pause, and a huge one is capped;
#   * a 429 only the probe saw (the log names no status) is still a rate limit;
#   * a retry that succeeds exits 0 and raises the warning annotation;
#   * a log flooded with Google "Resource missing" lines, naming no plugin, still
#     shows Gradle's failure block and probes the plugins of android/build.gradle.kts.
#
# The script runs for real. A stub gradlew replays a canned log, and stub curl and
# sleep stand in for the network and the clock; the stubs sit first on PATH.
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

die() {
  echo "resolve-gradle-plugins test failed: $1" >&2
  shift
  for line in "$@"; do
    echo "$line" >&2
  done
  exit 1
}

mkdir -p "$scratch/bin"
cat >"$scratch/bin/gradlew" <<'STUB'
#!/usr/bin/env bash
# Fails STUB_FAILURES times with the canned log, then succeeds.
calls=$(($(cat "$STUB_DIR/gradle-calls" 2>/dev/null || echo 0) + 1))
echo "$calls" >"$STUB_DIR/gradle-calls"
if ((calls > STUB_FAILURES)); then
  exit 0
fi
cat "$STUB_DIR/gradle.log"
exit 1
STUB
cat >"$scratch/bin/curl" <<'STUB'
#!/usr/bin/env bash
# Answers STUB_MAVEN_CODE for Maven Central and 404 for everything else.
headers="" url=""
while (($#)); do
  case $1 in
    -D) headers=$2; shift ;;
    -o | -w | --max-time) shift ;;
    -*) ;;
    *) url=$1 ;;
  esac
  shift
done
code=404
printf 'HTTP/2 404\r\n\r\n' >"$headers"
if [[ $url == https://repo.maven.apache.org/* ]]; then
  code=${STUB_MAVEN_CODE:-404}
  printf 'HTTP/2 %s\r\n' "$code" >"$headers"
  if [[ -n ${STUB_RETRY_AFTER:-} ]]; then
    printf 'Retry-After: %s\r\n' "$STUB_RETRY_AFTER" >>"$headers"
  fi
  printf '\r\n' >>"$headers"
fi
echo "$url" >>"$STUB_DIR/curl-urls"
printf '%s 0.01s %s\n' "$code" "$url"
STUB
cat >"$scratch/bin/sleep" <<'STUB'
#!/usr/bin/env bash
echo "$1" >>"$STUB_DIR/pauses"
STUB
chmod +x "$scratch/bin/gradlew" "$scratch/bin/curl" "$scratch/bin/sleep"

compose_url=https://repo.maven.apache.org/maven2/org/jetbrains/kotlin/plugin/compose/org.jetbrains.kotlin.plugin.compose.gradle.plugin/2.4.21/org.jetbrains.kotlin.plugin.compose.gradle.plugin-2.4.21.pom

# Gradle logs mirroring the three failures seen in CI.
rate_limit_log() {
  for _ in 1 2 3 4 5; do
    echo "Failed to get resource: GET. [HTTP 429: $compose_url)]"
  done
  echo "Plugin [id: 'org.jetbrains.kotlin.plugin.compose', version: '2.4.21', apply: false] was not found in any of the following sources:"
}
unclassified_log() {
  echo "Resolved plugin [id: 'org.jetbrains.kotlin.plugin.compose', version: '2.4.21', apply: false]"
  echo "Plugin [id: 'org.jetbrains.kotlin.plugin.compose', version: '2.4.21', apply: false] was not found in any of the following sources:"
}
flooded_log() {
  for i in $(seq 1 120); do
    echo "Resource missing. [HTTP GET: https://dl.google.com/dl/android/maven2/org/example/lib$i/1.0/lib$i-1.0.pom]"
  done
  echo "Resource missing. [HTTP GET: https://repo.maven.apache.org/maven2/com/google/jimfs/jimfs/1.1/jimfs-1.1.pom]"
  echo "FAILURE: Build failed with an exception."
  echo "* What went wrong:"
  echo "A problem occurred configuring root project 'reprise-spike'."
  echo "* Try:"
  echo "> Run with --stacktrace option to get the stack trace."
}

# run_case <name> <failures> <log function> [env assignments...]
# Leaves the output in $out, the exit code in $code, the pauses in $pauses and
# the number of Gradle runs in $calls.
run_case() {
  local name=$1 failures=$2 log_fn=$3
  shift 3
  local dir="$scratch/$name"
  mkdir -p "$dir"
  "$log_fn" >"$dir/gradle.log"
  : >"$dir/pauses"
  code=0
  env "$@" STUB_DIR="$dir" STUB_FAILURES="$failures" REPRISE_GRADLE_BIN="$scratch/bin/gradlew" \
    RUNNER_TEMP="$dir" PATH="$scratch/bin:$PATH" \
    "$repo_root/scripts/resolve-gradle-plugins.sh" >"$dir/out" 2>&1 || code=$?
  out=$(cat "$dir/out")
  pauses=$(tr '\n' ' ' <"$dir/pauses")
  calls=$(cat "$dir/gradle-calls")
  curl_urls=$(cat "$dir/curl-urls" 2>/dev/null || true)
}

expect() {
  local name=$1 want_code=$2 want_pauses=$3 want_calls=$4
  [[ $code -eq $want_code ]] || die "$name: exit $code, wanted $want_code" "$out"
  [[ $pauses == "$want_pauses" ]] || die "$name: pauses '$pauses', wanted '$want_pauses'" "$out"
  [[ $calls -eq $want_calls ]] || die "$name: $calls Gradle runs, wanted $want_calls" "$out"
}

expect_output() {
  [[ $out == *"$2"* ]] || die "$1: output lacks '$2'" "$out"
}

run_case rate-limited 99 rate_limit_log STUB_MAVEN_CODE=429
expect rate-limited 1 "30 60 120 180 " 5
expect_output rate-limited "A repository answered HTTP 429"
expect_output rate-limited "MavenRepo: 429 0.01s $compose_url"

run_case retry-after 99 rate_limit_log STUB_MAVEN_CODE=429 STUB_RETRY_AFTER=100
expect retry-after 1 "100 100 120 180 " 5
expect_output retry-after "Retry-After: 100s"

run_case retry-after-capped 99 rate_limit_log STUB_MAVEN_CODE=429 STUB_RETRY_AFTER=86400
expect retry-after-capped 1 "180 180 180 180 " 5

run_case retry-after-ignored 99 rate_limit_log STUB_MAVEN_CODE=429 'STUB_RETRY_AFTER=Wed, 21 Oct 2026 07:28:00 GMT'
expect retry-after-ignored 1 "30 60 120 180 " 5

run_case probe-only 99 unclassified_log STUB_MAVEN_CODE=429
expect probe-only 1 "30 60 120 180 " 5

run_case log-only 99 rate_limit_log STUB_MAVEN_CODE=404
expect log-only 1 "30 60 120 180 " 5

run_case other-failure 99 unclassified_log STUB_MAVEN_CODE=404
expect other-failure 1 "10 30 " 3
[[ $out != *"HTTP 429"* ]] || die "other-failure: reported a 429" "$out"

run_case recovers 2 rate_limit_log STUB_MAVEN_CODE=429
expect recovers 0 "30 60 " 3
expect_output recovers "::warning::Gradle plugin resolution needed 3 attempts (#1451)"

run_case first-try 0 rate_limit_log
expect first-try 0 "" 1
[[ $out != *"::warning::"* ]] || die "first-try: raised the warning" "$out"

# The flooded log names no plugin: Gradle's failure block must still print, the
# 120 Google lines must not, and the plugins of android/build.gradle.kts get probed.
run_case flooded 99 flooded_log
expect flooded 1 "10 30 " 3
expect_output flooded "A problem occurred configuring root project"
expect_output flooded "(120 'Resource missing' lines for dl.google.com left out)"
expect_output flooded "jimfs-1.1.pom"
[[ $out != *"lib7-1.0.pom"* ]] || die "flooded: printed a Google 'Resource missing' line" "$out"
mapfile -t declared < <(sed -n -E 's/.*id\("([^"]+)"\)[[:space:]]+version[[:space:]]+"([^"]+)".*/\1 \2/p' \
  "$repo_root/android/build.gradle.kts")
[[ ${#declared[@]} -ge 1 ]] || die "android/build.gradle.kts declares no plugin to probe"
for entry in "${declared[@]}"; do
  plugin_id=${entry% *}
  plugin_version=${entry#* }
  marker="$plugin_id.gradle.plugin"
  want="https://repo.maven.apache.org/maven2/${plugin_id//.//}/$marker/$plugin_version/$marker-$plugin_version.pom"
  grep -qxF "$want" <<<"$curl_urls" || die "flooded: no probe of $want" "$curl_urls"
done
grep -qxF "https://repo.maven.apache.org/maven2/com/google/jimfs/jimfs/1.1/jimfs-1.1.pom" <<<"$curl_urls" ||
  die "flooded: the Maven Central URL named by the log was not probed" "$curl_urls"

# Central rate-limits CI, and Gradle stops at a 429, so the mirror has to stand
# before every mavenCentral() in the settings, and the probes have to cover it.
mirror=https://maven-central.storage-download.googleapis.com/maven2
settings="$repo_root/android/settings.gradle.kts"
unmirrored=$(awk -v mirror="maven(\"$mirror\")" '
  index($0, mirror) { mirrored = 1; next }
  /^[[:space:]]*mavenCentral\(\)/ { seen++; if (!mirrored) print NR; mirrored = 0 }
  END { if (seen < 2) print "only " seen + 0 " mavenCentral() lines" }
' "$settings")
[[ -z $unmirrored ]] || die "settings.gradle.kts: mavenCentral() without the mirror before it" "$unmirrored"
grep -qF "$mirror/" <<<"$curl_urls" || die "flooded: no probe of the Maven Central mirror" "$curl_urls"

echo "resolve-gradle-plugins tests passed"
