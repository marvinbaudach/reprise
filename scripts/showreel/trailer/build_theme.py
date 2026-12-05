#!/usr/bin/env python3
"""Builds the film theme from the 58 s source by bar-accurate splices (10 ms before the downbeat, 8 ms equal-power crossfade).

  python3 -I build_theme.py            -> film_theme.wav (48 kHz stereo 24 bit), join_report.txt, theme_plan.json
Grid: downbeat of source bar k = G0 + k * BAR (G0 and PERIOD fitted on the two hard entries 15.03 s and 50.036 s).

The source is read from $TRAILER_DIR/music-candidates/theme/T-current-theme-58s.wav
(default ~/Videos/reprise-reshoot). The three outputs are written to the current
directory, so run it from the folder that should hold them (music-t2/ in the
maintainer's tree). Needs numpy, soundfile and librosa.
"""

import json
import os
from pathlib import Path

import librosa
import numpy as np
import soundfile as sf

TRAILER_DIR = Path(
    os.environ.get("TRAILER_DIR", Path.home() / "Videos" / "reprise-reshoot")
)
SRC = TRAILER_DIR / "music-candidates" / "theme" / "T-current-theme-58s.wav"
G0, PERIOD = 0.0299, 0.62508
BAR = 4 * PERIOD
PRE, XF = 0.010, 0.008
LOOP_XF, LOOP_BAR = (
    PERIOD,
    15,
)  # v12: the break's bar-15 loop joins fade over one beat (its low swell was cut off at each restart)

x, sr = sf.read(SRC, dtype="float64")
mono = x.mean(axis=1)


def b(k):
    return G0 + k * BAR


def feat(t0, t1):
    a, e = int(max(t0, 0) * sr), int(t1 * sr)
    m = librosa.feature.melspectrogram(
        y=mono[a:e].astype(np.float32), sr=sr, n_fft=2048, hop_length=512, n_mels=48
    )
    return librosa.power_to_db(m + 1e-10).mean(axis=1)


def join_cost(e, s):
    """previous segment ends where bar e would start, next one starts at bar s: how alike are the two sides?"""
    after = np.linalg.norm(feat(b(e), b(e) + 0.3) - feat(b(s), b(s) + 0.3))
    before = np.linalg.norm(feat(b(e) - 0.3, b(e)) - feat(b(s) - 0.3, b(s)))
    return float(after + before)


plan = {}


def zc_snap(a, span=48):
    """Moves a run's start (sample a of the source) to the nearest zero crossing of the mono mix within +-1 ms; returns (a', shift)."""
    seg = mono[a - span : a + span + 1]
    cross = np.where(np.signbit(seg[:-1]) != np.signbit(seg[1:]))[0]
    if len(cross) == 0:
        return a, 0
    j = cross[np.argmin(np.abs(cross - span))]
    return a - span + int(j), int(j - span)


# full A: 12 bars from source bars 6..13 -> repeat 4 bars (s..e-1, e = s+4)
fa = sorted(((join_cost(s + 4, s), s) for s in range(7, 10)))
plan["fullA_repeat"] = fa
sA = fa[0][1]
fullA = list(range(6, sA + 4)) + list(range(sA, 14))
# break (v9): ONE arc. Source bars 14..19 are the source's own break (tail, quiet floor, then a build whose 2-10 kHz level and
# brightness rise every bar into the entry at bar 20 / here the full B entry at bar 6). The film needs 8 bars: the two extra bars are the
# quietest bar (15) looped early, BEFORE the build. v8 repeated 17,18 after the riser, which restarted the build ("tension builds up and
# then starts again"). Loop candidates were compared by join_cost: 15->15 (83.3, the same cost as v8's best join) beats 16->15 (146.8) and 16->16 (156.5).
plan["break_loop_costs"] = {
    "15->15": join_cost(16, 15),
    "16->15": join_cost(17, 15),
    "16->16": join_cost(17, 16),
}
brk = [14, 15, 15, 15, 16, 17, 18, 19]
# full B: 7 bars = 6..13 without bar d
fb = sorted(((join_cost(d, d + 1), d) for d in range(7, 13)))
plan["fullB_drop"] = fb
d = fb[0][1]
fullB = [k for k in range(6, 14) if k != d]
# final: 5 bars ending on bar 22 (+ the source's own fade)
fin_a = join_cost(22, 20) + 5.0  # re-hits the entry crash: penalised
fin_b = join_cost(22, 21)
plan["final"] = {"20,21,20,21,22": fin_a, "20,21,21,21,22": fin_b}
final = [20, 21, 20, 21, 22] if fin_a < fin_b else [20, 21, 21, 21, 22]
seq = [3, 4, 5] + fullA + brk + fullB + final
plan["bars"] = seq
plan["film_bars"] = {
    "intro": 3,
    "fullA": len(fullA),
    "break": len(brk),
    "fullB": len(fullB),
    "final": len(final),
}

