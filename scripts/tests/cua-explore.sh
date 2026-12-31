#!/usr/bin/env bash
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$repo_root"

# A suite that is not listed below never runs, and nothing says so: the 0.73
# oracle tests sat unlisted until a later review noticed. Every test file in this
# directory must therefore appear as an invocation in this script.
for suite in scripts/tests/cua-explore.py scripts/tests/cua-explore-*.py; do
  if ! grep -qxF "python3 $suite" "${BASH_SOURCE[0]}"; then
    echo "$suite is not run by ${BASH_SOURCE[0]}" >&2
    exit 1
  fi
done

python3 scripts/tests/cua-explore.py
python3 scripts/tests/cua-explore-fixture-audio.py
python3 scripts/tests/cua-explore-driver-timing.py
python3 scripts/tests/cua-explore-ux-oracles.py
python3 scripts/tests/cua-explore-review.py
python3 scripts/tests/cua-explore-audit-adversarial.py
python3 scripts/tests/cua-explore-hover.py
python3 scripts/tests/cua-explore-hover-driver.py
python3 scripts/tests/cua-explore-hover-sweep.py
python3 scripts/tests/cua-explore-agent.py
python3 scripts/tests/cua-explore-readiness.py
python3 scripts/tests/cua-explore-hover-probe.py
python3 scripts/tests/cua-explore-geometry.py
python3 scripts/tests/cua-explore-real-snapshot.py
python3 scripts/tests/cua-explore-click-probe.py
python3 scripts/tests/cua-explore-fixture-integrity.py
python3 scripts/tests/cua-explore-target-resolution.py
python3 scripts/tests/cua-explore-driver-contract.py
python3 scripts/tests/cua-explore-raw-input.py
python3 scripts/tests/cua-explore-input-routing.py
python3 scripts/tests/cua-explore-capture-degradation.py
python3 scripts/tests/cua-explore-stall-attribution.py
python3 scripts/tests/cua-explore-timing-feedback.py
python3 scripts/tests/cua-explore-window.py
python3 scripts/tests/cua-explore-outcome.py
python3 scripts/tests/cua-explore-aggregate.py
python3 scripts/tests/cua-explore-search-results.py
python3 scripts/tests/cua-explore-section-handles.py
python3 scripts/tests/cua-explore-deck-audits.py
python3 scripts/tests/cua-explore-batch-sort-audits.py
python3 scripts/tests/cua-explore-oracles-073.py
python3 scripts/cua-explore/protocol.py validate-mission \
  scripts/cua-explore/missions/first-time-exploration.json >/dev/null

runner=scripts/cua-explore/run.sh
if [[ ! -x $runner ]]; then
  echo "$runner must exist and be executable" >&2
  exit 1
fi
agent=scripts/cua-explore/agents/reprise_ux_agent.py
if [[ ! -x $agent ]]; then
  echo "$agent must exist and be executable" >&2
  exit 1
fi
if ! rg --quiet --fixed-strings -- '--agent-command-json' scripts/cua-explore/README.md || \
   ! rg --quiet --fixed-strings 'agents/reprise_ux_agent.py' scripts/cua-explore/README.md; then
  echo "exploratory README must document the bundled reasoning agent command" >&2
  exit 1
fi
help=$($runner --help)
for phrase in "opt-in" "not ordinary CI" "fresh output" "100,000" "512" "--hover-smoke" "--gtk-animations"; do
  if [[ $help != *"$phrase"* ]]; then
    echo "exploratory runner help must mention: $phrase" >&2
    exit 1
  fi
done
missions=$($runner --list-missions)
for mission in first-time-exploration hover-affordance-sweep large-library-stress offline-recovery section-search-isolation pointer-layout-reachability; do
  if ! rg --quiet --fixed-strings --line-regexp "$mission" <<<"$missions"; then
    echo "exploratory runner must list mission: $mission" >&2
    exit 1
  fi
done
$runner --validate-only \
  scripts/cua-explore/missions/large-library-stress.json >/dev/null
if $runner scripts/cua-explore/missions/large-library-stress.json \
  /tmp/reprise-cua-explore-must-not-exist; then
  echo "large-library stress must require an external reasoning agent" >&2
  exit 1
