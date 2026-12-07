#!/usr/bin/env bash
# Checks the fastlane store metadata that IzzyOnDroid, F-Droid and Google Play
# read: the three text files, their length limits, and the image set.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

dir=fastlane/metadata/android/en-US
failures=0

fail() {
  echo "ERROR: $*" >&2
  failures=$((failures + 1))
}

# Length in characters (not bytes) of a text file without its trailing newline.
text_length() {
  LC_ALL=C.UTF-8 tr -d '\n' < "$1" | wc -m
}

check_text() {
  local name=$1 limit=$2 length file
  file="$dir/$name.txt"
  if [[ ! -s $file ]]; then
    fail "$file is missing or empty"
    return
  fi
  length=$(text_length "$file")
  if ((length > limit)); then
    fail "$file is $length characters, the limit is $limit"
  fi
}

# PNG dimensions come from the IHDR chunk: width and height, 4 bytes each,
# big-endian, at byte offsets 16 and 20.
png_size() {
  local file=$1
  [[ $(head -c 8 "$file" | od -An -tx1 | tr -d ' \n') == 89504e470d0a1a0a ]] || return 1
  printf '%sx%s' \
    "$(od -An -tu4 --endian=big -j16 -N4 "$file" | tr -d ' ')" \
    "$(od -An -tu4 --endian=big -j20 -N4 "$file" | tr -d ' ')"
}

# Google Play rejects a phone screenshot whose long side exceeds twice its short
# side, so the ratio is checked from the same IHDR dimensions.
check_aspect() {
  local file=$1 size width height
  [[ -s $file ]] && size=$(png_size "$file") || return 0
  width=${size%x*}
  height=${size#*x}
  if ((height > 2 * width || width > 2 * height)); then
    fail "$file is $size, Google Play allows at most a 2:1 aspect ratio"
  fi
}

# Google Play wants the feature graphic as 24-bit PNG: the IHDR bit depth at
# byte 24 must be 8 and the colour type at byte 25 must be 2 (RGB, no alpha).
check_opaque_8bit_rgb() {
  local file=$1 depth color_type
  [[ -s $file ]] || return 0
  depth=$(od -An -tu1 -j24 -N1 "$file" | tr -d ' ')
  color_type=$(od -An -tu1 -j25 -N1 "$file" | tr -d ' ')
  if [[ $depth != 8 || $color_type != 2 ]]; then
    fail "$file must be 8-bit RGB without alpha (bit depth $depth, colour type $color_type)"
  fi
}

check_png() {
  local file=$1 expected=${2:-} size
  if [[ ! -s $file ]]; then
    fail "$file is missing or empty"
    return
  fi
  if ! size=$(png_size "$file"); then
    fail "$file is not a PNG"
    return
  fi
  if [[ -n $expected && $size != "$expected" ]]; then
    fail "$file is $size, expected $expected"
  fi
}

check_text title 50
check_text short_description 80
check_text full_description 4000

check_png "$dir/images/icon.png" 512x512
check_png "$dir/images/featureGraphic.png" 1024x500
check_opaque_8bit_rgb "$dir/images/featureGraphic.png"
for number in 1 2 3 4 5; do
  check_png "$dir/images/phoneScreenshots/$number.png"
  check_aspect "$dir/images/phoneScreenshots/$number.png"
done

if ((failures > 0)); then
  echo "check-fastlane-metadata: $failures problem(s)" >&2
  exit 1
fi
echo "check-fastlane-metadata: ok"
