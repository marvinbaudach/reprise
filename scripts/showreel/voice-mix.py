#!/usr/bin/env python3
"""Lay one narrator's trimmed takes over the scored 58 s film.

    scripts/showreel/voice-mix.py <voice> <out.mp4>

Each line starts at its cue in voiceover-lines.tsv; a take too long for the gap
before the next cue is pulled earlier by at most MAX_PULL_S, and anything that
still does not fit stops the mix rather than overlapping. The voice is brought to
SPEECH_TARGET_LUFS, the music bed ducks under it through a sidechain compressor,
and the picture is stream-copied, so the film itself never changes.
"""
import os
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

FILM_S, SPEECH_TARGET_LUFS, GAP_S, MAX_PULL_S = 58.2, -16.0, 0.2, 0.4
HERE = Path(__file__).resolve().parent
SHOWREEL_DIR = Path(os.environ.get("SHOWREEL_DIR", Path.home() / "Videos/reprise-showreel"))
FILM = SHOWREEL_DIR / "reprise-showreel-58s-scored.mp4"


def duration(path):
    with wave.open(str(path)) as w:
        return w.getnframes() / w.getframerate()


def speech_lufs(paths):
    """Integrated loudness of the takes played back to back."""
    with tempfile.NamedTemporaryFile("w", suffix=".txt") as listing:
        listing.write("".join(f"file '{p}'\n" for p in paths))
        listing.flush()
        run = subprocess.run(
            ["ffmpeg", "-hide_banner", "-nostats", "-nostdin", "-f", "concat", "-safe", "0",
             "-i", listing.name, "-af", "ebur128", "-f", "null", "-"],
            capture_output=True, text=True, check=True)
    summary = run.stderr[run.stderr.rindex("Summary:"):]
    return float(summary.split("I:")[1].split()[0])


def plan(voice_dir):
    lines = [row.split("\t") for row in (HERE / "voiceover-lines.tsv").read_text().splitlines()]
    takes = [(lid, float(start), voice_dir / f"{lid}.t.wav") for lid, start, _, _ in lines]
    limits = [t[1] - GAP_S for t in takes[1:]] + [FILM_S - 0.15]
    placed = []
    for (lid, cue, path), limit in zip(takes, limits):
        length = duration(path)
        start = min(cue, limit - length)
        overlaps = placed and start < placed[-1][1] + placed[-1][2] + GAP_S / 2
        if cue - start > MAX_PULL_S or overlaps:
            sys.exit(f"{lid}: {length:.2f}s does not fit before {limit:.2f}s")
        placed.append((path, start, length))
        pulled = f"   (pulled {cue - start:.2f}s early)" if start < cue else ""
        print(f"{lid}  {start:6.2f} -> {start + length:6.2f}{pulled}")
    return placed


def main():
    voice, out = sys.argv[1], sys.argv[2]
    placed = plan(SHOWREEL_DIR / "voice" / voice)
    gain = SPEECH_TARGET_LUFS - speech_lufs([p for p, _, _ in placed])
    cmd = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i", str(FILM)]
    graph = []
    for i, (path, start, _) in enumerate(placed, 1):
        cmd += ["-i", str(path)]
        graph.append(f"[{i}:a]highpass=f=70,afade=t=in:d=0.01,volume={gain:.2f}dB,"
                     f"adelay={round(start * 1000)}:all=1[v{i}]")
    graph.append("".join(f"[v{i}]" for i in range(1, len(placed) + 1))
                 + f"amix=inputs={len(placed)}:normalize=0:duration=longest,apad,"
                   f"atrim=0:{FILM_S},aformat=channel_layouts=stereo,asplit[vo][key]")
    graph.append("[0:a][key]sidechaincompress=threshold=0.02:ratio=2.4:attack=15:release=450[bed]")
    graph.append("[bed][vo]amix=inputs=2:normalize=0,alimiter=limit=0.89:level=0[mix]")
    cmd += ["-filter_complex", ";".join(graph), "-map", "0:v", "-map", "[mix]",
            "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-ar", "48000",
            "-movflags", "+faststart", "-t", str(FILM_S), out]
    subprocess.run(cmd, check=True, stdin=subprocess.DEVNULL)


if __name__ == "__main__":
    main()
