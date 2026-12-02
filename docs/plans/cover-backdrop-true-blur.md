---
slug: cover-backdrop-true-blur
worktree: /home/marvin/Projects/reprise-cover-backdrop-true-blur
branch: feature/cover-backdrop-true-blur
phase: refactored
codex_session:
created: 2026-12-02
---
# The Now Playing backdrop is a real blur of the cover

## Symptom

The backdrop behind the cover in the Now Playing panel shows hard pixels. It
reads as a rendering fault, not as a blur.

## Cause

`cover_glow::blurred_surface` does not blur. It rasterizes the cover down to
32 px (28 px for the front cloud layer), and both consumers then enlarge that
raster bilinearly:

- the bloom, on the GPU, about 11 to 14 times
  (`now_playing/cover_bloom_area.rs`, `append_scaled_texture(.., Linear, ..)`);
- the clouds, through Cairo, 10 to 11 times into the 320 px drop rasters
  (`now_playing/cover_cloud_blob.rs`, `Filter::Bilinear`).

Downsizing is not smoothing: neighbouring texels of the 32 px raster still
differ by whatever the artwork holds, and bilinear enlargement joins them with
straight ramps that kink at every texel centre. Those kinks are the facets.

The existing gallery (`render_cover_cloud_gallery_ppm`) never showed this,
because its fixture cover is deliberately soft. Real artwork has lettering and
hard shapes.

## Approach

Blur the small raster for real, once per cover, before anything enlarges it.

1. `reprise-core` gets an in-memory companion to `blur_reduced_thumbnail`:
   `cover::blur_pixels_in_place(pixels, width, height, sigma)`, built on the
   `image` crate's Gaussian blur that core already uses. It filters every
   channel alike, so channel order and premultiplication pass through
   untouched. No new dependency, no new dependency edge.
2. `cover_glow::blurred_surface(texture, size)` keeps its signature and becomes
   two stages: rasterize (what it does today), then blur with
   `BLUR_SIGMA_PX`. A private `blurred_surface_with_sigma` carries the sigma so
   a measurement test can render other strengths.
3. The rasters double: `BLUR_EDGE` 32 to 64, `FRONT_BLUR_EDGE` 28 to 56. The
   sigma is given in raster pixels and is the same for every raster, so the
   smaller front raster stays the proportionally softer one and
   `ac_24_the_front_layer_is_the_softer_of_the_two` holds unchanged.
