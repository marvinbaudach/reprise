# The showroom: a project page, a calm design and a familiar film player

## Project-first page (2026-12-05)

This supersedes the portfolio purpose and the chapter order below. The page
promotes the project to people who might use, test or contribute to a music
player; it no longer shows the author or the engineering process. Everything is
plain, factual English, with no first person and no author name.

Order: hero (heading "A music player for GNOME and Android.", film and install
buttons, a licence and stage byline), the film (`#film`, "Reprise in 90 seconds.",
the 91.9-second trailer with an end-card hold of 1.2 s so it rests on the lit card
before the 0.9 s fade), features (`#features`, a captioned grid of eight
screenshots, five desktop and three phone, each with a title and one sentence,
opened in the same lightbox), design details (`#details`, the still and the
interactive spectral seek bar), install (`#install`: the Flatpak repository, the
Android release and the Rhythmbox import), automation (`#automation`), get
involved (`#contribute`: feedback, translation, beginner issues), under the hood
(`#under-the-hood`: three sentences and the source, rulebook, testing and
measurements links), then the footer. The header names Features, Film, Install
and Automation; the current link is the section whose top passed the reading
line last, because the bar is not in page order.

Removed: the author note, the three highlights, the architecture, performance
and quality chapters, the timeline, the code census, the gate strip, the
methodology disclosure and everything the build derived for them. The merge-gate
check count is the one derived figure left. Records under `docs/` stay.

The rest of this file is the earlier design. Where it names the removed chapters
or the author, read it as history.

Approved in the conversation on 2026-09-09. This supersedes the older showroom
entrance choreography and chapter order for this local preview.

## Design

Lead with the running product and Marvin Baudach's responsibility for its design,
architecture and quality. Keep the current dark palette, native screenshots and
source-backed evidence. Show three concise strengths and the film before the
technical case studies. Move the timeline, code census, detailed quality incident,
headless contract and source methodology into optional disclosures. Retain the
full measurements and their trade-off together. Use descriptive navigation.

Text, figures and screenshot frames stay still and readable. Remove scroll
entrances, count-ups, pointer parallax and background drift. The phone keeps its
recorded visualization moving inside its display on desktop and mobile. Keep one
interactive spectral example in the design details, honouring reduced motion.

The 91.9-second trailer (shown as 1:31) uses a central play button, duration badge, seek bar,
elapsed/total time, mute/volume, fullscreen and replay. Playback only follows an
explicit action, never loops, and rests on the end card. Before the first play
the poster shows only the play button and the duration badge. The poster waits as a compact preview, centred at
at most 44rem; the first play widens it to the full frame. From then on,
controls reveal on pointer activity, touch or keyboard focus, and paused
controls stay visible. Native controls are the fallback before enhancement. Preserve the existing source ladder
and no-download-before-play behaviour. Explain loading and playback errors.

## Plain-spoken refinement (2026-11-20)

A critique found the content specific and the frame generic. This refinement
keeps the calm direction above and changes only the frame:

- **No labels above headings.** Chapters, the film, the footer colophon and
  the blocks inside them carry no tracked mono kicker. Each heading is a plain
  sentence that states its fact, with figures read from the same sources as the
  rest of the page (gate count, ledger row). Sub-blocks use sentence-case
  headings in the display face.
- **Chapter shapes differ.** Architecture stacks heading, diagram and pairs of
  points; Performance leads with the ledger; Quality and Automation set the
  heading beside its short case on wide screens; Design opens on a still
  rendering of the spectral seek bar, with the interactive bar in its
  disclosure.
- **Order.** Hero, highlights, film, Architecture, Performance, Quality,
  Design, Automation, then the footer: the timeline and the sources and
  methodology disclosures come first and the page ends on the project colophon.
  The header names the five chapters in that order; the film is reached from
  the hero's first button.
- **About the project only.** The header, the hero byline and the footer carry
  no hire link, no availability or job-search wording and no author skill list.
  The hero note keeps the project credit ("Designed and built by"). The footer
  ends on a colophon: the GitHub link and the licence line. In-page links carry
  no outbound arrow.
