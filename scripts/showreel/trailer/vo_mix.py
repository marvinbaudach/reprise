#!/usr/bin/env python3
"""Place the narration clips (vo/line-NN.mp3) on the v9 film and mix.

  python3 vo_mix.py [SPEECH_OVER_DUCKED_DB [DUCK_DB]]      (published mix: 9)

Run from the cut/ folder (it reads vo/line-NN.mp3 and ../music-t2/film_theme.wav
relative to it) and writes vo/music_v9.wav, vo/narration_stem.wav, vo/_mix.wav and
vo/placement.tsv. Needs numpy, scipy, soundfile and ffmpeg.
"""

import json
import subprocess
import sys

import numpy as np
import soundfile as sf
from scipy.ndimage import maximum_filter1d

SR = 48000
DUR = 91.9
PIC = "reprise-trailer-v9-picture.mp4"
THEME = "../music-t2/film_theme.wav"
SPEECH_OVER_DUCKED_DB = float(sys.argv[1]) if len(sys.argv) > 1 else 10.0
DUCK_DB = float(sys.argv[2]) if len(sys.argv) > 2 else 7.0
ATT = 0.150
REL = 0.400
# line, start (film s of first speech), tempo
PLACE = {
    1: (12.30, 1.0),
    2: (23.50, 1.0),
    3: (31.00, 1.0),
    4: (38.50, 1.0),
    5: (52.90, 1.0),
    6: (59.90, 1.0),
    7: (82.95, 1.04),
}
TEXT = {
    1: "Everything you own, in one place. Found in a keystroke.",
    2: "Lyrics that follow the song.",
    3: "See what you really listen to.",
    4: "Podcasts and YouTube channels, right beside your albums.",
    5: "Then take it with you.",
    6: "Same library. Same covers. In your pocket.",
    7: "Reprise. Your whole library, on your desk and in your pocket. Try it today.",
}


def sh(c):
    subprocess.run(c, shell=True, check=True)


# 1 music exactly as mux_v6.sh
tdur = float(
    subprocess.check_output(
        f"ffprobe -v error -show_entries format=duration -of csv=p=0 {THEME}",
        shell=True,
    )
)
chain = f"afade=t=in:st=0:d=0.3,afade=t=out:st={round(tdur - 1.2, 3)}:d=1.2,apad=whole_dur={DUR}"
o = subprocess.run(
    f'ffmpeg -hide_banner -nostats -i {THEME} -af "{chain},loudnorm=I=-16:TP=-1.5:LRA=11:print_format=json" -f null -',
    shell=True,
    capture_output=True,
    text=True,
).stderr
j = json.loads(o[o.rindex("{") : o.rindex("}") + 1])
ln = f"loudnorm=I=-16:TP=-1.5:LRA=11:measured_I={j['input_i']}:measured_TP={j['input_tp']}:measured_LRA={j['input_lra']}:measured_thresh={j['input_thresh']}:offset={j['target_offset']}:linear=true"
sh(
    f'ffmpeg -v error -y -i {THEME} -af "{chain},{ln}" -t {DUR} -ar 48000 -c:a pcm_f32le vo/music_v9.wav'
)
music, _ = sf.read("vo/music_v9.wav", dtype="float32")
N = int(DUR * SR)
music = music[:N]
# 2 clips
env = np.zeros(N, dtype=np.float32)
stem = np.zeros(N, dtype=np.float32)
rows = []


def lin(db):
    return 10 ** (db / 20)


for k, (st, tempo) in PLACE.items():
    tf = f",atempo={tempo}" if tempo != 1 else ""
    sh(
        f'ffmpeg -v error -y -i vo/line-{k:02d}.mp3 -af "highpass=f=80,acompressor=threshold=-22dB:ratio=2.5:attack=8:release=150:makeup=2{tf}" -ar 48000 -ac 1 -c:a pcm_f32le vo/_c{k}.wav'
    )
    x, _ = sf.read(f"vo/_c{k}.wav", dtype="float32")
    a = np.abs(x)
    idx = np.where(a > lin(-42))[0]
    x = x[max(idx[0] - int(0.02 * SR), 0) : idx[-1] + int(0.06 * SR)]
    n = len(x)
    fade = int(0.01 * SR)
    x[:fade] *= np.linspace(0, 1, fade)
    x[-fade:] *= np.linspace(1, 0, fade)
    i0 = int(round(st * SR))
    # target: speech rms (active) = ducked-music rms in that window + X dB
    mw = music[i0 : i0 + n]
    mrms = np.sqrt(np.mean(mw**2)) * lin(-DUCK_DB)
    act = x[np.abs(x) > lin(-40)]
    srms = np.sqrt(np.mean(act**2))
    g = mrms * lin(SPEECH_OVER_DUCKED_DB) / srms
    stem[i0 : i0 + n] += x * g
    e0 = max(i0 - int(ATT * SR), 0)
    e1 = min(i0 + n + int(REL * SR), N)
    env[i0 : i0 + n] = 1
    rows.append([k, TEXT[k], st, st + n / SR, g, tempo, i0, n])
# duck envelope: attack ramp before speech, release after
sp = (env > 0).astype(np.float32)
a = int(ATT * SR)
r = int(REL * SR)
duck = np.zeros(N, dtype=np.float32)
# pre-ramp: duck(t)=1 for t in speech; ramp up to 1 over ATT before; decay over REL after
pre = maximum_filter1d(sp, size=1, origin=0)
d = np.zeros(N, dtype=np.float32)
for k, (st, tempo), row in zip(PLACE.keys(), PLACE.values(), rows):
    i0, n = row[6], row[7]
    d[max(i0 - a, 0) : i0] = np.maximum(
        d[max(i0 - a, 0) : i0],
        np.linspace(0, 1, i0 - max(i0 - a, 0), endpoint=False) ** 1,
    )
    d[i0 : i0 + n] = 1
    e = min(i0 + n + r, N)
    d[i0 + n : e] = np.maximum(
        d[i0 + n : e], np.linspace(1, 0, e - i0 - n, endpoint=False)
    )
# smooth (raised cosine) to avoid corners
w = int(0.05 * SR)
d = np.convolve(d, np.hanning(w) / np.hanning(w).sum(), mode="same")
mg = 1 - d * (1 - lin(-DUCK_DB))
mix = music * mg[:, None]
mix[:, 0] += stem
mix[:, 1] += stem
sf.write("vo/narration_stem.wav", stem, SR, subtype="PCM_24")
sf.write("vo/_mix.wav", mix, SR, subtype="FLOAT")
np.save("vo/_rows.npy", np.array([[r_[0], r_[2], r_[3], r_[4]] for r_ in rows]))
with open("vo/placement.tsv", "w") as f:
    f.write("line\ttext\tstart_s\tend_s\ttempo\tgain\n")
    for r_ in rows:
        f.write(
            f"{r_[0]}\t{r_[1]}\t{r_[2]:.2f}\t{r_[3]:.2f}\t{r_[5]}\t{20 * np.log10(r_[4]):+.1f} dB\n"
        )
