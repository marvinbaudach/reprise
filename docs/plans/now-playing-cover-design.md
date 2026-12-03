---
slug: now-playing-cover-design
worktree: /home/marvin/Projects/reprise-now-playing-cover-design
branch: feature/now-playing-cover-design
phase: refactored
codex_session:
created: 2026-12-03
---
# The Now Playing cover casts its own colours, keeps a contour, and tints its ground

Facts below are measured against `origin/dev` at `f736ff201b`. Line numbers
are starting points, not fences: a file list in this plan says where the work
starts, and stopping is right only when the contract itself is wrong.

## Goal

Three treatments for the Now Playing panel, all static per cover:

1. the cover's **shadow** takes the colours of its artwork;
2. the cover keeps a one-pixel **contour**;
3. the column's **ground** takes the cover's cast without losing contrast.

The owner chose them on 2026-12-03, after a grill that put each against its
history. A fourth idea, a grain over the backdrop, was dropped there.

## What history says — the reason for every "never" below

| Idea | What was built | What became of it |
| --- | --- | --- |
| Contour | 2026-08-04 (#256): a one-pixel outset rim in the cover accent, alpha `0.18 + 0.10·pressure + 0.22·swell` | Removed 2026-09-12 (#929). AC-24 since: "one static shadow and no seam"; NPP-2: "shadow, no hairline". |
| Contour | 2026-07-18 and 2026-09-09 (#891): a static `inset 0 0 0 1px` rim | Never visible. GTK paints an inset shadow under the widget's content, and the cover is opaque. A working static contour has never been seen here. |
| Colour from the cover | `style/cover_accent.rs`, one accent colour by median cut | Gone. NPP-13: "The effective accent is independent of the cover." |
| Colour from the cover | A sweep of three dominant colours | Rejected by measurement (AC-24): half the library's covers are greyscale or near-black and yield no colour. "The drifting clouds are the artwork itself, not colours extracted from it." |
| Column tint | — | Decided against on 2026-07-18. NPP-3, "Glow instead of full tint": "the base surface stays neutral so the lyrics contrast stays constant over the whole height." |

What follows from it, and binds every task:

- **Nothing here reacts to the music.** No pressure, swell, kick or spectrum
  reading reaches the shadow, the contour or the cast. They change when the
  cover changes and at no other time.
- **No palette.** The shadow is built from the artwork's own pixels. The cast
  uses one mean and falls back to "none" by itself on a cover without one.
- **No stylesheet is reloaded per track.** A provider reload restyles the whole
  window. Everything per cover is painted.

## The picture — binding, in both appearances

**Shadow.** A red cover lies on a deep red shadow. A cover that is blue on the
left and yellow on the right casts both, each under its own side. A greyscale
or black cover casts the near-black shadow it has today. Directly under the
cover's edge sits a narrow neutral contact shadow, so the cover still rests on
something. Size and softness are today's.

**Contour.** In dark appearance: a faint light line on the cover's own
outermost pixel and a dark line directly outside it. In light appearance the
two tones swap by themselves, because they are the panel's foreground and
ground tones. A near-black cover keeps its outline on the dark panel, a white
one on a light panel. On a cover that already stands off its ground, nothing
is seen.

**Ground.** The whole column leans towards the cover: a hint of navy under a
blue cover, of maroon under a red one, pastel in light appearance. It is a
cast, not a fill. In dark appearance yellow and orange covers give olive and
brown, because there is no yellow at that luminance; the owner has seen this
and accepted it. Text looks exactly as legible as today. Under a cover without
a cast the panel is today's panel. That will be about half the library.

The accent glow of NPP-3 stays as it is, in the accent colour.

## What exists today

- `now_playing/now_playing_head.rs`, `build_head` (l. 32): `cover` and
  `outgoing_cover` (`gtk4::Image`, class `reprise-now-playing-cover`, l. 33–50)
  in the `cover_transition` overlay, wrapped by `CoverLift::new_still` (l. 54),
  in `cover_stack` with the pages `track` and `external` (l. 62–65), appended
  to `head` (l. 109). Layer order in `artwork_overlay` (l. 126–128): bloom,
  clouds, `head`.
- `now_playing/surface_css.rs` l. 24–26: the cover's
  `box-shadow: 0 12px 30px @reprise_cover_shadow`.
- `now_playing/now_playing_effects.rs`: the artwork reaches bloom and clouds
  at four places, two calls each — cleared at l. 89–92 and l. 152–155, set at
  l. 112–113 (external) and l. 178/182 (track):
  `set_cover(texture, generation, stage)`.
- `now_playing/now_playing_light.rs` l. 102–111, `sync_bloom_activity`: the one
  place that rests bloom and clouds (Song Visuals off, not music, column
  hidden).
- `now_playing/now_playing.rs` l. 221–223: the stage root, a vertical
  `gtk4::Box` with class `reprise-now-playing-stage`; it spans the full column
  height. The panel struct and its constructor live in this file.
- The column's ground is painted in exactly two places: the stage's CSS
  `background-color: @sidebar_bg_color` (`surface_css.rs` l. 13) and the scrim
  inside the cloud's draw (`cover_cloud.rs` l. 503 calls `cover_scrim::paint`;
  `cover_scrim.rs` l. 78 and l. 93 read
  `style::accent::sidebar_background_rgb()`).
- `cover_glow.rs`: `blurred_surface` (l. 14) and the private
  `rasterized_surface` (l. 31) and `blur_surface_in_place` (l. 44).
  `now_playing/cover_bloom.rs` l. 184: the private `texture_from_surface`.
  `now_playing/cover_bloom_area.rs` is the house pattern for a widget subclass
  with its own `snapshot`.
- `crates/reprise-view/src/colour.rs`: `Rgb`, sRGB, linear and OKLab
  conversions. `style/color_math.rs`: `relative_luminance`, `contrast_ratio`.
  `style/panel_contrast.rs`: the fourteen `PANEL_ROLES` and their minimums.
  `style/theme.rs` l. 226–272: the six palettes.
- `ui/motion.rs`: `timed`, the `AMBIENT` token (400 ms), `animations_enabled`.
- File caps, 800 lines: `cover_cloud.rs` 741, `now_playing_tests.rs` 737,
  `style/theme.rs` 752, `now_playing.rs` 695. New code goes into new sibling
  modules; an edit in one of these four stays a few lines. Do not trim
  comments or blank lines to fit.

## Tasks

Work test-first, in this order. **One commit per task, and each of tasks 2, 3
and 4 carries its code, its tests, its sheet and its rule text in that one
commit.** The owner judges each treatment separately before landing; a
rejected one is taken back by reverting its commit.

### Task 1 — one fan-out for the artwork layers

Refactor only. A private method on `NowPlayingPanel` in
`now_playing_effects.rs`,
`set_artwork_layers(&self, texture: Option<&gdk::Texture>, generation: u64, stage: ArtworkStage)`,
replaces the four pairs of `bloom.set_cover` / `cloud.set_cover`. No behaviour
changes and no test changes. Tasks 2 and 4 each add one line to it.

### Task 2 — the shadow is the artwork (NPP-19)

**Pure part, in `reprise-view`** (new `crates/reprise-view/src/shadow_tone.rs`):
`shadow_tone(pixel: Rgb, lightness: f64) -> Rgb` sets the pixel's OKLab
lightness to `lightness`, keeps its hue, and keeps its chroma unless the
result is not displayable, in which case chroma is reduced by bisection until
it is. Tests there: the output's OKLab lightness is the target within 0.01;
the hue angle is the input's within 2° wherever the input's chroma is above
0.02; a neutral input gives a neutral output; every output channel is in
range for a sweep of 4096 inputs.

**The layer, in `reprise-gnome`** (new `now_playing/cover_shadow.rs`): a
widget subclass with its own `snapshot`, allocated the cover's 184 px box and
drawing one texture outside that allocation. `CoverShadow::new()`,
`widget()`, `set_cover(&self, texture: Option<&gdk::Texture>)`. The texture is
built once per cover:

1. rasterize the cover to `SHADOW_COVER_EDGE = 64` px
   (`cover_glow::rasterized_surface`, raised to `pub(in crate::ui)`);
2. pass every pixel through `shadow_tone` with `SHADOW_LIGHTNESS = 0.22`;
3. place the result in a transparent canvas of 96 px (16 px margin on every
   side) through a rounded clip of the cover's radius scaled to the raster
   (`12 · 64 / 184`);
4. blur it, alpha included, with `cover_glow::blur_surface_in_place` (raised
   to `pub(in crate::ui)`), sigma `15.0 · 64 / 184` — the standard deviation
   of today's 30 px CSS blur, in raster pixels.

It is drawn scaled by `184 / 64`, shifted 12 px down, at
`SHADOW_ALPHA = 0.60`. Keep lightness, alpha and sigma as parameters of a
private `_with` function, as `blurred_surface_with_sigma` does, so the sheet
can render other strengths. If rasterizing or blurring fails, log a warning
and draw the neutral shadow. `set_cover(None)` draws the neutral shadow too:
the same path on a flat mid-grey cover, built once and kept.

**Wiring.** In `build_head`, a new overlay takes `cover_stack`'s place in
`head`: its child is the shadow's widget, `cover_stack` is its first overlay.
One shadow therefore serves the track page and the external page. The panel
keeps the `CoverShadow` handle (`HeadWidgets`, then the panel struct in
`now_playing.rs`), and `set_artwork_layers` calls `shadow.set_cover(texture)`.
The shadow has no rest state and takes no part in `sync_bloom_activity`.

**The contact shadow** stays CSS. `surface_css.rs` l. 26 becomes
`box-shadow: 0 2px 6px @reprise_cover_shadow;`. The token and its alpha do
not change.

**Rule.** Add after NPP-18 in `docs/ux-rules.md`:

> - **NPP-19** [active] [gtk] — **The panel cover's shadow is its own
>   artwork.** The cover lies on one static shadow of two layers. The wide one
>   is the cover itself: rasterized small, every pixel brought to the same low
>   lightness with its hue kept, blurred, and laid 12 px below the cover in
>   the footprint of the former `0 12px 30px`. A cover therefore casts its own
>   colours, and a greyscale or near-black one casts the near-black shadow it
>   always had. The narrow one is a neutral contact shadow directly under the
>   edge. The wide layer is built once per cover from its pixels, never from a
>   colour extracted out of them (AC-24's palette finding). Neither layer
>   reacts to the music, and both are there in every state the cover is, the
>   placeholder and external artwork included. This supersedes "variant 4b's
>   static shadow" in AC-24.

Append to the end of AC-24's paragraph (after "…a widget nobody can see."):
`*Amended 2026-12-03: the panel cover's shadow is NPP-19 and its contour
NPP-20; "variant 4b's static shadow" and "no seam" above are superseded by
them. Unchanged: nothing on the panel cover reacts to the music.*` Task 3
relies on this sentence; if task 3 is later reverted, the sentence loses its
contour half in that revert.

**Tests.**

- `npp_19_the_wide_layer_keeps_the_former_footprint` (plain test): the offset
  is 12 px, the sigma equals `15 · 64 / 184`, and the 16 px margin is at least
  three sigma.
- Display, `#[ignore = "requires a display; run via xvfb-run"]`:
  `npp_19_a_red_cover_casts_a_red_shadow` (in the rendered head, the pixel
  20 px under the middle of the cover's bottom edge has red above green and
  above blue, and is darker than the ground beside the shadow);
  `npp_19_a_grey_cover_casts_a_neutral_shadow` (the same pixel has channels
  within 6 of each other);
  `npp_19_the_placeholder_keeps_a_shadow`;
  `npp_19_the_shadow_never_follows_the_music` (feeding pressure and swell
  through the panel's own light fan-out leaves the shadow's texture and
  opacity unchanged).
- `now_playing_tests.rs` l. 222 follows the new CSS string. Do not add tests
  to that file; it is at 737 lines.
- Sheet, ignored measurement test `render_cover_shadow_sheet_ppm`: see
  "Sheets".

### Task 3 — the cover keeps a contour (NPP-20)

A `gtk4::Box` with `can_target(false)` and class
`reprise-now-playing-cover-edge`, sized as the cover, added as the **last**
overlay of the overlay from task 2 — above `cover_stack`, so it lies over the
artwork of both pages. It must be a sibling above the cover: an inset shadow
on the cover itself is painted under the artwork and is never seen.

CSS, in `surface_css.rs`:

```
.reprise-now-playing-cover-edge {
  border-radius: 12px;                 /* RADIUS_SURFACE */
  border: 1px solid alpha(@sidebar_fg_color, 0.16);
  box-shadow: 0 0 0 1px alpha(@sidebar_bg_color, 0.40);
}
```

The two alphas are named constants in `style/tokens.rs`
(`NOW_PLAYING_COVER_EDGE_INNER_ALPHA`, `NOW_PLAYING_COVER_EDGE_OUTER_ALPHA`),
written as the neighbouring alpha tokens are. No transition, no animation, no
state class. The box holds no handle in the panel: nothing ever talks to it.

**Rule.** Add after NPP-19:

> - **NPP-20** [active] [gtk] — **The panel cover keeps a contour that never
>   reacts.** One static pixel in two tones: the panel's foreground tone at
>   16 % on the cover's own outermost pixel, the panel's ground tone at 40 %
>   directly outside it. The tones swap with the appearance, so a near-black
>   cover keeps its outline on a dark panel and a white one on a light panel,
>   while a cover that already stands off its ground shows none. It is
>   painted by a sibling above the cover, because an inset shadow on the cover
>   itself lies under the artwork. It carries no colour of the cover and
>   answers no reading of the music. This supersedes "no hairline" in NPP-2
>   and "no seam" in AC-24: what was rejected there was a seam that moved.

Append to the end of NPP-2: `The cover's shadow is NPP-19's, and "no
hairline" is superseded by NPP-20's contour.`

**Tests.** On rendered pixels, because a `css.contains` proves emission and
never visibility:

- display: `npp_20_a_black_cover_shows_a_light_contour_on_a_dark_panel` (the
  cover's outermost pixel ring is lighter than a pixel 4 px inside it);
  `npp_20_a_white_cover_shows_a_dark_contour_on_a_light_panel` (darker than
  4 px inside);
  `npp_20_the_contour_lies_over_external_artwork_too`;
- plain: `npp_20_the_contour_is_static` (the rule carries no `transition` and
  no `animation`, and `cover_shadow.rs` and the contour's construction take no
  pressure, swell or kick).
- `npp_2_the_cover_sits_fifty_px_down_and_the_title_thirty_four_below_it`
  stays green **untouched**. If it fails, the wiring moved the cover; fix the
  wiring.
- Sheet: `render_cover_contour_sheet_ppm`.

### Task 4 — the ground takes the cover's cast (NPP-21)

**Pure part, in `reprise-view`** (new `crates/reprise-view/src/ground_tint.rs`):

```
ground_tint(cover_mean: Rgb, ground: Rgb, chroma_cap: f64) -> Rgb
  c      = min(chroma_cap, max(0, chroma(cover_mean) - 0.015) * 0.6)   // OKLab
  hue    = hue(cover_mean)
  result = the colour of that hue and chroma whose WCAG relative luminance
           equals ground's (bisection on OKLab lightness);
           if it is not displayable, reduce c by bisection until it is
  c == 0 returns ground itself, bit for bit
```

`TINT_CHROMA_DEADBAND = 0.015`, `TINT_CHROMA_GAIN = 0.6`,
`TINT_CHROMA_CAP = 0.035`. The deadband and the gain make the cast grow from
zero, so no cover sits on a threshold. Tests there, over a sweep of 4096
means and the six palette grounds (as literals in the test): relative
luminance differs from the ground's by at most 0.005; the result's chroma
never exceeds the cap; every channel is in range; a mean with chroma below
the deadband returns the ground bit for bit; two means one 8-bit step apart
give results at most two 8-bit steps apart.

`scripts/check-frontend-thinness.sh`: `reprise-view` grew in tasks 2 and 4, so
`view_floor` is set to the sum the script measures, in the commit that grew
it. That line is the only edit to the script.

**The layer, in `reprise-gnome`** (new `now_playing/panel_tint.rs`), two
things:

- `PanelTint`, shared state behind an `Rc`: the current cover's mean, the
  previous one, and a cross-fade progress. `ground(&self) -> [u8; 3]` returns
  the effective ground for the *current* theme and appearance — it calls
  `style::accent::sidebar_background_rgb()` every time, so a theme or
  appearance switch needs no signal — mixed between the previous and the
  current cast by the progress, in linear light. `set_cover(texture)` takes
  the mean of `cover_glow::rasterized_surface(texture, 16)` in linear light;
  `None` means no cast. `set_resting(bool)` forces "no cast".
- `TintedStage`, a `gtk4::Box` subclass whose `snapshot` appends one colour
  rectangle over its whole allocation when `ground()` differs from the plain
  ground, then chains up. GTK has painted the CSS background before it and
  paints the children after it. The stage root in `now_playing.rs` l. 221–223
  becomes this type; its class, orientation and children do not change.

A change of the effective cast starts `motion::timed` with `motion::AMBIENT`
and a callback target that sets the progress and redraws the stage and the
cloud area; a running fade is replaced, not stacked. Without animations
(`motion::animations_enabled()`), it switches hard. The same cover delivered
again — a higher artwork stage of the same image — starts no fade when its
mean is unchanged.

**The scrim ends in the same ground.** `cover_scrim::paint` gains a
`ground: [u8; 3]` parameter, `build_scrim` and `build_left_fade` use it
instead of reading the palette, and the scrim cache's key gains the colour.
`CoverCloud` receives the `Rc<PanelTint>` once (a setter next to
`set_pinned`) and passes `tint.ground()` at `cover_cloud.rs` l. 503. Do not
change `scrim_alpha`. `cover_cloud.rs` is at 741 lines: this is a setter, a
field and one argument.

**Wiring.** `set_artwork_layers` calls `tint.set_cover(texture)`.
`sync_bloom_activity` calls `tint.set_resting(pinned)`. The panel struct holds
the `Rc<PanelTint>`.

**Rule.** Add after NPP-20:

> - **NPP-21** [active] [gtk] — **The ground takes the cover's cast and keeps
>   its luminance.** While the backdrop is live (AC-24, AC-26), the whole
>   column's ground leans towards the mean colour of the cover: its hue, a
>   chroma capped at 0.035 (OKLab), and exactly the relative luminance of
>   `@sidebar_bg_color`. Contrast is a ratio of luminances, so every text role
>   of NPP-17 keeps its ratio under every cover; that is what "neutral"
>   protected in NPP-3. A cover without a cast — greyscale, near-black, or
>   colours that cancel — leaves the ground as the stylesheet paints it, and
>   the cast grows from zero, so no cover sits on a threshold. The cast is
>   painted, never restyled: no stylesheet is reloaded for a track. A cover
>   change cross-fades it with the Ambient token and switches hard without
>   animations (MOT-7). It rests with the backdrop, and the scrim under the
>   clouds ends in the same ground. This supersedes "the base surface stays
>   neutral" in NPP-3, "panel surface remain standing" in NPP-13 for the cast
>   alone, and the last sentence of NPP-18. The accent glow of NPP-3 is
>   unchanged.

Append to the end of NPP-3: `Since NPP-21 the base surface may carry the
cover's cast; what stays constant is its luminance, and with it the contrast
this rule protects.` To the end of NPP-13: `The one part of the panel surface
that follows the cover is the ground's cast (NPP-21).` To the end of NPP-18:
`NPP-21's cast is the one cover-derived colour under the text: it does not
react and it holds the surface's luminance, so the contrast stays the
stylesheet's.`

**Tests.**

- plain, in `style/panel_contrast.rs`:
  `npp_21_every_panel_role_keeps_its_minimum_on_a_tinted_ground` — the
  fourteen `PANEL_ROLES`, the six palettes, a sweep of 512 means: each role
  still meets its minimum against `ground_tint(mean, sidebar_bg, cap)`;
- plain: `npp_21_the_cast_is_painted_not_restyled` (`panel_tint.rs` contains
  no `CssProvider`);
- display: `npp_21_a_red_cover_tints_the_list_ground` (a pixel in the tab
  content, well below the head, has red above green and blue, and its
  relative luminance is the plain ground's within 0.01);
  `npp_21_a_grey_cover_leaves_the_ground_alone` (that pixel equals the plain
  ground);
  `npp_21_the_scrim_ends_in_the_tinted_ground` (no step in any channel above
  2 between the last row of the artwork band and the first row below it, in
  the left margin);
  `npp_21_the_cast_rests_with_the_backdrop` (Song Visuals off: the pixel
  equals the plain ground);
- `ac_24_the_scrim_cache_reuses_only_the_same_theme_appearance_and_width`
  (`cover_scrim_tests.rs` l. 63) gains the ground in its key and keeps its
  name.
- `npp_18_head_band_keeps_body_text_outside_every_artwork_layer` and
  `npp_13_cold_cover_resolves_before_the_outgoing_cover_fades` stay green
  untouched. If one fails, stop and report it; do not loosen it.
- Sheet: `render_ground_tint_sheet_ppm`.

### Sheets

Three ignored measurement tests in the pattern of
`render_blur_strength_sheet_ppm` (`cover_glow.rs`), each in its treatment's
own test file and commit. Rows: five generated covers — one saturated colour,
two colours side by side, greyscale with detail, near-black, white — and one
row for every image named in `COVER_DESIGN_SHEET_SRC` (a colon-separated list
of paths, read only, optional). Each sheet is rendered twice, on the dark and
on the light ground of the default theme. The first column is always today's
look, so each sheet carries its own control arm.

- `render_cover_shadow_sheet_ppm` → `COVER_SHADOW_SHEET_PPM`: today's black
  `0 12px 30px` at 0.42 (the neutral path at lightness 0), then the wide layer
  at lightness/alpha 0.16/0.55, 0.22/0.60 and 0.30/0.70, each with the
  contact shadow.
- `render_cover_contour_sheet_ppm` → `COVER_CONTOUR_SHEET_PPM`: no contour,
  then inner alpha 0.10, 0.16 and 0.24 with the outer at 0.40. Composed in
  Cairo with the same two strokes the CSS draws; say so in the test's doc
  comment. The display tests of task 3 are what prove the real CSS.
- `render_ground_tint_sheet_ppm` → `COVER_TINT_SHEET_PPM`: the cover's
  thumbnail, the plain ground, then the ground at chroma cap 0.02, 0.035 and
  0.05.

### Verification Codex runs

**This section replaces the gate battery of `AGENTS.md` for the code phase.**
The orchestrating session runs the full battery before landing.

- `cargo fmt --check`
- `cargo clippy --all-targets --workspace -- -D warnings`
- `cargo test -p reprise-view`
- `cargo test -p reprise-gnome --bins <filter>` for the modules touched, and
  once the whole `reprise-gnome` test binary before the last commit
- `scripts/check-ux-traceability.sh`
- `scripts/check-frontend-thinness.sh`
- the new display tests, one process each, through
  `scripts/check-display-tests.sh`

Do not run `cargo test --workspace` and do not start the app. The active-rule
count rises by exactly one per new rule. No rule tag and no gate script is
edited to reach a number; the only script edit in this plan is `view_floor`.
An existing test that reads pixels back and now fails is a finding to report,
not an assertion to loosen. Write nothing into the worktree besides the
commits: logs and sheets go to a scratch directory.

## Evidence the pipeline gathers after the code phase

Not Codex's work; the orchestrating session does this and shows the images.

1. `scripts/check-merge-readiness.sh` on a clean worktree, and
   `scripts/check-newest-clippy.sh`.
2. The three sheets, with the generated covers and six real ones. The owner
   allowed on 2026-12-03 reading six folder images from `~/Music`, chosen by
   colour: saturated, two-coloured, greyscale, near-black, white, yellow or
   orange. They are read, never written; the real database is not opened.
3. The real window, before and after, in both appearances: two plain
   `cargo build` binaries (task 1's commit and the branch head), the isolated
   headless recipe from `AGENTS.md`, fixture tracks carrying copies of those
   covers.
4. `measure_cover_cloud_raster_build_cost` on both commits: what a cover
   change costs before and after.
5. A start command for the owner: the branch binary on the real display with
   its own session bus and its own data, cache and state directories, seeded
   with the fixture tracks. The owner starts it; no agent opens a window on
   the live desktop.

Headless runs use the Cairo renderer. The look under the GPU renderer is the
owner's, **before** landing.

## Acceptance

The owner looks at the sheets, the pairs and the branch build, and gives a
verdict per treatment and a strength per treatment. A chosen strength other
than the start value changes its constant and the number in its rule in one
commit. A rejected treatment is reverted as its one commit; after a revert,
`view_floor` is set to the measured sum again and the amendment sentence in
AC-24 is corrected. Then the branch lands as one pull request.

One thing to look for: the accent glow keeps the accent colour while the cast
takes the cover's. Whether the two fight under some covers shows only in the
branch build.

## Not in this plan

- **Grain over the backdrop.** Proposed on 2026-12-02 only to hide 8-bit
  banding. The owner looked at the blur on a real display on 2026-12-03 and
  saw none; dropped in the grill.
- Blur in linear light: not selected.
- A colour for the accent glow from the cover: NPP-13 keeps the accent
  independent of the cover.
- `blur_reduced_thumbnail`'s unbounded sigma in `reprise-core`: a known gap,
  outside this work.
- High contrast: no surface in the app handles it today.
- MCP and Android. These treatments are presentation of the GTK panel; they
  read and change nothing a caller could name, so there is nothing to expose.
  The Android scene has its own light.

## Parallelität

The cut was attempted, again after the grill on the surviving three
treatments, and does not hold.

- **By treatment:** all three build in the same function (`build_head` or the
  stage beside it), and shadow and cast each add a consumer to the same
  artwork fan-out (`now_playing_effects.rs`) and a field to the same struct
  (`now_playing.rs`). Shadow and contour also share the overlay that task 2
  introduces, the cover's CSS in `surface_css.rs` and one sentence of AC-24.
- **By place** (the cover as an object: shadow and contour — against the
  ground: the cast): closer, and it fails at the fan-out. Shadow and cast
  both have to hear "a cover arrived, a cover left", for track and external
  artwork alike, and that is said in one function. Keeping the shadow out of
  it would route it through `notify::paintable` on two different widgets, an
  indirection that would exist only for the cut. The code phase's
  disjointness check would stop on `now_playing.rs` and
  `now_playing_effects.rs`, and rightly.
- The rulebook would have been cuttable by section; the code is not.

One strand. File ownership:

- `crates/reprise-gnome/src/ui/now_playing/{mod,now_playing,now_playing_head,now_playing_effects,now_playing_light,surface_css,cover_cloud,cover_scrim,cover_bloom}.rs`
  and their test files (`now_playing_tests`, `now_playing_head_tests`,
  `now_playing_reactive_tests`, `cover_scrim_tests`, `cover_cloud_tests`)
- new: `crates/reprise-gnome/src/ui/now_playing/{cover_shadow,panel_tint}.rs`
  and their test files
- `crates/reprise-gnome/src/ui/cover_glow.rs`
- `crates/reprise-gnome/src/ui/style/{tokens,panel_contrast}.rs`
- `crates/reprise-view/src/{lib,shadow_tone,ground_tint}.rs`
- `scripts/check-frontend-thinness.sh` (the `view_floor` line only)
- `docs/ux-rules.md`: new NPP-19, NPP-20, NPP-21 after NPP-18; one appended
  sentence each in NPP-2, NPP-3, NPP-13, NPP-18 and AC-24
- this plan file

No merge order and no post-merge cross-checks: there is no second strand.
What stands in for the cut is the commit boundary — one treatment, one commit
— so the owner's verdict can still fall per treatment.
