---
slug: android-rust-toolchain-toml
worktree: /home/marvin/Projects/reprise-android-rust-toolchain-toml
branch: feature/android-rust-toolchain-toml
phase: refactored
codex_session:
created: 2026-12-08
---
# The Android Rust pin moves to android/rust-toolchain.toml

## Goal
Replace `android/rust-version.txt` with the standard `android/rust-toolchain.toml`, as promised
to the F-Droid reviewer in fdroiddata MR 61119, so a builder with plain rustup gets the pinned
toolchain (channel, minimal profile, both Android targets) without reading a project-specific file.

## Decisions (owner, 2026-12-08)
- The file lives under `android/`, never at the repo root: desktop builds and CI stay on rolling
  stable.
- `scripts/android-build.sh` runs every rustc/cargo call from `android/`, using
  `--manifest-path "$repo_root/Cargo.toml"`, so rustup discovers the file itself. It stops
  exporting `RUSTUP_TOOLCHAIN` and unsets any inherited one, because that variable would outrank
  the file.
- The version check stays (fail closed): `rustc --version`, run from `android/`, must equal the
  file's `channel`. A distribution rustc, a `rustup override` or a missing toolchain all fail with
  the existing message: pin, `rustup toolchain install <pin> --profile minimal --target
  aarch64-linux-android,x86_64-linux-android`, the hint about the rustup proxy, plus a line saying
  RUSTUP_TOOLCHAIN and `rustup override` outrank the file.
- The release workflow installs with `rustup toolchain install` run in `android/` (rustup ≥ 1.28
  installs the active toolchain from the file, targets and profile included).
- The channel is parsed with a single `sed` over the line `channel = "<x>"`; no TOML library.

## File content
```toml
[toolchain]
channel = "1.100.1"
profile = "minimal"
targets = ["aarch64-linux-android", "x86_64-linux-android"]
```

## Tasks (test first)
1. `scripts/tests/android-build-reproducible.sh`: the fixture writes `android/rust-toolchain.toml`
   instead of the txt file. The fake rustc and the fake cargo record `pwd -P` and their argv. Assert:
   both run in `$fake_repo/android`; cargo gets `--manifest-path $fake_repo/Cargo.toml`;
   `RUSTUP_TOOLCHAIN` is absent from cargo's environment even when the caller exports
   `RUSTUP_TOOLCHAIN=1.97.1`; a missing file and a file without a `channel` line both exit 1 and
   name `android/rust-toolchain.toml`; the mismatch message still carries the install command.
   Update the header comment. Run it and see it fail.
2. `scripts/android-build.sh`: implement the decisions above. The remap, the RUSTFLAGS refusal, the
   jniLibs install from `$repo_root/target` and the bindgen call are unchanged, except for
   `--manifest-path`. Run the test and see it pass.
3. `.github/workflows/release.yml`: the install step becomes
   `cd android && rustup toolchain install`, followed by `rustc --version`, both inside `android/`;
   comments at ~l.480 and ~l.519 name the toml file. `.github/tests/release-workflow.sh` asserts
   that step mentions `android` and `rustup toolchain install`, and contains no `rust-version.txt`
   and no `rustup target add`.
4. Delete `android/rust-version.txt` and create `android/rust-toolchain.toml`.
   `docs/releasing-android.md` (§ Reproducible builds) describes the toml file and the
   `android/`-cwd mechanism.
5. Gates: `bash scripts/tests/android-build-reproducible.sh`, `bash .github/tests/release-workflow.sh`,
   `shellcheck` on the touched scripts, `git grep rust-version.txt` → only historical plans and
   handoffs. No cargo build needed (no Rust code touched).

## Out of scope / follow-up
- The fdroiddata recipe drops its `rustup toolchain install $(cat ../rust-version.txt)` line with
  the next Android release. Debian trixie's rustup auto-installs the file's toolchain on the
  script's first `rustc` call.
- Historical plans under `docs/plans/` that mention the txt file stay as they are.

## Parallelität
No cut. The test asserts on the script and the workflow test asserts on the workflow, so tasks
1–4 form one dependent group of five small files. One strand.
