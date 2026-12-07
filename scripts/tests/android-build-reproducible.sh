#!/usr/bin/env bash
# Proves scripts/android-build.sh builds reproducibly, with no NDK, no toolchain
# download and no network:
#
#   * it selects the Rust toolchain pinned in android/rust-version.txt through
#     RUSTUP_TOOLCHAIN and refuses to build with any other rustc;
#   * it remaps the cargo home and the repository root out of the `.so` through
#     the per-target RUSTFLAGS variable;
#   * it refuses RUSTFLAGS and CARGO_ENCODED_RUSTFLAGS, which would override that
#     variable and drop the remap silently;
#   * it remaps the physical checkout path, not a symlink to it, and refuses a
#     checkout or cargo home whose path contains whitespace;
#   * the release signing assignment in android/app/build.gradle.kts is one line
#     that fdroidserver's own pattern strips.
#
# The script runs for real, on a copy inside a temporary repository root. A fake
# NDK, a fake rustc and a fake cargo stand in for the real ones; the fakes sit
# first on PATH, and the fake cargo records the environment it was started with.
set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

pin=1.100.1
target=aarch64-linux-android
ndk_pin=30.0.16248370

die() {
  echo "android-build-reproducible test failed: $1" >&2
  shift
  for line in "$@"; do
    echo "$line" >&2
  done
  exit 1
}

fake_repo="$scratch/repo"
fake_ndk="$scratch/ndk"
fake_sdk="$scratch/sdk"
fake_cargo_home="$scratch/cargo-home"
mkdir -p "$fake_repo/scripts" "$fake_repo/android" "$fake_sdk" "$fake_cargo_home" "$scratch/bin"
cp "$repo_root/scripts/android-build.sh" "$fake_repo/scripts/android-build.sh"
printf '%s\n' "$ndk_pin" >"$fake_repo/android/ndk-version.txt"
printf '%s\n' "$pin" >"$fake_repo/android/rust-version.txt"
fake_repo=$(cd "$fake_repo" && pwd -P)
fake_cargo_home=$(cd "$fake_cargo_home" && pwd -P)

mkdir -p "$fake_ndk/toolchains/llvm/prebuilt/x/bin"
printf 'Pkg.Revision = %s\n' "$ndk_pin" >"$fake_ndk/source.properties"
for tool in "${target}26-clang" llvm-ar; do
  printf '#!/bin/sh\nexit 0\n' >"$fake_ndk/toolchains/llvm/prebuilt/x/bin/$tool"
  chmod +x "$fake_ndk/toolchains/llvm/prebuilt/x/bin/$tool"
done

cat >"$scratch/bin/rustc" <<'STUB'
#!/usr/bin/env bash
echo "rustc ${STUB_RUSTC_VERSION} (0123456789 2026-01-01)"
STUB
cat >"$scratch/bin/cargo" <<'STUB'
#!/usr/bin/env bash
# Records the environment of every call; a build leaves the library behind.
env >>"$STUB_DIR/cargo-env"
echo "---" >>"$STUB_DIR/cargo-env"
if [[ $1 == build ]]; then
  mkdir -p "$STUB_REPO/target/$STUB_TARGET/release"
  : >"$STUB_REPO/target/$STUB_TARGET/release/libreprise_android_ffi.so"
fi
exit 0
STUB
chmod +x "$scratch/bin/rustc" "$scratch/bin/cargo"

# Runs the copied script with the fakes. Extra arguments are VAR=value pairs.
# $invoke_root, when set, is the path the script is started through.
# Leaves the exit status in $code and the combined output in $scratch/out.
run_build() {
  rm -f "$scratch/cargo-env"
  code=0
  env \
    PATH="$scratch/bin:$PATH" \
    STUB_DIR="$scratch" STUB_REPO="$fake_repo" STUB_TARGET="$target" \
    STUB_RUSTC_VERSION="$pin" \
    ANDROID_NDK_HOME="$fake_ndk" ANDROID_HOME="$fake_sdk" \
    CARGO_HOME="$fake_cargo_home" \
    ANDROID_TARGET="$target" ANDROID_ABI=arm64-v8a ANDROID_API=26 \
    "$@" \
    "${invoke_root:-$fake_repo}/scripts/android-build.sh" >"$scratch/out" 2>&1 || code=$?
}

# A rustc or cargo variable the developer's shell may export must not leak in.
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS RUSTUP_TOOLCHAIN

# 1. The pinned rustc builds, with the toolchain selected and the paths remapped.
run_build
[[ $code -eq 0 ]] || die "a matching rustc must build" "exit $code" "$(cat "$scratch/out")"
grep -qx "RUSTUP_TOOLCHAIN=$pin" "$scratch/cargo-env" ||
  die "cargo must run with RUSTUP_TOOLCHAIN=$pin"
flags=$(sed -n 's/^CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS=//p' "$scratch/cargo-env" | sort -u)
[[ $flags == *"--remap-path-prefix=$fake_cargo_home=/cargo"* ]] ||
  die "the cargo home must be remapped to /cargo" "flags: $flags"
