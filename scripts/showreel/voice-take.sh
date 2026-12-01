#!/usr/bin/env bash
# Generate the narrator's takes for every line in voiceover-lines.tsv, in one
# Higgsfield preset voice, and trim each to its speech.
#
#   scripts/showreel/voice-take.sh <voice-name> [suffix]
#
# Takes land in $SHOWREEL_DIR/voice/<voice>/<line><suffix>.wav, the trimmed
# copy beside it as .t.wav. A take that already exists is kept, so a rerun only
# fills gaps; pass a suffix (b, c, ...) to draw alternates for a line that came
# out wrong, then copy the chosen one over <line>.t.wav.
#
# Two jobs at a time: the account allows four concurrent jobs, and more than
# that fails with rate_limit_reached rather than queueing.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=scripts/showreel/common.sh
source "$here/common.sh"

voice=${1:?usage: voice-take.sh <voice-name> [suffix]}
suffix=${2:-}
higgsfield=${HIGGSFIELD:-$HOME/.local/bin/higgsfield}
out="$SHOWREEL_DIR/voice/$voice"
mkdir -p -- "$out"

voice_id=$("$higgsfield" voices list --json |
  jq -r --arg n "$voice" '.items[] | select(.name == $n and .voice_type == "preset") | .id')
[[ -n $voice_id ]] || { echo "no preset voice named $voice" >&2; exit 1; }

take() { # line-id text
  local base="$out/$1$suffix"
  [[ -s $base.wav ]] && return 0
  "$higgsfield" generate create seed_audio --prompt "$2" --voice_type preset \
    --voice_id "$voice_id" --sample_rate 48000 --wait --json >"$base.json" </dev/null
  # .[0].url is the input; the generated audio is result_url.
  curl -fsSL --max-time 120 -o "$base.wav" "$(jq -r '.[0].result_url' "$base.json")"
  python3 "$here/voice-trim.py" "$base.wav" "$base.t.wav" >/dev/null
  echo "ok $voice $1$suffix"
}

running=0
while IFS=$'\t' read -r id _start _end text; do
  take "$id" "$text" &
  running=$((running + 1))
  if ((running == 2)); then wait -n; running=$((running - 1)); fi
done <"$here/voiceover-lines.tsv"
wait
