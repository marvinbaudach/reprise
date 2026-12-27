#!/usr/bin/env bash
# Render the Android store header (1024x500 PNG) from the store's phone
# screenshots and the brand mark. Run it again after replacing a screenshot.
#
# Usage:
#   scripts/render-android-feature-graphic.sh
#
# Set CHROMIUM to use a browser that is not on PATH as "chromium".

set -euo pipefail

readonly WIDTH=1024
readonly HEIGHT=500

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
readonly script_dir
repository_root=$(cd -- "$script_dir/.." && pwd -P)
readonly repository_root
readonly browser=${CHROMIUM:-chromium}
readonly output_path="$repository_root/fastlane/metadata/android/en-US/images/featureGraphic.png"

for tool in "$browser" magick; do
  command -v "$tool" >/dev/null || {
    echo "Missing tool: $tool" >&2
    exit 1
  }
done

scratch_dir=$(mktemp -d)
readonly scratch_dir
trap 'rm -rf -- "$scratch_dir"' EXIT

sed -e "s|{{ROOT}}|file://$repository_root|g" \
  "$script_dir/android-feature-graphic.html" >"$scratch_dir/graphic.html"

"$browser" --headless --no-sandbox --disable-gpu --hide-scrollbars \
  --force-device-scale-factor=1 --window-size="$WIDTH,$HEIGHT" \
  --virtual-time-budget=3000 --allow-file-access-from-files \
  --screenshot="$scratch_dir/graphic.png" "file://$scratch_dir/graphic.html" >/dev/null 2>&1

# Google Play wants 24-bit PNG, so the alpha channel goes.
magick "$scratch_dir/graphic.png" -alpha off -strip "PNG24:$output_path"
echo "Wrote $output_path ($(stat -c %s "$output_path") bytes)"
