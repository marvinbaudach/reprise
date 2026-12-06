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
for number in 1 2 3; do
  check_png "$dir/images/phoneScreenshots/$number.png"
done

if ((failures > 0)); then
  echo "check-fastlane-metadata: $failures problem(s)" >&2
  exit 1
fi
echo "check-fastlane-metadata: ok"
