import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';

/**
 * SHOW-30: a picture opened from a tile nearly its own width crests above its
 * final size before it settles. The widest frame of the flight is compared with
 * the landed picture; a wide viewport, where the tile is a fraction of the full
 * view, is the control arm and must never exceed its final size.
 */
export async function verifyLightboxLift({ evaluate, until }, expectLift) {
  const tile = '.feature-grid--desktop .feature button';
  await evaluate(
    `document.querySelector('${tile}').scrollIntoView({behavior:'instant',block:'center'})`,
  );
  await delay(300);
  const flight = await evaluate(`new Promise((resolve) => {
    const tile = document.querySelector('${tile}');
    const tileWidth = tile.getBoundingClientRect().width;
    let widest = 0;
    let crested = false;
    tile.click();
    const sample = () => {
      const picture = document.querySelector('.lightbox__zoom');
      const width = picture?.getBoundingClientRect().width ?? 0;
      widest = Math.max(widest, width);
      crested ||= (picture?.getAnimations() ?? []).some((animation) =>
        animation.effect.getKeyframes().some((frame) => frame.transform === 'scale(1.035)'));
      if (picture?.dataset.flight === 'landed') {
        resolve({tileWidth, widest, crested, landed: width,
          transform: getComputedStyle(picture).transform});
        return;
      }
      requestAnimationFrame(sample);
    };
    requestAnimationFrame(sample);
  })`);
  const growth = flight.tileWidth / flight.landed;
  const crest = flight.widest / flight.landed;
  if (expectLift) {
    assert.ok(growth >= 0.85, `the tile is nearly as wide as its full view (${growth})`);
    assert.ok(flight.crested, 'the flight carries the crest keyframe');
    // The crest is in the air for about 60 ms; a loose bound keeps a slow
    // machine's sparse frames from missing it.
    assert.ok(crest > 1.005, `the picture crests above its final size (${crest})`);
  } else {
    assert.ok(growth < 0.85, `the tile is a fraction of its full view (${growth})`);
    assert.ok(!flight.crested, 'a flight with room to grow carries no crest keyframe');
    assert.ok(crest < 1.001, `a picture with room to grow never overshoots (${crest})`);
  }
  assert.equal(flight.transform, 'none', 'the lift leaves no transform behind');
  await evaluate(
    'document.querySelector(".lightbox").dispatchEvent(new KeyboardEvent("keydown", {key:"Escape",bubbles:true}))',
  );
  await until(
    () => evaluate('!document.querySelector(".lightbox")'),
    Boolean,
    'lift lightbox closed',
  );
  console.log(
    `PASS: lightbox ${expectLift ? 'lifts' : 'grows without a lift'} (tile ${growth.toFixed(3)}, crest ${crest.toFixed(3)})`,
  );
}