- **Type tokens.** No text is set below 11px. `--text-micro` 0.6875rem (11px) is
  the floor for labels that must fit beside a control on a phone;
  `--text-eyebrow` and `--text-data` are 0.75rem (12px) for labels and anything
  clickable. The header navigation is 0.875rem in the display face. Martian
  Mono carries data and every figure that sits in a column with others (ledger,
  code census, timeline spans); figures inside a sentence stay in the display
  face. `--text-faint` is reserved for lines; text uses `--text-muted` or
  stronger for AA contrast.
- **Heading sizes.** `--text-h2` (`clamp(1.5rem, 2.5vw, 2.25rem)`) is the one
  size for every section h2 on the page (the chapters and the film headings), so
  the h1 stays the largest heading. The lightbox title is an h2 inside a dialog
  and stays a small label at 1.05rem; the architecture diagram titles itself
  with an h3 on its own clamp.
- **Skip link.** The skip link sits at `z-index` 60, above the fixed header (40)
  and the scroll progress line (50); at a lower value the focused link would
  disappear under the wordmark.
- **Records stay records.** Text read from Markdown records renders its code
  spans as code. The price paragraph drops the record's lead-in about where the
  price sits and quotes the rest verbatim. The timeline row about the
  single-owner runtime gains a note, at render time, that the runtime and its
  client were later shelved and deleted (ADR 003).

## Delivery scope

This change implements the page and player, verifies their public browser
behaviour and existing showroom contracts, and serves a local preview. The local
commit is titled `The showcase puts the product first and lets the film seek`.
No push or deployment is authorised by this request.

Test boundaries: the delivered page and actual video element, as approved by the
requested local result. Verify explicit playback, seeking while paused/playing,
volume, keyboard focus, fullscreen, end/replay, small screens, reduced motion and
content visibility. Browser tests use an isolated Chromium profile and local media.

## Progress

- Read the workflow, active ownership, existing design and current dev history.
- Base: d7bbde9a0a; isolated branch `feature/showcase-calm-player`.
- No repository lock or coordination board exists in this checkout. Scope is
  `showroom/` only; no other strand's files are edited.
- Existing handover notes describe old film withdrawals; current dev mounts the
  film and includes the 58-second encodes. Those current commits are authoritative.
- Implemented the product-first introduction, three sourced highlights, early
  film, descriptive navigation and optional technical details. Author and contact
  remain visible outside the disclosures.
- Removed entrance, counter, background and diagram animations. The optional
  spectral example remains interactive. The code ratio now renders directly from
  its current data without depending on the removed choreography.
- Implemented the enhanced player and its native-control fallback without adding
  dependencies or changing the film assets.
- Test-first failures covered the central play action, reading order, static
  metrics and diagrams, exhausted video sources and the final displayed time.
  Each regression now passes.
- All 101 showroom tests, TypeScript checking, source lint and the production
  build pass. The browser suite passes against the production preview in an
  isolated Chromium profile, including playback, paused seeking, volume,
  fullscreen, keyboard access, idle controls, end/replay, failed-download
  recovery, touch input and reduced motion. Checked widths: 320, 390, 768 and
  1440 pixels. Screenshots were inspected for the desktop and mobile page,
  player, architecture and performance sections.
- Adversarial review caught three regressions and fixed them: an unfilled code
  ratio after removing the counter animation, indefinitely pending playback when
  every source fails, and the held end card displaying 0:57 instead of 0:58 (the earlier 58-second film). The player floors to whole seconds and shows the full duration, not the held position, once the film has ended; the trailer's 91.9 s floors to 1:31 either way.
- Repository checks passed: project/showroom/Android source quality, shell
  and script self-tests, worktree maintenance tests, gettext, architecture,
  GStreamer availability, accessibility/input/listen-report parity, frontend
  thinness, UX traceability, AppStream, release metadata, Flatpak, GNOME idioms,
  AI hygiene, motion tokens, Rust formatting/lint/documentation and dependency
  audit. The audit reports only the already accepted `paste` advisory. The
  Android gate required the installed SDK path and freshly generated UniFFI
  bindings in this isolated checkout; neither required a tracked Android change.