[[ $flags == *"--remap-path-prefix=$fake_repo=/src"* ]] ||
  die "the repository root must be remapped to /src" "flags: $flags"

# 2. Another rustc fails and names the pin and the install command.
run_build STUB_RUSTC_VERSION=1.97.1
[[ $code -eq 1 ]] || die "another rustc must exit 1, got $code" "$(cat "$scratch/out")"
grep -q "$pin" "$scratch/out" || die "the error must name the pin $pin" "$(cat "$scratch/out")"
grep -q "rustup toolchain install $pin --profile minimal --target aarch64-linux-android,x86_64-linux-android" \
  "$scratch/out" || die "the error must give the install command" "$(cat "$scratch/out")"
[[ ! -e $scratch/cargo-env ]] || die "no cargo call may happen with the wrong rustc"

# 3. A missing pin file fails.
mv "$fake_repo/android/rust-version.txt" "$scratch/rust-version.txt"
run_build
[[ $code -eq 1 ]] || die "a missing android/rust-version.txt must exit 1, got $code" "$(cat "$scratch/out")"
grep -q 'android/rust-version.txt' "$scratch/out" || die "the error must name the pin file" "$(cat "$scratch/out")"
mv "$scratch/rust-version.txt" "$fake_repo/android/rust-version.txt"

# 4. Either variable that overrides the per-target flags is refused by name.
for variable in RUSTFLAGS CARGO_ENCODED_RUSTFLAGS; do
  run_build "$variable=-Cdebuginfo=0"
  [[ $code -eq 1 ]] || die "$variable must exit 1, got $code" "$(cat "$scratch/out")"
  grep -q "$variable" "$scratch/out" || die "the error must name $variable" "$(cat "$scratch/out")"
  [[ ! -e $scratch/cargo-env ]] || die "no cargo call may happen with $variable set"
done

# 5. A checkout reached through a symlink is remapped by its physical path, which is
# what rustc embeds.
ln -s "$fake_repo" "$scratch/checkout-link"
invoke_root="$scratch/checkout-link" run_build
[[ $code -eq 0 ]] || die "a symlinked checkout must build" "exit $code" "$(cat "$scratch/out")"
flags=$(sed -n 's/^CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS=//p' "$scratch/cargo-env" | sort -u)
[[ $flags == *"--remap-path-prefix=$fake_repo=/src"* ]] ||
  die "a symlinked checkout must be remapped by its physical path" "flags: $flags"
[[ $flags != *checkout-link* ]] || die "the symlink path must not reach the remap" "flags: $flags"

# 6. A path with whitespace would be split by cargo and break the remap, so the build
# stops before it starts, whether the space is in the cargo home or in the checkout.
mkdir -p "$scratch/cargo home"
run_build "CARGO_HOME=$scratch/cargo home"
[[ $code -eq 1 ]] || die "a cargo home with whitespace must exit 1, got $code" "$(cat "$scratch/out")"
grep -q 'whitespace' "$scratch/out" || die "the error must name the whitespace" "$(cat "$scratch/out")"
[[ ! -e $scratch/cargo-env ]] || die "no cargo call may happen with a whitespace cargo home"

spaced_repo="$scratch/spaced repo"
mkdir -p "$spaced_repo/scripts" "$spaced_repo/android"
cp "$fake_repo/scripts/android-build.sh" "$spaced_repo/scripts/android-build.sh"
cp "$fake_repo/android/ndk-version.txt" "$fake_repo/android/rust-version.txt" "$spaced_repo/android/"
invoke_root="$spaced_repo" run_build
[[ $code -eq 1 ]] || die "a checkout with whitespace must exit 1, got $code" "$(cat "$scratch/out")"
grep -q 'whitespace' "$scratch/out" || die "the error must name the whitespace" "$(cat "$scratch/out")"
[[ ! -e $scratch/cargo-env ]] || die "no cargo call may happen from a whitespace checkout"

# 7. The rustc mismatch message says the rustup proxy must be first on PATH.
run_build STUB_RUSTC_VERSION=1.97.1
grep -q 'rustup proxy' "$scratch/out" || die "the mismatch error must mention the rustup proxy" "$(cat "$scratch/out")"

# 8. fdroidserver strips the release signing by deleting every line that matches
# this pattern (fdroidserver/common.py, gradle_line_matches). Exactly one line must
# match: a space after `=` stops the match and F-Droid then ships a debug-signed APK.
fdroid_signing_pattern='^[\t ]*signingConfig\s*[= ]\s*[^ ]*$'
matches=$(python3 -I - "$repo_root/android/app/build.gradle.kts" "$fdroid_signing_pattern" <<'PY'
import re
import sys

pattern = re.compile(sys.argv[2])
with open(sys.argv[1]) as gradle_file:
    print(sum(1 for line in gradle_file if pattern.match(line)))
PY
)
[[ $matches -eq 1 ]] ||
  die "android/app/build.gradle.kts must have exactly one line fdroidserver strips, found $matches" \
    "pattern: $fdroid_signing_pattern" \
    "the signingConfig assignment must have no space after '='"

echo "android-build.sh reproducibility contracts passed"