# group into contiguous runs
runs = []
for k in seq:
    if runs and runs[-1][0] + runs[-1][1] == k:
        runs[-1][1] += 1
    else:
        runs.append([k, 1])
plan["runs"] = runs
n_xf = int(round(XF * sr))
t = (np.arange(n_xf) + 0.5) / n_xf
fo, fi = np.cos(t * np.pi / 2)[:, None], np.sin(t * np.pi / 2)[:, None]
pieces, joins, cum = [], [], 0
prev = None
for i, (k0, n) in enumerate(runs):
    last = i == len(runs) - 1
    a = int(round((b(k0) - PRE) * sr))
    if i > 0:
        a, snap = zc_snap(a)
        plan.setdefault("zc_shift_samples", []).append(snap)
    start_out = int(round(cum * BAR * sr))
    cum += n
    length = len(x) - a if last else int(round(cum * BAR * sr)) - start_out
    seg = x[a : a + length].copy()
    if i == 0:
        seg[: int(0.005 * sr)] *= np.linspace(0, 1, int(0.005 * sr))[:, None]
    else:
        if k0 == LOOP_BAR and runs[i - 1][0] + runs[i - 1][1] - 1 == LOOP_BAR:
            nl = int(round(LOOP_XF * sr))
            tl = (np.arange(nl) + 0.5) / nl
            seg[:nl] = (
                x[prev : prev + nl] * np.cos(tl * np.pi / 2)[:, None]
                + seg[:nl] * np.sin(tl * np.pi / 2)[:, None]
            )
        else:
            seg[:n_xf] = x[prev : prev + n_xf] * fo + seg[:n_xf] * fi
        joins.append({"run": i, "src_bar": k0, "out_sample": start_out})
    pieces.append(seg)
    prev = a + length
y = np.concatenate(pieces)
sf.write("film_theme.wav", y, sr, subtype="PCM_24")
json.dump(plan, open("theme_plan.json", "w"), indent=1, default=str)

# join diagnostics
mono_o = y.mean(axis=1)
rep = ["output length %.3f s, %d joins, bars %s" % (len(y) / sr, len(joins), seq)]
d_all = np.abs(np.diff(mono_o))


def rms_db(a, e):
    return 20 * np.log10(np.sqrt(np.mean(mono_o[a:e] ** 2)) + 1e-9)


for j in joins:
    c = j["out_sample"]
    w = int(0.05 * sr)
    loc = np.abs(np.diff(mono_o[c - w : c + w]))
    j_d = np.abs(np.diff(mono_o[c - 2 : c + n_xf + 2])).max()
    e_b, e_a = rms_db(c - int(0.02 * sr), c), rms_db(c, c + int(0.02 * sr))
    # the same measure at every bar line of an untouched stretch, for scale
    rep.append(
        "join at %.3f s (source bar %d): max |dx| in crossfade %.4f vs local 99.9%% %.4f (ratio %.2f); rms 20 ms before %.1f dB, after %.1f dB (step %.1f dB)"
        % (
            c / sr,
            j["src_bar"],
            j_d,
            np.percentile(loc, 99.9),
            j_d / np.percentile(loc, 99.9),
            e_b,
            e_a,
            e_a - e_b,
        )
    )
open("join_report.txt", "w").write("\n".join(rep) + "\n")
print("\n".join(rep))
print(json.dumps({k: v for k, v in plan.items() if k != "bars"}, default=str))