- `cargo test --workspace` passed: 5,707 tests passed, none failed, and 903 were
  ignored by that suite. All 590 rule-owned display tests then passed separately
  in isolated XDG/D-Bus/Xvfb environments, using four bounded workers. The gate
  excludes its three explicitly declared measurement tools.
- The local preview stage is complete. All edited code files are under 800 lines,
  the diff has no whitespace errors, and no repository lock needs releasing.

## Local review

### Mobile follow-up

The focused mobile review found two layout defects that the earlier overflow
checks did not detect: the performance-table caption retained table-caption
layout inside a block table and collapsed to a narrow column; the landscape
video exceeded the usable height below the fixed header. The caption now uses
the reading width with larger type. Short landscape viewports cap the inline
video height while fullscreen keeps the complete viewport.

Both defects were reproduced by failing browser assertions before the CSS fixes.
The permanent browser suite now also checks touch pause, finger-drag seeking
without resuming playback, and landscape fullscreen height. Additional review
sizes are 320×568, 360×800, 390×844, 430×932, 844×390 and 768×1024. Expanded
technical evidence is included in the mobile review.

The follow-up passed project/showroom source quality, all 101 showroom tests,
the browser suite against the production build, and the additional mobile
walkthrough with inspected screenshots. Rust formatting, workspace Clippy,
all 5,707 workspace tests and the dependency audit were rerun and passed. No
native, Android, packaging or workflow files changed in this follow-up. All
edited code remains under 800 lines. Its local commit is titled
`The showcase stays readable on phones in both orientations`.

### Preview and verification

The phone visualization was restored after the mobile review, as explicitly
requested. It reuses the existing recorded track, renderer and playback policy.
Browser checks observe consecutive changing canvas frames on desktop and mobile,
verify that the canvas stays inside the phone, and verify that drawing stops
offscreen and under reduced motion. The screenshot frame and reading surface
retain the calmer layout. The regression first failed against the static phone.
Project/showroom source quality, all 101 showroom tests and the production
browser checks passed. Rust formatting, Clippy, workspace tests and dependency
audit passed as well; the workspace run completed on retry after an initial
SIGTERM without an assertion failure. The local commit is titled
`The phone keeps its visualization alive`.

Run `npm run dev -- --host 127.0.0.1 --port 4175 --strictPort` from `showroom/`,
then open `http://localhost:4175/reprise/`. The current session also serves the
production build at `http://127.0.0.1:4176/reprise/`.

Run `npm run test:browser` with Chromium installed at `/usr/bin/chromium`.
`CHROMIUM` overrides the executable and `SHOWROOM_URL` overrides the preview URL.
The harness creates an isolated browser profile and removes it when finished.

The existing GitHub contact route and supplied film/poster are retained. No
unverified claims, contact details or new media have been introduced. Firefox,
Safari and physical phones remain manual cross-browser checks; the automated
touch and narrow-screen checks use Chromium emulation.

The repository gates were invoked individually on this local branch. A clean
integration-wrapper run against the latest `dev` is deferred until integration;
`dev` advanced independently while this preview was being verified. This record
does not claim a hosted CI result or permission to push, merge or deploy.

## Desktop song scene — local preview

The GNOME capture replaces the desktop hero image. A segmented spectrum
and a slowly rotating, cover-derived color disc bring the right sidebar to life.
The sharp cover stays stationary and readable. The phone moves to the lower left
so both visualizations remain visible. The hero screenshots carry no caption
or platform label over the product UI. The enlarged screenshot carries the same
scene and zoom geometry.