fi
if [[ -e /tmp/reprise-cua-explore-must-not-exist ]]; then
  echo "agent preflight must fail before creating evidence" >&2
  exit 1
fi

for required in \
  'source "$repo_root/scripts/cua-common/session.sh"' \
  'cua_common_start_display' \
  'cua_common_exec_private' \
  'REPRISE_AUDIO_SINK=fakesink' \
  'GDK_BACKEND=x11' \
  'WAYLAND_DISPLAY=' \
  'XDG_RUNTIME_DIR="$runtime_dir"' \
  'XDG_DATA_HOME=' \
  'XDG_CACHE_HOME=' \
  'XDG_STATE_HOME="$root_profile/state"'; do
  if ! rg --quiet --fixed-strings "$required" "$runner" scripts/cua-common/session.sh; then
    echo "exploratory runner is missing isolation contract: $required" >&2
    exit 1
  fi
done
for required in \
  'REPRISE_CUA_SCRATCH_BASE:-$HOME/.cache/reprise-scratch' \
  'complete-workload' \
  'verified workload checkpoints'; do
  if ! rg --quiet --fixed-strings "$required" "$runner" scripts/cua-explore; then
    echo "exploratory runner is missing reviewed workload contract: $required" >&2
    exit 1
  fi
done
if rg --quiet --fixed-strings '/tmp/reprise-cua-explore-run' "$runner"; then
  echo "large generated profiles must not use the RAM-backed /tmp scratch" >&2
  exit 1
fi
validate_base_line=$(rg -n --fixed-strings 'fixtures.py" validate-base' "$runner" | cut -d: -f1)
create_base_line=$(rg -n --fixed-strings 'mkdir -p "$scratch_base"' "$runner" | cut -d: -f1)
if [[ -z $validate_base_line || -z $create_base_line || $validate_base_line -ge $create_base_line ]]; then
  echo "scratch base must be validated before the runner creates it" >&2
  exit 1
fi

for required in 'unshare' '--map-current-user' '--net'; do
  if ! rg --quiet --fixed-strings -- "$required" "$runner" scripts/cua-explore/runner.py; then
    echo "exploratory app must use a private network namespace: $required" >&2
    exit 1
  fi
done
# Mapping the app to root breaks D-Bus EXTERNAL authentication against the
# user-owned private session bus.
if rg --quiet --fixed-strings -- '--map-root-user' "$runner" scripts/cua-explore/runner.py; then
  echo "exploratory app must not map root inside its network namespace" >&2
  exit 1
fi
# Unprivileged user namespaces are switched off on plenty of hardened hosts and
# in plenty of containers, and this script now runs in the merge gate — and so on
# every `git push` through the pre-push hook. An unguarded probe would fail those
# pushes, and the CI container, for a reason that has nothing to do with what was
# pushed. Both probes below need a working namespace, so the capability is
# established once here rather than re-derived per probe: asking only whether the
# D-Bus tools exist let the second probe run where the first had already given up.
if command -v unshare >/dev/null &&
  unshare --user --map-current-user --net true >/dev/null 2>&1; then
  user_namespaces=true
else
  user_namespaces=false
fi

if [[ $user_namespaces == true ]]; then
  host_network=$(readlink /proc/self/ns/net)
  private_network=$(unshare --user --map-current-user --net readlink /proc/self/ns/net)
  if [[ $host_network == "$private_network" ]]; then
    echo "exploratory app network namespace must differ from the host" >&2
    exit 1
  fi
else
  echo "skipping exploratory namespace probe: unprivileged user namespaces unavailable"
fi

if [[ $user_namespaces != true ]]; then
  echo "skipping exploratory namespace D-Bus probe: unprivileged user namespaces unavailable"
elif ! command -v dbus-run-session >/dev/null || ! command -v dbus-send >/dev/null; then
  echo "skipping exploratory namespace D-Bus probe: dbus-run-session or dbus-send missing"
elif ! timeout 20 dbus-run-session -- unshare --user --map-current-user --net \
  dbus-send --session --print-reply --dest=org.freedesktop.DBus \
  /org/freedesktop/DBus org.freedesktop.DBus.ListNames >/dev/null; then
  echo "exploratory app namespace must retain private session-bus access" >&2
  exit 1
