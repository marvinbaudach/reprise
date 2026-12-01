"""Cut a take down to its speech. Active 20 ms frames are grouped into
clusters; clusters closer than MERGE_S belong to one utterance (inner pauses,
the closure before a final plosive). The utterance with the most active
frames wins, which drops the stray blip seed_audio sometimes puts up front."""
import sys
import wave

import numpy as np

GATE_DB, FRAME_S, MERGE_S, PAD_S = -42.0, 0.02, 1.3, 0.06
src, dst = sys.argv[1], sys.argv[2]
with wave.open(src) as w:
    rate, ch = w.getframerate(), w.getnchannels()
    pcm = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16)
mono = pcm.reshape(-1, ch).mean(axis=1) / 32768.0
n = int(rate * FRAME_S)
frames = mono[: len(mono) // n * n].reshape(-1, n)
db = 20 * np.log10(np.sqrt((frames ** 2).mean(axis=1)) + 1e-9)
idx = np.flatnonzero(db > GATE_DB)
if idx.size == 0:
    sys.exit(f"no speech in {src}")
groups = np.split(idx, np.flatnonzero(np.diff(idx) > MERGE_S / FRAME_S) + 1)
best = max(groups, key=len)
a = max(0, int(best[0] * n - PAD_S * rate))
b = min(len(mono), int((best[-1] + 1) * n + PAD_S * rate))
out = (mono[a:b] * 32767).astype(np.int16)
with wave.open(dst, "wb") as w:
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(rate)
    w.writeframes(out.tobytes())
print(f"{(b - a) / rate:.2f}\t{len(groups)}")
