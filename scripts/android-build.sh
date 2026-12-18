#!/usr/bin/env bash
# Builds the native library and the UniFFI Kotlin bindings for the Android app.
#
# Everything this produces is generated and gitignored: the `.so`, the Kotlin
# bindings, and `android/local.properties`. That is deliberate — a checked-in
# binding file drifts from the Rust signatures it mirrors without anything
# failing, and a checked-in SDK path is wrong on every machine but one.
#
# Paths come from the environment when set, so this also works where the SDK
# and NDK live somewhere else.
set -euo pipefail

# The physical path: rustc embeds getcwd(), so a symlinked checkout would
# otherwise slip past the path remap below.
repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
cd "$repo_root"

export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-/opt/android-ndk}"
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"

[ -d "$ANDROID_NDK_HOME" ] || { echo "NDK not found at $ANDROID_NDK_HOME — set ANDROID_NDK_HOME" >&2; exit 1; }
[ -d "$ANDROID_HOME" ] || { echo "SDK not found at $ANDROID_HOME — set ANDROID_HOME" >&2; exit 1; }

# One pinned NDK for every build, so a different NDK never yields a different
# `.so`. The pin lives in android/ndk-version.txt, which the workflows and
# Gradle read as well.
[ -f "$repo_root/android/ndk-version.txt" ] || { echo "android/ndk-version.txt is missing — it pins the NDK every Android build uses" >&2; exit 1; }
pinned_ndk=$(tr -d '[:space:]' < "$repo_root/android/ndk-version.txt")
actual_ndk=$(sed -n 's/^Pkg\.Revision[[:space:]]*=[[:space:]]*//p' "$ANDROID_NDK_HOME/source.properties" 2>/dev/null | tr -d '[:space:]' || true)
[ "$actual_ndk" = "$pinned_ndk" ] || {
  echo "NDK at $ANDROID_NDK_HOME is '${actual_ndk:-unknown}', but android/ndk-version.txt pins $pinned_ndk — run: sdkmanager \"ndk;$pinned_ndk\" and set ANDROID_NDK_HOME" >&2
  exit 1
}