fi

# The third pattern is the behaviour, not the spelling: the stub root has to be
# prepended to the inherited XDG_DATA_DIRS. Whether that lands in the
# environment directly or by way of a local variable is the caller's business —
# asserting the assignment itself is what made this check go stale once already.
for required in \
  'org.freedesktop.secrets' \
  'org.freedesktop.impl.portal.Secret'; do
  if ! rg --quiet --fixed-strings "$required" scripts/cua-common/session.sh; then
    echo "private session must neutralise the secret service: $required" >&2
    exit 1
  fi
done

# The prepend itself, and on a line that assigns something. A bare text search
# for the same characters passes on a comment that merely quotes them, which
# would let the neutralisation be removed while this check stayed green.
if ! rg --quiet '^[^#]*="\$stub_root:\$\{XDG_DATA_DIRS' scripts/cua-common/session.sh; then
  echo "private session must prepend the stub root to XDG_DATA_DIRS" >&2
  exit 1
fi
# cua-driver 0.88 takes an empty WAYLAND_DISPLAY for a Wayland session and then
# refuses every foreground click on the private X11 display. The daemon must
# start without the variable.
daemon_probe=$(mktemp -d)
cat >"$daemon_probe/driver" <<'EOF'
#!/usr/bin/env bash
if [[ $1 == serve ]]; then
  echo "WAYLAND_DISPLAY ${WAYLAND_DISPLAY+is set}" >"$DAEMON_PROBE_FILE"
fi
EOF
chmod +x "$daemon_probe/driver"
(
  export WAYLAND_DISPLAY="" DAEMON_PROBE_FILE="$daemon_probe/seen"
  export CUA_DRIVER_BIN="$daemon_probe/driver" CUA_DRIVER_SOCKET="$daemon_probe/socket"
  source scripts/cua-common/session.sh
  cua_driver() { "$CUA_DRIVER_BIN" "$@"; }
  cua_common_start_daemon "$daemon_probe" probe
  wait "$CUA_COMMON_DAEMON_PID"
)
daemon_saw=$(<"$daemon_probe/seen")
rm -r -- "$daemon_probe"
if [[ $daemon_saw != "WAYLAND_DISPLAY " ]]; then
  echo "cua-driver daemon must start without WAYLAND_DISPLAY: $daemon_saw" >&2
  exit 1
fi

# The stub must make activation fail immediately instead of waiting out the
# bus timeout. Measured on a developer host: 25s without it, 18ms with it.
stub_root=$(mktemp -d)
mkdir -p "$stub_root/dbus-1/services"
printf '[D-BUS Service]\nName=org.freedesktop.secrets\nExec=/bin/false\n' \
  >"$stub_root/dbus-1/services/org.freedesktop.secrets.service"
secrets_started=$(date +%s%N)
XDG_DATA_DIRS="$stub_root:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}" \
  timeout 30 dbus-run-session -- dbus-send --session --print-reply \
  --dest=org.freedesktop.secrets /org/freedesktop/secrets \
  org.freedesktop.DBus.Peer.Ping >/dev/null 2>&1 || true
secrets_elapsed=$(( ($(date +%s%N) - secrets_started) / 1000000 ))
rm -rf "$stub_root"
if (( secrets_elapsed > 5000 )); then
  echo "secret-service stub must fail fast, took ${secrets_elapsed}ms" >&2
  exit 1
fi
echo "secret-service activation fails in ${secrets_elapsed}ms with the stub"

if rg --quiet --fixed-strings 'cua-explore' .github/workflows; then
  echo "exploratory UX runs must stay out of ordinary CI workflows" >&2
  exit 1
fi

if python3 scripts/cua-explore/protocol.py validate-action \
  scripts/cua-explore/missions/first-time-exploration.json <<'EOF'
{"schema_version":1,"state_id":"stale","kind":"shell","command":"rm -rf /"}
EOF
then
  echo "exploratory action gateway must reject arbitrary shell commands" >&2
  exit 1
fi

echo "CUA exploratory QA contract passed"
