---
slug: android-reproducible-build
worktree: /home/marvin/Projects/reprise-android-reproducible-build
branch: feature/android-reproducible-build
phase: shipped
codex_session:
created: 2026-12-07
---
# Android builds that F-Droid can reproduce

Status: grilled 2026-12-07 — both owner decisions (D5 bundle, D6 route) took the recommendation;
the single-strand cut stands.

Source: `docs/plans/HANDOFF-2026-12-07-android-store-listings-2.md` (section "Update — owner chose:
reproducible F-Droid build, one key").

## Goal

An official F-Droid build of the Android app is byte-identical to our signed release APK except
for the signature, so F-Droid can publish *our* signature (`Binaries:` +
`AllowedAPKSigningKeys:`) and IzzyOnDroid keeps the app listed. The recipe in fdroiddata then
needs no `sed` repairs.

Measured cause (scratch `~/.cache/reprise-scratch/fdroid.03pknk/repro`, byte-exact rebuilds):
release APK 0.1.312 and the F-Droid build differ **only** in `lib/*/libreprise_android_ffi.so`,
for two reasons — a different rustc (runner `stable` 1.100.1 vs recipe 1.97.1) and embedded
cargo-home paths (`/home/runner/.cargo` vs `/home/vagrant/.cargo`). dex, resources and
baseline.prof are identical; no build-id issue. Two checkouts with two `CARGO_HOME`s and the
remap below produced identical `.so` files.

## Decisions

- **D1 — Rust pin `1.100.1`** in a new `android/rust-version.txt`, the toolchain the last
  release was built with and ≥ MSRV 1.96. Only the Android build uses it; the desktop
  toolchain and the MSRV contract are untouched.
- **D2 — the script selects the pin itself**: `scripts/android-build.sh` exports
  `RUSTUP_TOOLCHAIN=<pin>` and then checks `rustc --version` against it, as it already checks
  the NDK. A mismatch or a missing toolchain fails with the exact install command
  (`rustup toolchain install <pin> --profile minimal --target aarch64-linux-android,x86_64-linux-android`).
  No `rustup default` anywhere, so a developer's default toolchain stays theirs.
- **D3 — path remap per target**: `CARGO_TARGET_<TRIPLE>_RUSTFLAGS="--remap-path-prefix=<cargo home>=/cargo --remap-path-prefix=<repo root>=/src"`,
  `<cargo home>` = `${CARGO_HOME:-$HOME/.cargo}`. Per target, so host builds (build scripts,
  `uniffi-bindgen`) and the desktop target dir keep their flags and caches.
- **D4 — refuse `RUSTFLAGS` / `CARGO_ENCODED_RUSTFLAGS`**: either one overrides the per-target
  variable and would drop the remap silently — the exact failure this plan removes. The script
  exits 1 naming the variable.
- **D5 — Gradle**: `dependenciesInfo { includeInApk = false }`; `includeInBundle` keeps its
  default (Play reads it for the SDK index; owner-confirmed in the grill, 2026-12-07). The release `signingConfig` assignment becomes one
  self-contained line, because fdroidserver's `remove_signing_keys` deletes exactly the line
  matching `^\s*signingConfig\s*[= ]` and leaves a multi-line expression's tail behind.
- **D6 — `Binaries:` route: a per-version `android-v<versionName>` GitHub release** (owner-confirmed in the grill, 2026-12-07). F-Droid's
  `Binaries:` substitutes only `%v`/`%c`, while our release tag is the desktop version
  (`v0.1.391` carries Android 0.1.312). A new job in `release.yml` publishes, after the desktop
  release, a release tagged `android-v<versionName>` at the same commit with the APK and its
  `.sha256`, `--latest=false` so the desktop release stays "latest". When that tag already
  exists (a release that moved only the desktop version) the job does nothing. The recipe then
  tracks `Tags ^android-v\d+\.\d+\.\d+$` with
  `Binaries: https://github.com/marvinbaudach/reprise/releases/download/android-v%v/Reprise-Android-%v.apk`.
  Rejected: one rolling "android" release (tag points at an old commit, assets pile up), a
  per-build literal URL (breaks AutoUpdate), hosting copies elsewhere (new infrastructure).
- **D7 — no manual version bump.** `land.sh` runs `scripts/bump-version.sh`, which selects
  Android for the `android/*` change. A hand bump would only make that step skip.
- **D8 — no CHANGELOG entry in the PR**; release notes are curated at release time.

## Prerequisite (orchestrator, before `/code`)

Codex's sandbox cannot download toolchains. Before the code phase:

```
rustup toolchain install 1.100.1 --profile minimal --target aarch64-linux-android,x86_64-linux-android
```

Every local caller of `android-build.sh` (reshoot kit, `android-scene-framerate.sh`, device
installs) needs this once after the merge; the script's error says so.

## Tasks (test-first)

### T1 — hermetic test for the build script (red first)

New `scripts/tests/android-build-reproducible.sh`, executable, registered in the same runner
and the same way as `scripts/tests/resolve-gradle-plugins.sh`. It copies
`scripts/android-build.sh` into a temp `repo_root` (`$(mktemp -d)` is fine — nothing real is
built) with `android/ndk-version.txt`, `android/rust-version.txt`, a fake NDK
(`source.properties`, `toolchains/llvm/prebuilt/x/bin/<triple>26-clang`, `llvm-ar`), a fake SDK
dir, and fake `rustc`/`cargo` first on `PATH`. The fake `cargo` records its environment and, for
`build`, creates the expected `target/<triple>/release/libreprise_android_ffi.so`. Cases:

1. pin matches → exit 0; recorded env has `RUSTUP_TOOLCHAIN=<pin>` and
   `CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS` containing both remaps with the test's
   `CARGO_HOME` and the temp repo root;
2. `rustc` reports another version → exit 1, stderr names the pin and the install command;
3. `android/rust-version.txt` missing → exit 1;
4. `RUSTFLAGS` set → exit 1; same for `CARGO_ENCODED_RUSTFLAGS`.

Run it, see it fail.

### T2 — pin and remap in `scripts/android-build.sh`

Create `android/rust-version.txt` (`1.100.1`). In the script, next to the NDK pin check (lines
22–31) and following its style: read the pin, export `RUSTUP_TOOLCHAIN`, compare the version
field of `rustc --version`, refuse D4's variables, and set D3's per-target `RUSTFLAGS` before
`cargo build` (line 55). Comment the *why* in one or two sentences, like the NDK block. T1 green.

### T3 — Gradle (`android/app/build.gradle.kts`)

D5: add `dependenciesInfo { includeInApk = false }` inside `android {}` with a one-line reason
(F-Droid and IzzyOnDroid reject the encrypted dependency blob in the APK signing block), and
make the `signingConfig = …` assignment one line. If that line exceeds the Android lint's line
limit, bind the config name to a `val` first and keep `signingConfig = signingConfigs.getByName(<val>)`
on one line. Keep `android/` lint and the Android JVM suite green.

### T4 — `release.yml`

1. `apk` job: replace "Add Android Rust targets" with installing the pinned toolchain and both
   targets, the pin read from `android/rust-version.txt` exactly as the NDK step reads its file.
   Update the NDK-style comment to name both pins.
2. New job `android-release` ("Publish the Android release for F-Droid"): `needs: [gate, publish]`,
   runs only when `publish` succeeded, `permissions: contents: write`, env from the gate outputs.
   Steps: download the `reprise-apk-<android_version>` artifact; if
   `gh api repos/{owner}/{repo}/git/ref/tags/android-v$ANDROID_VERSION` finds the tag, write a
   step-summary line and stop with success; otherwise `gh release create "android-v$ANDROID_VERSION"
   --target "$GITHUB_SHA" --latest=false --title "Reprise Android $ANDROID_VERSION"` with notes
   pointing at the desktop release `$TAG`, attaching only `Reprise-Android-$ANDROID_VERSION.apk`
   and its `.sha256`. Its own `if: failure()` cleanup deletes only `android-v…` (with
   `--cleanup-tag`), never `$TAG`.
   Constraints from the contract test: no `always() &&`, no `ANDROID_TARGET=… android-build.sh`
   and no `gh release view … --json assets` in the new job.
3. `pull_request.paths` already lists `android/**` and `scripts/android-build.sh`; nothing to add.

### T5 — `.github/tests/release-workflow.sh`

- Narrow `create_line` to the desktop create (`gh release create "\$TAG"`), so the second create
  does not break the draft→verify→publish ordering check.
- New contracts: the apk job installs a toolchain read from `android/rust-version.txt`;
  `android-release` exists as its own job with `needs:` containing `publish`, creates
  `android-v$ANDROID_VERSION` with `--latest=false`, checks `git/ref/tags/android-v` first, and
  its cleanup never names `"$TAG"`.
- Run the test; see each new contract fail against the old workflow once (revert-check), then pass.

### T6 — docs

`docs/releasing-android.md`: a short section "Reproducible builds and F-Droid" — the two pins,
the remap and the `RUSTFLAGS` refusal, why `dependenciesInfo` is off in the APK, the one-line
`signingConfig` rule, and the `android-v` releases (skipped when the version did not move).
`RELEASING.md` asset list: one line naming the `android-v<android-version>` release.

## Acceptance

In the branch (all must hold before landing):

- T1 and T5 green; `scripts/check-merge-readiness.sh` (or its gates individually) green.
- **Orchestrator, real build** (network + toolchain, so not Codex): build arm64 with the new
  script in two checkouts under `~/.cache/reprise-scratch/` with two different `CARGO_HOME`s;
  `cmp` of the two `libreprise_android_ffi.so` is silent. Control arm: the same with
  `origin/dev`'s script differs (cargo-home paths), so the comparison can see a difference at all.
- The PR's `apk` job (release.yml `pull_request` trigger) installs the pinned toolchain and builds —
  the one CI signal that exercises T4.1; the PR's Quality gate skips suites and proves nothing.

After landing — **not tasks; each needs a release, and a release needs an owner-authorized
`dev`→`main` promotion** (public distribution began 2026-11-20):

1. The release run creates `android-v<ver>`; the desktop release stays "latest".
2. Recipe in `~/.cache/reprise-scratch/fdroid.03pknk/fdroiddata` (branch `reprise`): build
   commands install the toolchain from `../rust-version.txt`, both `sed` lines gone,
   `Binaries:` as in D6,
   `AllowedAPKSigningKeys: c154307e3e8fa6a17b2cc000a08f03d144518242de5d0f622891083ef090d0da`,
   `UpdateCheckMode: Tags ^android-v\d+\.\d+\.\d+$`, `UpdateCheckData` dropped.
3. Rebuild in `registry.gitlab.com/fdroid/fdroidserver:buildserver-trixie` (`ci/inner.sh`);
   `fdroid lint -W error` clean; `apksigcopier compare` against the released APK passes.
4. MR to fdroiddata under the owner's GitLab account — only on the owner's go.
5. Cleanup: `git worktree remove --force ~/.cache/reprise-scratch/fdroid.03pknk/src`.

## Out of scope

Play Console setup, IzzyOnDroid repodata#1054 replies, a per-ABI APK, reproducing already
published versions (0.1.312 cannot be reproduced; the first reproducible version is the first
release after this lands).

## Parallelität

**No cut — one strand.** Two candidate groups exist (build: `scripts/android-build.sh`,
`android/**`, `scripts/tests/android-build-reproducible.sh`; workflow: `.github/workflows/release.yml`,
`.github/tests/release-workflow.sh`, docs), but the workflow strand cannot go green on its own:
its PR runs the `apk` job, whose new step reads `android/rust-version.txt`, which only the build
strand creates. The whole diff is ~200 lines; a second strand would add a second landing and a
second review for no wall-clock gain.

File ownership (single strand): `scripts/android-build.sh`, `android/rust-version.txt`,
`android/app/build.gradle.kts`, `scripts/tests/android-build-reproducible.sh` and its one
registration line, `.github/workflows/release.yml`, `.github/tests/release-workflow.sh`,
`docs/releasing-android.md`, `RELEASING.md`.

Post-merge cross-checks: the "After landing" list above.