4. `BLUR_SIGMA_PX = 4.5`: about 7 % of the cover edge, roughly 25 to 40 px on
   screen. That is the strength of the mockup the clouds were drawn from
   (`blur(34px)` against a 240 px cover is 26 px against this panel's 184 px).
   The owner chose this strength on 2026-12-02 over a softer and a lighter
   one; the sheet from task 5 is what a later change of mind is judged by.
5. Enlargement stays bilinear. On a raster that is already smooth it has
   nothing left to kink.

Per frame nothing changes: the bloom is still one texture with an opacity and a
scale, the clouds still paint the same six cached rasters. The blur costs once
per cover change, on a raster of at most 64 by 64 pixels.

### What the rules say

No rule pins how the backdrop is blurred. AC-24 asks for "the blurred artwork"
and that it "always has structure, even in black and white"; NPP-3 and FX-1
forbid a *live* blur. A blur computed once per cover satisfies all three, so no
rule wording changes and no rule proposal is needed. The new display tests are
named for AC-24.

### Considered and not taken

- A GSK blur node in the snapshot: a live blur, forbidden by NPP-3 and FX-1,
  and the per-frame cost this module was rebuilt to avoid.
- A hand-written kernel in `reprise-gnome`: the workspace already carries a
  Gaussian blur through `image`.
- Blurring in linear light: a visible difference only between strongly
  contrasting neighbours. Offered as a follow-up, not built.

## Tasks

Work test-first, in this order. Make one focused commit per task.

### Task 1 — `blur_pixels_in_place` in `reprise-core`

Tests first, in `crates/reprise-core/src/cover_tests.rs`, on a 64 by 64
four-channel buffer with sigma 4.5:

- a flat buffer comes back byte for byte identical, borders included;
- a hard vertical edge (left half 0, right half 255, alpha 255) comes back with
  no step between horizontal neighbours above 32, no second difference above 8,
  and never decreasing from left to right;
- the mean of that buffer stays within 1.5 of 127.5;
- a sigma that is not finite or not positive is an error, and so is a buffer
  whose length is not `width * height * 4`.

Then the function in `crates/reprise-core/src/cover.rs`, next to
`blur_reduced_thumbnail`. It returns `Result<(), CoverError>`.

### Task 2 — the gallery gets a cover with hard edges

In `crates/reprise-gnome/src/ui/now_playing/cover_cloud_gallery_tests.rs`: a
second fixture, `detailed_cover()`, with blocks of saturated colour, thin
stripes and a diagonal, and one more gallery row that uses it. Keep this
fixture in the gallery file; `cover_cloud_tests.rs` is close to the file cap.
Test-only, no production change. It is its own commit so the commit before the
blur can serve as the control arm.

### Task 3 — `blurred_surface` blurs

Display tests first, in `crates/reprise-gnome/src/ui/cover_glow.rs`
(`#[ignore = "requires a display; run via xvfb-run"]`):

- `ac_24_the_blurred_cover_shows_no_texel_facets`: a 64 px texture with a hard
  vertical edge, through `blurred_surface` at both raster edges, meets the same
  three bounds as in task 1;
- `ac_24_a_flat_cover_stays_flat_under_the_blur`: every pixel equals the input
  colour and every alpha is 255, borders included;
- `blurred_surface_uses_the_requested_raster_size` follows the new edges.

Then the implementation: split the function into rasterize and blur, copy the
rows through a tightly packed buffer so any stride is handled, call
`reprise_core::cover::blur_pixels_in_place`. If the blur fails, log a warning
and return `None`: the callers already treat that as "no backdrop for this
cover", and falling back to the unblurred raster would bring the fault back
silently. Set `BLUR_EDGE = 64`, add `BLUR_SIGMA_PX`, set
`FRONT_BLUR_EDGE = 56` in `now_playing/cover_cloud_blob.rs`.

### Task 4 — the comments tell the truth again

Four places describe the enlargement as the blur. Correct them, without
growing any file past the cap:

- `cover_glow.rs`, module and function docs;
- `now_playing/cover_bloom.rs`, module header and `texture_from_surface`;
- `now_playing/cover_bloom_area.rs`, module header (the "11× upscale of a
  32 px surface *is* the blur" paragraph);
- `now_playing/cover_cloud_blob.rs`, the doc on the two blur edges.

### Task 5 — a sheet to judge the strength by

In `cover_glow.rs`, one more ignored measurement test,
`render_blur_strength_sheet_ppm`: one row for the detailed fixture and one for
every image named in `COVER_BLUR_SHEET_SRC` (a colon-separated list of paths,
read only, optional). Each row is four tiles side by side, each enlarged
bilinearly to 320 px: the old look (32 px, no blur) and the new raster at sigma
3.0, 4.5 and 6.0. Output path from `COVER_BLUR_SHEET_PPM`. The old look sits in
the same image, so the sheet carries its own control arm.

### Verification Codex runs

`cargo fmt --check`, `cargo clippy --all-targets --workspace -- -D warnings`,
`cargo test --workspace`, `cargo audit`, the core purity proof, and the
rule-named display tests (`scripts/check-display-tests.sh --rule-named`). An
existing test that reads pixels back and now fails is a finding to report, not
an assertion to loosen.

## Evidence the pipeline gathers after the code phase

Not Codex's work; the orchestrating session runs these and shows the images.

1. The strength sheet from task 5, with the generated cover and three real
   covers from the owner's collection: one colourful, one greyscale, one with
   much lettering. The owner allowed reading three folder images on
   2026-12-02; they are read, never written, and the real database is not
   opened.
2. The Now Playing column of the real window, before and after: two plain
   `cargo build` binaries (the commit of task 2 and the branch head), the
   isolated headless recipe from `AGENTS.md`, generated fixture tracks that
   carry copies of those covers.
3. `measure_cover_cloud_raster_build_cost` on both commits: what a cover change
   costs before and after.

What headless cannot show is the GPU renderer on a real display. That pass
stays with the owner after landing.

## Not in this plan

- **Grain over the backdrop.** Proposed with this fix to hide 8-bit banding,
  and deferred by the owner on 2026-12-02 until the blur can be looked at.
  Banding is a prediction until the smooth backdrop exists, and
  the grain is more than a texture: it needs its own widget above the clouds,
  has to follow the backdrop's rest states (AC-24, AC-29), must not cost the
  head text its contrast (NPP-17) or reach the text block (NPP-18), and is a
  new visual element, which the rulebook wants as a rule proposal the owner
  decides. The evidence above shows whether banding is there.
- Edge light from the cover, a coloured shadow, tinting the whole column:
  separate design questions.

## Parallelität

The cut was attempted and does not hold.

- Blur against grain would be two disjoint file groups, but the grain is
  deferred (see above).
- Inside the blur, the `reprise-gnome` half cannot compile before the
  `reprise-core` function exists, and every test rides with the code it pins.
  That is a sequence, not two strands.

One strand. File ownership:

- `crates/reprise-core/src/cover.rs`, `crates/reprise-core/src/cover_tests.rs`
- `crates/reprise-gnome/src/ui/cover_glow.rs`
- `crates/reprise-gnome/src/ui/now_playing/cover_bloom.rs`
- `crates/reprise-gnome/src/ui/now_playing/cover_bloom_area.rs`
- `crates/reprise-gnome/src/ui/now_playing/cover_cloud_blob.rs`
- `crates/reprise-gnome/src/ui/now_playing/cover_cloud_gallery_tests.rs`
- this plan file

No merge order and no post-merge cross-checks: there is no second strand to
meet.
