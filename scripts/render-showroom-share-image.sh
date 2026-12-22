#!/usr/bin/env bash
# Render the showroom's link-preview image (1200x630 JPEG) from the screenshots,
# the brand mark and the showroom's own face.
#
# Usage:
#   scripts/render-showroom-share-image.sh
#
# Headless Chromium photographs scripts/showroom-share.html, ImageMagick turns the
# PNG into a JPEG. WhatsApp is the strictest consumer: JPEG rather than WebP, 1200x630
# and well under 300 KB. Only showroom/public/media/share/reprise-share.jpg is kept.

set -euo pipefail

readonly WIDTH=1200
readonly HEIGHT=630
readonly JPEG_QUALITY=86

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
readonly script_dir
repository_root=$(cd -- "$script_dir/.." && pwd -P)
readonly repository_root
readonly template="$script_dir/showroom-share.html"
readonly output_dir="$repository_root/showroom/public/media/share"
readonly output_path="$output_dir/reprise-share.jpg"

for tool in chromium magick; do
  command -v "$tool" >/dev/null || {
    echo "Missing tool: $tool" >&2
    exit 1
  }
done

scratch_dir=$(mktemp -d)
readonly scratch_dir
trap 'rm -rf -- "$scratch_dir"' EXIT

sed -e "s|{{ROOT}}|file://$repository_root|g" "$template" >"$scratch_dir/share.html"

chromium --headless --no-sandbox --disable-gpu --hide-scrollbars \
  --force-device-scale-factor=1 --window-size="$WIDTH,$HEIGHT" \
  --virtual-time-budget=3000 --allow-file-access-from-files \
  --screenshot="$scratch_dir/share.png" "file://$scratch_dir/share.html" >/dev/null 2>&1

mkdir -p -- "$output_dir"
magick "$scratch_dir/share.png" -resize "${WIDTH}x${HEIGHT}!" -strip \
  -sampling-factor 4:2:0 -quality "$JPEG_QUALITY" "$output_path"
echo "Wrote $output_path ($(stat -c %s "$output_path") bytes)"