The source is a 2000 × 1760 capture of the demo library playing Harbour Clock.
The `gnome-visualizer` WebP ladder contains 800, 1200, 1600 and 2000 pixel widths;
the capture is never upscaled, so it tops its own ladder.
`desktop-cover.webp` crops its existing artwork; `desktop-cover-glow.webp` is a
small, preblurred derivative, rotated by CSS every 25 seconds. No full-frame
video or external player is loaded for this effect. The bars reuse the existing
recorded visualization loop; they are illustrative and are not an analysis of
Harbour Clock. The screenshot's track metadata remains part of the capture.

Both canvas scenes and the disc stop outside the viewport, in a hidden document,
under reduced motion, and when the hero is covered by its modal. The static
capture remains usable without JavaScript. Canvas dimensions have a small lower
bound for legible segments and an upper bound for enlargement; simulation
catch-up paints at most once per browser frame.

The implementation plan is one bounded local stage: reproduce the missing
animation in the browser, add the capture and scene, verify desktop/mobile/modal
behavior and performance, run project gates, review the diff, and commit as
`The desktop showcase keeps its song scene alive`. Publication follows local
review. There is no separate repository coordination board for showroom work.

The first browser regression failed because no desktop canvas existed. The new
browser checks observe successive changing frames and disc transforms, check
phone/sidebar separation at desktop and mobile sizes, exercise the enlarged
scene, and verify offscreen, covered and reduced-motion pauses. The existing
film controls, touch seeking, responsive layout and keyboard checks remain.

Review found and corrected unnecessary rendering work. Glow fills now touch only
their radial bounds, constant band colors are cached, and the hero requests a
120-pixel cover (about 4 KB); its larger derivative is requested only in the
lightbox. The animation still uses the same spectrum,
colors and simulation cadence. This avoids full-canvas fills for every bar.

Before the phone follow-up, three local Lighthouse 13.4.1 runs per mode measured mobile performance
95/95/95 and desktop 100/100/100. Median LCP was 2.929 seconds on mobile and
0.586 seconds on desktop; CLS was zero throughout. Median mobile TBT was
17.5 ms, with zero on desktop. Mobile LCP remains above the good threshold;
these navigation audits do not measure field INP or prove deployed Web Vitals.
Browser interaction checks and native gates ran separately from the timing
measurements. Physical-device and Firefox/Safari review remain manual checks.

### Phone atmosphere and hover follow-up

Local review requested the moving oil-like atmosphere on the phone as well and
reported a different hover response. A failing browser check reproduced the
phone's fixed border color overriding the shared hover token. The phone now
sets the resting token, so hover and keyboard focus use the shared edge color.
A second failing check reproduced the absent phone atmosphere. A slowly drifting
CSS color layer now accompanies the spectrum in the hero and enlarged phone.
It uses the same visibility, modal and reduced-motion policy as the other scene.

The Chromium harness now starts with an actual hover-capable pointer, then
switches to touch emulation for phones. Browser checks cover hover-color parity,
phone atmosphere movement, offscreen/covered pauses, enlargement and reduced
motion. The original atmosphere and sharper app controls remain in the capture;
this is an illustrative website loop rather than a live audio analysis.

### Completed local verification

After the phone follow-up, all 101 showroom tests, source quality, TypeScript
and the complete browser suite passed again. The final local Lighthouse runs
remain 95/95/95 on mobile and 100/100/100 on desktop. Median LCP is 2.928 seconds
on mobile and 0.666 seconds on desktop, CLS is zero, and median TBT is 4 ms on
mobile and zero on desktop. Field INP and mobile LCP remain the stated limits.

Every command from the repository merge-readiness gate passed locally, including
Rust formatting, Clippy, documentation, workspace tests, 590 isolated rule-owned
display tests and the dependency audit (only the accepted paste advisory).
The final phone changes touch only showroom code; the affected source-quality,
showroom, browser and performance checks were rerun. All changed code files are
under 800 lines. Review found no remaining defect in the implemented scope.

This is a committed local preview. The commands ran individually before commit;
a clean integration-wrapper run and hosted CI belong to subsequent integration.
Safari/Firefox and physical-device checks remain manual. The worktree's temporary
lock is released at completion; no unrelated checkout or user library was changed.

