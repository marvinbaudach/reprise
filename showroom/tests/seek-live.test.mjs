import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { test } from 'node:test';

import { createSeekClock } from '../src/lib/seekClock.ts';
import { measuredDuration } from './seek-track-duration.mjs';

const showroomRoot = new URL('..', import.meta.url).pathname;
const PASS_MS = 50_000;
const REST_AT = 0.68;

test('show-27 the seek bar in the details section plays on its own and can still be scrubbed', async () => {
  const TRACK_MS = await measuredDuration();
  const [html, component] = await Promise.all([
    readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8'),
    readFile(join(showroomRoot, 'src/components/seek/MeasuredSeekTrack.tsx'), 'utf8'),
  ]);

  // The interactive bar stands in the section, not behind a fold.
  const chapter = html.match(/<section id="details"[\s\S]+?<section id="install"/)?.[0];
  assert.ok(chapter);
  assert.match(chapter, /data-showcase="spectral-seek-track"/);
  assert.doesNotMatch(chapter, /Explore the interactive seek bar/);
  assert.ok(chapter.indexOf('data-showcase="spectral-seek-track"') < chapter.indexOf('<details'));
  // The section asks for a quick pass and a rest position, and hands motion
  // preference to the same renderer every other bar uses.
  assert.match(component, /const SECTION_PASS_MS = 50_000/);
  assert.match(component, /const SECTION_REST_AT = 0\.68/);
  assert.match(component, /passMs=\{SECTION_PASS_MS\}/);
  assert.match(component, /restAt=\{SECTION_REST_AT\}/);
  assert.match(component, /reducedMotion=\{reducedMotion\}/);
  // Auto-advance runs only through the shared frame loop, which draws a bar
  // only while its canvas is in view and stops once none is.
  assert.match(component, /isVisible: \(\) => visible/);
  // Nor behind an enlarged view, which makes the page inert.
  assert.match(component, /hasAttribute\('inert'\)/);
  // A cancelled touch restores the playhead, a lost capture ends the drag, and a
  // bar paced faster than the music does not stream its position to a screen reader.
  assert.match(component, /addEventListener\('pointercancel', cancelDrag\)/);
  assert.match(component, /addEventListener\('lostpointercapture', endDrag\)/);
  assert.match(component, /passMs < durationMs/);

  // Playing: a whole pass takes the section's pass length, then starts again.
  const clock = createSeekClock(TRACK_MS, PASS_MS, REST_AT);
  assert.equal(clock.advance(1_000, false), 0);
  assert.ok(Math.abs(clock.advance(1_000 + PASS_MS / 2, false) - 0.5) < 0.001);
  assert.ok(Math.abs(clock.advance(1_000 + PASS_MS + PASS_MS / 4, false) - 0.25) < 0.001);

  // Dragging holds the playhead; releasing carries on from where it was left.
  clock.scrubTo(0.2);
  assert.equal(clock.advance(1_000 + PASS_MS * 3, false), 0.2);
  clock.releaseScrub(1_000 + PASS_MS * 3);
  const resumed = clock.advance(1_000 + PASS_MS * 3 + PASS_MS / 10, false);
  assert.ok(Math.abs(resumed - 0.3) < 0.001, `resumed at ${resumed.toFixed(3)}, wanted 0.3`);
});

test('show-27 a still seek bar rests at two thirds and a scrub still holds under reduced motion', async () => {
  const TRACK_MS = await measuredDuration();
  const clock = createSeekClock(TRACK_MS, PASS_MS, REST_AT);

  assert.equal(clock.advance(0, true), REST_AT);
  assert.equal(clock.advance(PASS_MS * 7, true), REST_AT);
  clock.scrubTo(0.25);
  clock.releaseScrub(PASS_MS);
  assert.equal(clock.advance(PASS_MS * 9, true), 0.25);
});
