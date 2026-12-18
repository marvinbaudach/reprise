# The Showroom design template

`reprise-showroom.design.html` is the "Reprise Showroom" design from the
Claude Design project `476e3050-d03c-4e6b-b376-448b2c137b03`, unpacked from
the browser export of 2026-08-18 (`__bundler/template`). 1666 lines, everything
inline: styles, markup, script.

It lives here so it can be read **without MCP**, including from the Codex
sandbox. It is a template, not source: the page is built as React components
under `showroom/src/`, not as a copy of the monolith.

## How to read it

| Lines | Content |
|---|---|
| 1–93 | Head, fonts (Archivo, Martian Mono), base styles |
| 94–102 | all `@keyframes` |
| 106–139 | Root, background, oil light, grain, progress, header |
| 140–190 | **Hero** with the seek strip |
| 191–209 | Tempo band |
| 210–316 | CH.01 |
| 317–434 | CH.02 |
| 435–599 | CH.03: seek section and mosaic |
| 600–644 | CH.04 |
| 645–701 | CH.05 with availability |
| 702–725 | Footer |
| 729–748 | Lightbox |
| 750–1666 | the script: lifecycle, reveal, counters, background, tilt, lightbox, seek, viz |

The line numbers apply to **this** tracked version. If it is replaced, they
apply anew, so update this table along with it.

## The asset references

The design addresses images and fonts by UUID. The eleven screenshots are the
same ones the Showroom already ships, matched by their `alt` text and file
size:

| UUID in the design | File under `showroom/public/` |
|---|---|
| `79f0c057-…` | `media/showroom/gnome-library.webp` |
| `0e7fb6f1-…` | `media/showroom/android-visualizer.webp` |
| `cb3b83b7-…` | `media/showroom/gnome-podcasts.webp` |
| `6b3f609f-…` | `media/showroom/android-library.webp` |
| `db1cd57e-…` | `media/showroom/gnome-youtube.webp` |
| `a17578d3-…` | `media/showroom/gnome-radio.webp` |
| `49e922b2-…` | `media/showroom/gnome-library-doctor.webp` |
| `aa3e5be6-…` | `media/showroom/android-cover.webp` |
| `709860f9-…` | `media/showroom/gnome-device-sync.webp` |
| `ebd67e6f-…` | `media/showroom/gnome-layout-controls.webp` |
| `37183eb8-…` | `media/showroom/gnome-listening-stats.webp` |
| `8dc5a95b-…` | `brand/reprise-mark.svg` |
| `faa2dd42-…` | `brand/favicon.svg` |

In the Showroom the fonts come from Google Fonts (`index.html`), not as embedded
`woff2`. The script asset `9f3257c1-…` is the runtime of the design tool and
does **not** belong in the Showroom.

## When the design changes

Export again (browser → HTML), then:

```
node -e 'const fs=require("fs");fs.writeFileSync("out.html",JSON.parse(fs.readFileSync("template.json","utf8")))'
```

where `template.json` is the line of the `<script type="__bundler/template">`.
Then replace this file and look at the difference: it is tracked, so `git diff`
shows what the design changed.

---

# The design: progress when loading online content (Android)

`android-download-progress.design.html` is the "Download Fortschritt" canvas
from the Claude Design project `532864f3-da4a-415d-9c4c-4b8513785766`, pulled on
2026-08-25 through the design MCP (`DesignSync get_file`). The runtime
references (`support.js`, `_ds/…/_ds_bundle.js`, `styles.css`) were removed when
it was filed. They belong to the design tool, not to the design. What remains
is plain markup with inline styles, readable without MCP, including from the
Codex sandbox.

## How to read it

Two sections; the second is the older one.

| Section | Content |
|---|---|
| Round 2 (top) | **binding** — variant 1c in all four states |
| Round 1 (bottom) | the three variants offered for the choice: `1a`, `1b`, `1c` |

**1c "Leiste mit Balken"** (bar strip) was chosen; `1a` ("Aktivitäts-Chip",
activity chip) and `1b` (second header) are rejected and remain only as a
comparison. Where round 1 and round 2 differ, round 2 applies.

The four states in round 2, each as a phone frame 300 px wide:

| Order | State | Label | Counter | Bar |
|---|---|---|---|---|
| 1 | Count still unknown | `Preparing artist photos` | none | indeterminate |
| 2 | Running | `Downloading artist photos` | `128 / 412` | 31 % teal |
| 3 | Complete | `Artist photos complete` | `412 / 412` | 100 % teal |
| 4 | With failures | `Artist photos complete` | `397 / 412` | 96 % teal, remainder purple, third line `15 without a photo` |

## The design's numbers

The frame is a phone mock-up at 300 px scale: the values **inside** the card
are to be read as dp, the frame values (radius 26, width 300) are not.

| Item | Value in the design |
|---|---|
| Card, outer margin | `margin: 0 12px 8px` |
| Card, radius | `10px` |
| Card, surface | `#272d38` (one step lighter than the screen background `#22252e`) |
| Card, border | `1px solid #333b48` |
| Card, inner padding | `11px 12px` |
| Header row, distance to the bar | `gap: 8px` |
| Label | `12px`, `#d3dae4` |
| Counter | `12px`, `#5bd6b4` |
| Close `×` | `13px`, `#8f96a3` |
| Bar | height `4px`, radius `999px` |
| Bar, track | `#333b48` (= border colour) |
| Bar, fill | `#5bd6b4` |
| Bar, failure remainder | `#9184d9` (the same colour as the favourite hearts `♥` in the list rows) |
| Third line | `11px`, `#8f96a3` |

On "Online sources" (round 1, `1c`, right frame) the same card sits below the
toggle and above the explanatory text, there without an outer margin (the
screen already has `padding: 0 16px`) and with `padding: 12px`, `gap: 9px`.

The colour values are **description, not specification**: they name which
existing theme token is meant. New colour values do not go into the theme.

## When the design changes

Pull again instead of retyping:

```
DesignSync get_file --project 532864f3-da4a-415d-9c4c-4b8513785766 \
  --path "Download Fortschritt.dc.html"
```

Then replace this file, remove the runtime references in the `<head>`/`<helmet>`
again, and look at `git diff`.