# One pinned Rust toolchain, for the same reason: a different rustc yields a
# different `.so`, and F-Droid can only publish our signature on a build it can
# reproduce byte for byte. The pin is the standard android/rust-toolchain.toml,
# which rustup finds from the working directory, so rustc and cargo both run from
# android/ (cargo gets the workspace through --manifest-path). The repository root
# has no such file, so desktop builds keep the developer's toolchain.
toolchain_file="$repo_root/android/rust-toolchain.toml"
[ -f "$toolchain_file" ] || { echo "android/rust-toolchain.toml is missing — it pins the Rust toolchain every Android build uses" >&2; exit 1; }
pinned_rust=$(sed -n 's/^channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$toolchain_file" | head -n 1)
[ -n "$pinned_rust" ] || { echo "android/rust-toolchain.toml has no channel = \"<version>\" line — it pins the Rust toolchain every Android build uses" >&2; exit 1; }
# RUSTUP_TOOLCHAIN would outrank the file.
unset RUSTUP_TOOLCHAIN

# A relative path in these variables means "relative to the checkout", as it did
# while the script ran from the repository root. The cd below only tells rustup
# where to look for the toolchain file, so pin them to absolute paths first.
absolute_from_root() {
  case $1 in
    /*) printf '%s\n' "$1" ;;
    *) printf '%s/%s\n' "$repo_root" "$1" ;;
  esac
}
ANDROID_NDK_HOME=$(absolute_from_root "$ANDROID_NDK_HOME")
ANDROID_HOME=$(absolute_from_root "$ANDROID_HOME")
if [ -n "${CARGO_HOME:-}" ]; then
  CARGO_HOME=$(absolute_from_root "$CARGO_HOME")
  export CARGO_HOME
fi
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  CARGO_TARGET_DIR=$(absolute_from_root "$CARGO_TARGET_DIR")
  export CARGO_TARGET_DIR
fi
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
[ ! -d "$cargo_home" ] || cargo_home=$(cd "$cargo_home" && pwd -P)
cd "$repo_root/android"
actual_rust=$(rustc --version 2>/dev/null | awk '{print $2}' || true)
[ "$actual_rust" = "$pinned_rust" ] || {
  echo "rustc is '${actual_rust:-unavailable}', but android/rust-toolchain.toml pins $pinned_rust — run: rustup toolchain install $pinned_rust --profile minimal --target aarch64-linux-android,x86_64-linux-android" >&2
  echo "rustc on PATH must be the rustup proxy: a distribution rustc ignores android/rust-toolchain.toml" >&2
  echo "RUSTUP_TOOLCHAIN and \`rustup override\` outrank android/rust-toolchain.toml — unset the variable or remove the override" >&2
  exit 1
}

# RUSTFLAGS and CARGO_ENCODED_RUSTFLAGS both take precedence over the per-target
# flags set below, which would drop the path remap without a word.
for flags_variable in RUSTFLAGS CARGO_ENCODED_RUSTFLAGS; do
  [ -z "${!flags_variable+set}" ] || { echo "$flags_variable is set and would override the path remap this script needs — unset it" >&2; exit 1; }
done

# The emulator is x86_64; arm64 is added when a real device is in play.
target_triple="${ANDROID_TARGET:-x86_64-linux-android}"
abi="${ANDROID_ABI:-x86_64}"
api="${ANDROID_API:-21}"

toolchain=$(echo "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin)
[ -d "$toolchain" ] || { echo "no llvm toolchain under $ANDROID_NDK_HOME" >&2; exit 1; }
export PATH="$toolchain:$PATH"

cc="$toolchain/${target_triple}${api}-clang"
[ -x "$cc" ] || { echo "no clang for $target_triple api $api at $cc" >&2; exit 1; }

triple_upper=$(echo "$target_triple" | tr 'a-z-' 'A-Z_')
triple_snake="${target_triple//-/_}"
export "CC_${triple_snake}=$cc"
export "AR_${triple_snake}=$toolchain/llvm-ar"
export "CARGO_TARGET_${triple_upper}_LINKER=$cc"

# The cargo home and the checkout end up in the `.so` as panic-location and
# debug paths, and they differ between machines. Remapped per target, so host
# builds (build scripts, uniffi-bindgen) keep their own flags and caches.
# Cargo splits CARGO_TARGET_<TRIPLE>_RUSTFLAGS on whitespace, so a path with a
# space would break the remap into stray arguments.
for remapped_path in "$repo_root" "$cargo_home"; do
  [[ $remapped_path != *[[:space:]]* ]] || { echo "'$remapped_path' contains whitespace, which cargo splits the path remap at — use a checkout and a CARGO_HOME without spaces" >&2; exit 1; }
done
export "CARGO_TARGET_${triple_upper}_RUSTFLAGS=--remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$repo_root=/src"

library_name=libreprise_android_ffi.so
jni_dir="$repo_root/android/app/src/main/jniLibs/$abi"
kotlin_dir="$repo_root/android/app/src/main/java"

cargo build --locked --release --manifest-path "$repo_root/Cargo.toml" --target "$target_triple" -p reprise-android-ffi

mkdir -p "$jni_dir"
install -m 0755 "${CARGO_TARGET_DIR:-$repo_root/target}/$target_triple/release/$library_name" "$jni_dir/$library_name"

# Generated from the library that was just built, so the bindings can never
# describe a different version of it than the one shipped beside them.
mkdir -p "$kotlin_dir"
cargo run --locked --release --manifest-path "$repo_root/Cargo.toml" --bin uniffi-bindgen -p reprise-android-ffi -- \
  generate --library "$jni_dir/$library_name" --language kotlin --out-dir "$kotlin_dir"

# Gradle needs an SDK path and the file is gitignored, so write it if absent.
if [ ! -f "$repo_root/android/local.properties" ]; then
  printf 'sdk.dir=%s\n' "$ANDROID_HOME" > "$repo_root/android/local.properties"
  printf 'Wrote android/local.properties\n'
fi

printf 'Built %s\n' "$jni_dir/$library_name"
printf 'Generated Kotlin bindings under %s/uniffi\n' "$kotlin_dir"