### Stronger phone oil movement

The local review asked for a more visible flow. The phone now travels farther,
rotates through a wider arc, and completes each leg in 14 rather than 24 seconds.
A negative delay starts the loop in motion; slightly stronger color makes the
movement easier to see. Visibility and reduced-motion pauses remain unchanged.
Showroom lint, the production build and the complete browser suite passed;
the enlarged phone was visually inspected. Native sources are unchanged from
the preceding full gate run. Lighthouse was not rerun for this CSS-only tuning.

### Native phone visualization shape

Review identified the square-edged web overlay as different from the actual
Android capture. The overlay now follows the native 272 dp square, its 18 dp
corner radius, and `AmbientTrueBlack`. Its placement aligns with the capture's
664-pixel square at (208, 592), preserving the existing shadow and atmosphere.
The browser regression first failed on the non-square overlay, then passed on
desktop, mobile and enlarged views. Its corner ratio comes from the Android
source, so changes to the native shape require an explicit website decision.
Showroom lint, TypeScript, all 101 tests and the complete browser suite passed.
The enlarged result was visually compared with the original Android screenshot.
Native sources remain unchanged; their preceding full gate evidence still applies.

## Desktop hero — Copper Hours capture (2026-12-06)

The desktop hero is now a 2560 × 1440 capture of the fictional demo library
playing Copper Hours by Dahlia Reyes: the full sidebar with every module enabled
and the Visualizer tab in the right panel. The phone beside it plays the same
song. The `gnome-visualizer` WebP ladder contains 800, 1200, 1600, 2400 and
2560 pixel widths.

The desktop song scene described above stays, re-aligned to this capture: the
coordinates in `desktop-scene.css` name the new pixel rects, and the three
`desktop-cover*` derivatives are made from the Copper Hours cover. The hero phone
moves beside the sidebar so it no longer covers it on the flatter 16:9 frame.

## Desktop hero — double scaling (2026-12-06)

The Copper Hours capture above was shot at scaling 1, so the 2560 px frame held a
2560 px wide window: on the page the type was tiny, the sidebar and the Now
Playing panel were narrow strips and the title column was mostly empty. It is
re-shot at double scaling with a 1760 × 990 logical window and reduced to the
same 2560 × 1440 frame. Type and controls are about 1.45 times larger, every
column through Rating is in view, and the sidebar still shows every module.

The song scene's rects are re-measured on the new frame, and the hero phone
moves to `left: 15%`, right of the wider sidebar. The ladder widths and the
cover derivatives are unchanged.

## The listener (2026-12-25)

Requested by the owner to make the page livelier. A figure with headphones stands behind the upper
edge of the seek card in `#details` and shows what the bar shows: it nods deeper where the track is
louder, and the rings and the edge of the figure take the spectral colour at the playhead or under
the pointer. The seek data holds no beat, so the tempo of the nod is fixed and only its depth is
measured. This is the one exception to the still page outside the product shots; text and screenshot
frames stay as they are.

It also has a face and looks alive, on the owner's wish: eyes and head follow the pointer, or the
last touch, and return to the track and to the visitor when the pointer rests for four seconds. It
blinks at irregular intervals and winks when the pointer reaches its face. `lib/listenerLife.ts`
holds all of that.

The figure is modelled in Blender, not generated: `scripts/showroom-listener/listener.py` writes the
mesh and one lit sphere per material, `pack.py` packs both into `public/media/listener/` (about
350 KB). `listenerModel.ts` draws them with WebGL 2 and no library: a normal looks up its light on
the sphere of its material. The still picture is in the prerendered page and is a capture of the
rest pose; the model loads when the card is within 600 px. Drawing hangs on the page's one frame
loop, so it stops out of view, behind an enlarged view and in a hidden tab. Under reduced motion the
figure keeps its rest pose and only follows the colour. Without WebGL 2 or a graphics card the still
picture stays. It is decoration and hidden from assistive technology.
