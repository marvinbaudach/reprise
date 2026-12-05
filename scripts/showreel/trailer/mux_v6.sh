#!/usr/bin/env bash
# mux_v6.sh PICTURE.mp4 THEME.wav OUT.mp4 : video stream copied, theme muxed (fade-in 0.3 s, fade-out under the outro,
# two-pass loudnorm to -16 LUFS / -1.5 dBTP, AAC 256k, faststart)
set -euo pipefail
pic=$1; theme=$2; out=$3
dur=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$pic")
tdur=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$theme")
fo=$(python3 -c "print(round($tdur-1.2,3))")
chain="afade=t=in:st=0:d=0.3,afade=t=out:st=$fo:d=1.2,apad=whole_dur=$dur"
stats=$(ffmpeg -hide_banner -nostats -i "$theme" -af "$chain,loudnorm=I=-16:TP=-1.5:LRA=11:print_format=json" -f null - 2>&1 | python3 -c "
import sys,re,json
t=sys.stdin.read();j=json.loads(t[t.rindex('{'):t.rindex('}')+1]);print(j['input_i'],j['input_tp'],j['input_lra'],j['input_thresh'],j['target_offset'])")
read -r ii itp ilra ith off <<<"$stats"
echo "pass 1: I=$ii TP=$itp LRA=$ilra thresh=$ith offset=$off"
ffmpeg -v error -y -i "$pic" -i "$theme" -map 0:v -map 1:a -c:v copy \
  -af "$chain,loudnorm=I=-16:TP=-1.5:LRA=11:measured_I=$ii:measured_TP=$itp:measured_LRA=$ilra:measured_thresh=$ith:offset=$off:linear=true" \
  -c:a aac -b:a 256k -ar 48000 -t "$dur" -movflags +faststart "$out"
