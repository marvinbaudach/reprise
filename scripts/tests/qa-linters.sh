#!/usr/bin/env bash
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$repo_root"

require_executable() {
  local path=$1
  if [[ ! -x "$path" ]]; then
    echo "$path must exist and be executable" >&2
    exit 1
  fi
}

require_pattern() {
  local pattern=$1
  local path=$2
  if ! rg --quiet "$pattern" "$path"; then
    echo "$path must contain policy pattern: $pattern" >&2
    exit 1
  fi
}

reject_pattern() {
  local pattern=$1
  local path=$2
  if rg --quiet -- "$pattern" "$path"; then
    echo "$path must not contain obsolete policy pattern: $pattern" >&2
    exit 1
  fi
}

# The display runner builds with the selection of the merge gate's "Workspace
# tests" line, so that inside the gate the build is a no-op and no second set of
# cargo features is compiled. Pinning the runner's text alone would let the two
# drift apart silently; this compares them. Both sides must be non-empty, or two
# failed extractions would compare equal and prove nothing.
verify_display_runner_selection() {
  local gate_selection runner_selection
  gate_selection=$(awk '
    /^gate "Workspace tests"/ { collecting = 1 }
    collecting { text = text " " $0; if ($0 !~ /\\$/) { exit } }
    END {
      sub(/.*cargo test /, "", text)
      gsub(/[ \t]+/, " ", text)
      sub(/^ /, "", text)
      sub(/ $/, "", text)
      print text
    }' scripts/check-merge-readiness.sh)
  runner_selection=$(sed -n 's/^workspace_test_selection=(\(.*\))$/\1/p' \
    scripts/check-display-tests.sh)
  if [[ -z $gate_selection || -z $runner_selection ]]; then
    echo "display runner selection check found no selection to compare" \
      "(gate: '$gate_selection', runner: '$runner_selection')" >&2
    exit 1
  fi
  if [[ $gate_selection != "$runner_selection" ]]; then
    echo "scripts/check-display-tests.sh builds with '$runner_selection' but the" \
      "\"Workspace tests\" gate runs 'cargo test $gate_selection'; keep them equal" >&2
    exit 1
  fi
}

verify_workflow_run_block_indentation() {
  local scratch_root actual_dir expected_dir
  scratch_root=$(mktemp -d)
  actual_dir="$scratch_root/actual"
  expected_dir="$scratch_root/expected"
  mkdir "$actual_dir" "$expected_dir"

  printf '%s\n' \
    'jobs:' \
    '  one:' \
    '    steps:' \
    '      - name: One extra space' \
    '        run: |' \
    '         echo one' \
    '' \
    '           if true; then' \
    '             echo nested' \
    '           fi' >"$scratch_root/one.yml"
  printf '%s\n' \
    'jobs:' \
    '  four:' \
    '    steps:' \
    '      - name: Four extra spaces' \
    '        run: |' \
    '            echo four' \
    '              echo indented' >"$scratch_root/four.yml"

  awk -v output_dir="$actual_dir" -v workflow_name=one.yml \
    -f scripts/lib/extract-workflow-run-blocks.awk "$scratch_root/one.yml"
  awk -v output_dir="$actual_dir" -v workflow_name=four.yml \
    -f scripts/lib/extract-workflow-run-blocks.awk "$scratch_root/four.yml"
  printf '%s\n' '#!/usr/bin/env bash' 'echo one' '' '  if true; then' \
    '    echo nested' '  fi' >"$expected_dir/one.yml.run-5.sh"
  printf '%s\n' '#!/usr/bin/env bash' 'echo four' '  echo indented' \
    >"$expected_dir/four.yml.run-5.sh"

  diff --recursive --unified "$expected_dir" "$actual_dir"
  rm -rf "$scratch_root"
}

require_pattern_order() {
  local before=$1
  local after=$2
  local path=$3
  local before_line after_line
  before_line=$(rg --line-number --max-count 1 "$before" "$path" | cut -d: -f1 || true)
  after_line=$(rg --line-number --max-count 1 "$after" "$path" | cut -d: -f1 || true)
  if [[ -z $before_line || -z $after_line || $before_line -ge $after_line ]]; then
    echo "$path must place $before before $after" >&2
    exit 1
  fi
}

require_executable scripts/check-architecture.sh
require_executable scripts/check-crate-layers.sh
require_executable scripts/check-shell.sh
[[ -f scripts/lib/extract-workflow-run-blocks.awk ]] || {
  echo "scripts/lib/extract-workflow-run-blocks.awk must exist" >&2
  exit 1
}
verify_workflow_run_block_indentation
require_pattern "git ls-files -z '.github/workflows/\*.yml'" scripts/check-shell.sh
require_pattern 'workflow_run_blocks' scripts/check-shell.sh
require_executable scripts/check-frontend-thinness.sh
require_executable scripts/check-accessibility-semantics.sh
require_executable scripts/check-input-parity.sh
require_executable scripts/check-listen-report-parity.sh
require_executable scripts/check-motion-tokens.sh
require_executable scripts/check-newest-clippy.sh
require_executable scripts/check-root-tests.sh
require_executable scripts/check-android-theme.sh
require_executable scripts/check-merge-readiness.sh
require_executable scripts/check-project-quality.sh
require_executable scripts/check-flatpak-cargo-sources.sh
require_executable scripts/check-release-metadata.sh
require_executable scripts/install-git-hooks.sh
require_executable scripts/update-catalogs.sh
require_executable scripts/performance-baseline.sh
require_executable scripts/performance-compare.sh
require_executable scripts/performance-query-compare.sh
require_executable scripts/performance-runtime-baseline.sh
require_executable scripts/cua-e2e/run.sh
require_executable scripts/tests/cua-e2e.sh
require_executable scripts/tests/motion-tokens.sh
require_executable scripts/tests/performance-baseline.sh
require_executable scripts/tests/performance-compare.sh
require_executable scripts/tests/performance-query-compare.sh
require_executable scripts/tests/performance-runtime-baseline.sh
require_executable scripts/tests/readme-showcase.sh
require_executable scripts/tests/accessibility-semantics.sh
require_executable scripts/tests/input-parity.sh
require_executable scripts/tests/android-theme.sh
require_executable scripts/tests/shared-literal-comment-stripping.sh
require_executable scripts/tests/duration-format-parity.sh
require_executable scripts/tests/msrv.sh
require_executable scripts/tests/resolve-gradle-plugins.sh
require_executable scripts/tests/android-build-reproducible.sh
require_executable scripts/tests/github-flow.sh
require_executable .github/tests/flatpak-cargo-sources.sh
require_executable .github/tests/dependabot-flatpak-sources.sh
require_executable .github/tests/ci-cache-writes.sh
require_executable scripts/tests/project-quality.sh
require_executable scripts/tests/weekly-portfolio-sync.sh
require_executable scripts/weekly-portfolio-sync.sh
require_executable scripts/tests/worktree-gc.sh
require_executable scripts/tests/worktree-gc-schedule.sh
require_executable scripts/tests/architecture-size-limits.sh
require_executable scripts/tests/crate-layers.sh
require_executable scripts/tests/cua-explore.sh
require_executable scripts/tests/check-android-suite.sh
require_executable .github/tests/release-metadata.sh
require_executable .github/tests/release-workflow.sh
require_executable scripts/reprise-worktree-gc.sh
require_executable scripts/close-worktree.sh
require_executable scripts/install-worktree-gc-timer.sh
require_executable .githooks/pre-push

require_pattern 'merge-base --is-ancestor' scripts/check-merge-readiness.sh
require_pattern 'status --porcelain' scripts/check-merge-readiness.sh
require_pattern 'base_branch=\$\{base_ref#origin/\}' scripts/check-merge-readiness.sh
require_pattern 'refs/heads/\$\{base_branch\}:refs/remotes/origin/\$\{base_branch\}' scripts/check-merge-readiness.sh
require_pattern 'cargo fmt --check' scripts/check-merge-readiness.sh
require_pattern 'cargo clippy --locked --all-targets --workspace -- -D warnings' scripts/check-merge-readiness.sh
require_pattern 'cargo test --locked --workspace' scripts/check-merge-readiness.sh
require_pattern '^gate "Audit list" -- scripts/check-audit-list\.sh$' scripts/check-merge-readiness.sh
require_pattern '^gate "Dependency audit" -- scripts/check-dependency-audit\.sh$' scripts/check-merge-readiness.sh
# A bare `cargo audit` exits 0 for warnings, so neither gate may go back to one.
reject_pattern '^\s*cargo audit' scripts/check-merge-readiness.sh
reject_pattern '^\s*cargo audit' scripts/check-release.sh
require_pattern '^scripts/check-audit-list\.sh$' scripts/check-release.sh
require_pattern '^scripts/check-dependency-audit\.sh$' scripts/check-release.sh
require_pattern 'scan_flags=\(--deny warnings ' scripts/check-dependency-audit.sh
require_pattern 'check-shell.sh' scripts/check-merge-readiness.sh
require_pattern '^skipped_here=\(\)$' scripts/check-merge-readiness.sh
require_pattern '^is_skipped\(\) \{$' scripts/check-merge-readiness.sh
require_pattern 'MERGE_READINESS_SKIP_GATES' scripts/check-merge-readiness.sh
require_pattern 'skipped_summary\+=", \$name"' scripts/check-merge-readiness.sh
require_pattern 'echo "Skipped here, covered by another CI job: \$skipped_summary"' scripts/check-merge-readiness.sh
require_pattern 'MERGE_READINESS_SKIP_GATES' scripts/ci-quality.sh
# Both calls moved into the `gate "<name>" -- <command>` form, so neither path
# starts its own line any more. The assertion follows the call rather than the
# layout: the gate must still name the project-quality wrapper, and it must
# still hand `--rule-named` to the display suite instead of running all of it.
require_pattern 'quality_cmd=\(scripts/check-project-quality\.sh' scripts/check-merge-readiness.sh
# Naming the wrapper is not the same as running it. Without this second line the
# gate call could be deleted and the assignment left behind as dead code, and
# project quality would stop running with every assertion still green.
require_pattern 'gate "Project quality" -- "\$\{quality_cmd\[@\]\}"' scripts/check-merge-readiness.sh
require_pattern 'worktree-gc.sh' scripts/check-merge-readiness.sh
require_pattern 'worktree-gc-schedule.sh' scripts/check-merge-readiness.sh
require_pattern 'shellcheck' .github/workflows/ci.yml
require_pattern 'check-architecture.sh' scripts/check-merge-readiness.sh
require_pattern 'check-accessibility-semantics.sh' scripts/check-merge-readiness.sh
require_pattern 'check-input-parity.sh' scripts/check-merge-readiness.sh
require_pattern 'check-listen-report-parity.sh' scripts/check-merge-readiness.sh
require_pattern 'scripts/tests/msrv.sh' scripts/check-release.sh
require_pattern '^scripts/check-flatpak-cargo-sources\.sh$' scripts/check-release.sh
require_pattern '^scripts/check-release-metadata\.sh$' scripts/check-release.sh
# The release gate reaches these three by this road alone: the tail below no
# longer runs them, because the CI base job and the merge gate already do.
require_pattern '^scripts/tests/worktree-gc\.sh$' scripts/check-release.sh
require_pattern '^scripts/tests/worktree-gc-schedule\.sh$' scripts/check-release.sh
require_pattern '^scripts/check-architecture\.sh$' scripts/check-release.sh
require_pattern 'scripts/check-release-metadata\.sh --gate' .github/workflows/ci.yml
require_pattern 'scripts/check-flatpak-cargo-sources\.sh' .github/workflows/ci.yml
require_pattern 'Verify worktree hygiene' .github/workflows/ci.yml
require_pattern 'scripts/tests/worktree-gc\.sh' .github/workflows/ci.yml
require_pattern 'scripts/tests/worktree-gc-schedule\.sh' .github/workflows/ci.yml
require_pattern 'Run the script self-tests' .github/workflows/ci.yml
require_pattern 'scripts/tests/qa-linters\.sh' .github/workflows/ci.yml
require_pattern '^          scripts/check-shell\.sh$' .github/workflows/ci.yml
# The contract loop lives in one script that CI and the merge gate both call.
# While it sat inline in the workflow, the local gate never ran it, and #1311
# turned red only on dev.
require_pattern '^          scripts/check-repository-contracts\.sh$' .github/workflows/ci.yml
reject_pattern 'for contract in \.github/tests/' .github/workflows/ci.yml
require_pattern '^gate "Repository contracts" -- scripts/check-repository-contracts\.sh$' scripts/check-merge-readiness.sh
require_pattern '\[\[ \$contract == \.github/tests/flatpak-cargo-sources\.sh \]\] && continue$' scripts/check-repository-contracts.sh
require_pattern '^        run: scripts/check-project-quality\.sh --project --showroom$' .github/workflows/ci.yml
require_pattern '^          scripts/check-architecture\.sh$' .github/workflows/ci.yml
require_pattern_order 'Verify worktree hygiene' 'Verify project source quality' .github/workflows/ci.yml
require_pattern_order 'Run the script self-tests' 'Verify project source quality' .github/workflows/ci.yml
require_pattern_order 'Verify repository and workflow contracts' 'Verify project source quality' .github/workflows/ci.yml
require_pattern 'check-motion-tokens.sh' scripts/check-merge-readiness.sh
require_pattern 'check-newest-clippy.sh' scripts/check-merge-readiness.sh
require_pattern 'check-root-tests.sh' scripts/check-merge-readiness.sh
require_pattern 'scripts/check-display-tests\.sh --rule-named$' scripts/check-merge-readiness.sh
reject_pattern 'scripts/check-display-tests\.sh$' scripts/check-merge-readiness.sh
reject_pattern '--motion' scripts/check-display-tests.sh
require_pattern 'mode=css' scripts/check-display-tests.sh
require_pattern 'display_test_passed' scripts/check-display-tests.sh
require_pattern 'passed_lines=\$\(grep -Ec' scripts/check-display-tests.sh
require_pattern 'DISPLAY_TEST_JOBS' scripts/check-display-tests.sh
require_pattern 'wait -n' scripts/check-display-tests.sh
require_pattern '\-\-list\) list_only=true' scripts/check-display-tests.sh
require_pattern '\-\-shard\) shard_spec=' scripts/check-display-tests.sh
require_pattern 'sort$' scripts/check-display-tests.sh
require_pattern 'index % shard_count == shard_index - 1' scripts/check-display-tests.sh
require_pattern_order 'if \[\[ \$mode == rule-named \]\]' 'index % shard_count == shard_index - 1' scripts/check-display-tests.sh
require_pattern_order 'index % shard_count == shard_index - 1' 'No ignored display tests were discovered' scripts/check-display-tests.sh
require_pattern 'results_dir' scripts/check-display-tests.sh
require_pattern 'XDG_RUNTIME_DIR' scripts/check-display-tests.sh
require_pattern 'XDG_CONFIG_HOME' scripts/check-display-tests.sh
require_pattern 'GIO_USE_VFS=local' scripts/check-display-tests.sh
require_pattern 'GTK_USE_PORTAL=0' scripts/check-display-tests.sh
require_pattern 'GSK_RENDERER=cairo' scripts/check-display-tests.sh
require_pattern 'cleanup_worker_roots' scripts/check-display-tests.sh
require_pattern 'if \[\[ -f \$display_test_passed \]\]' scripts/check-display-tests.sh
# The runner owns its X server: `-displayfd` makes Xvfb pick and report a free
# display, so the old per-test server-number bands and `xvfb-run` are gone, and
# so is the retry on GTK's init failure — only a server that never reported a
# display is retried.
# Anchored on the code lines: the comments above them name the same flags, so a
# bare match would stay green after the real Xvfb command or the DISPLAY export
# changed.
require_pattern '^\s*Xvfb\s.*-displayfd\b' scripts/check-display-tests.sh
require_pattern '^\s*Xvfb\s.*-screen 0 640x480x24\b' scripts/check-display-tests.sh
require_pattern '^\s*DISPLAY=":\$worker_display" \\$' scripts/check-display-tests.sh
reject_pattern 'server[-_]num|xvfb-run --' scripts/check-display-tests.sh
require_pattern 'Xvfb reported no display' scripts/check-display-tests.sh
reject_pattern 'grep -q "Failed to initialize GTK"' scripts/check-display-tests.sh
# One build, one direct exec per test: the cargo selection builds the test
# binaries once, the binary is found by package, bin and profile.test, and a
# missing or ambiguous binary stops the run.
require_pattern 'cargo test "\$\{workspace_test_selection\[@\]\}" --no-run' scripts/check-display-tests.sh
require_pattern '\-\-message-format=json' scripts/check-display-tests.sh
require_pattern 'profile\.test == true' scripts/check-display-tests.sh
require_pattern '^if \(\( \$\{#test_bins\[@\]\} != 1 \)\); then$' scripts/check-display-tests.sh
require_pattern 'expected exactly one reprise-gnome test binary' scripts/check-display-tests.sh
require_pattern '"\$DISPLAY_TEST_BIN" --ignored --exact "\$DISPLAY_TEST"' scripts/check-display-tests.sh
reject_pattern 'cargo test -p reprise-gnome' scripts/check-display-tests.sh
require_pattern_order 'if env' 'dbus-run-session --' scripts/check-display-tests.sh
verify_display_runner_selection
require_pattern 'DISPLAY_TEST_JOBS: 1' .github/workflows/ci.yml
require_pattern 'Frontend lint' scripts/check-architecture.sh
require_pattern 'cargo machete --with-metadata' scripts/check-frontend-thinness.sh
require_pattern 'composition root must stay below 600' scripts/check-architecture.sh
require_pattern 'UI orchestrators must stay below 600' scripts/check-architecture.sh
require_pattern 'must declare feature modules instead of flattening feature directories' scripts/check-architecture.sh
require_pattern 'must own an explicit mod.rs surface' scripts/check-architecture.sh
require_pattern 'gtk4::CssProvider::new' scripts/check-architecture.sh
require_pattern 'style_context' scripts/check-architecture.sh
require_pattern 'reqwest::blocking' scripts/check-architecture.sh
require_pattern 'gst-launch-1\\.0' scripts/check-architecture.sh
require_pattern 'must not depend directly on GStreamer' scripts/check-architecture.sh
require_pattern 'must receive platform backends through core contracts' scripts/check-architecture.sh
require_pattern 'productive GNOME code must use core database facades' scripts/check-architecture.sh
require_pattern 'frontend workers must open ready-to-use databases through the core facade' scripts/check-architecture.sh
require_pattern 'must use the shared one-shot task helper' scripts/check-architecture.sh
require_pattern 'check-accessibility-semantics.sh' scripts/check-architecture.sh
require_pattern 'check-crate-layers.sh' scripts/check-architecture.sh
require_pattern "^panic_lint_budgets='([a-z0-9-]+=[0-9]+ ?)*'$" scripts/check-crate-layers.sh
require_pattern 'check-input-parity.sh' scripts/check-architecture.sh
require_pattern 'check-listen-report-parity.sh' scripts/check-architecture.sh
require_pattern 'check-android-theme.sh' scripts/check-architecture.sh
require_pattern 'check-merge-readiness.sh' .githooks/pre-push
require_pattern 'core.hooksPath .githooks' scripts/install-git-hooks.sh
require_pattern '^## Current automated baseline' TESTING.md
require_pattern '^## Required merge gates' TESTING.md
require_pattern '^## Priority automation gaps' TESTING.md
require_pattern '^## Isolated GTK and desktop tests' TESTING.md
require_pattern '^## Manual release checks' TESTING.md
require_pattern '^## Known harness constraints' TESTING.md
require_pattern 'must run the entire discovered list' RELEASING.md
require_pattern '1 passed' RELEASING.md
require_pattern 'zero tests' RELEASING.md
require_pattern 'keytool -genkeypair' docs/releasing-android.md
require_pattern 'upload-key-sha256\.txt' docs/releasing-android.md
require_pattern 'ANDROID_KEYSTORE_BASE64' docs/releasing-android.md
require_pattern 'ANDROID_KEYSTORE_PASSWORD' docs/releasing-android.md
require_pattern 'ANDROID_KEY_ALIAS' docs/releasing-android.md
require_pattern 'ANDROID_KEY_PASSWORD' docs/releasing-android.md
require_pattern 'android/keystore\.properties' docs/releasing-android.md
require_pattern 'cannot update' docs/releasing-android.md
require_pattern '^## Automated GitHub release channel' RELEASING.md
require_pattern 'push to `main`' RELEASING.md
require_pattern 'exact commit SHA' RELEASING.md
require_pattern 'Reprise-<desktop-version>\.flatpak' RELEASING.md
require_pattern 'Reprise-Android-<android-version>\.apk' RELEASING.md
require_pattern 'must exist before promotion' RELEASING.md
require_pattern 'docs/releasing-android\.md' RELEASING.md
require_pattern 'self-hosted Flatpak repository' RELEASING.md
require_pattern 'Showroom' RELEASING.md

scripts/tests/cua-e2e.sh
scripts/tests/motion-tokens.sh
scripts/tests/performance-baseline.sh
scripts/tests/performance-compare.sh
scripts/tests/performance-query-compare.sh
scripts/tests/performance-runtime-baseline.sh
scripts/tests/readme-showcase.sh
scripts/tests/accessibility-semantics.sh
scripts/tests/input-parity.sh
scripts/tests/android-theme.sh
scripts/tests/shared-literal-comment-stripping.sh
scripts/tests/duration-format-parity.sh
scripts/tests/crate-layers.sh
# The merge gate has no other call for these two, and the CI base job skips them
# on pull requests, so the tail is their only pre-merge run.
scripts/tests/github-flow.sh
.github/tests/flatpak-cargo-sources.sh
# The same check against the real Cargo.lock, and proof the merge gate calls it.
scripts/tests/flatpak-cargo-sources-gate.sh
# An advisory off the accepted list fails the audit gate; the lists must agree.
scripts/tests/audit-gate.sh
scripts/tests/project-quality.sh
scripts/tests/weekly-portfolio-sync.sh
# The Gradle plugin retry (#1451) runs against stub gradlew, curl and sleep.
scripts/tests/resolve-gradle-plugins.sh
# The Android build pins its toolchain and remaps paths (fakes, no NDK).
scripts/tests/android-build-reproducible.sh
# These three had no caller at all — not here, not in CI, not in the merge gate.
# They were written, they pass, and nothing ever ran them.
scripts/tests/architecture-size-limits.sh
scripts/tests/cua-explore.sh
scripts/tests/check-android-suite.sh

echo "QA linter policy checks passed"
