import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { setTimeout as delay } from 'node:timers/promises';

const nativeScene = await readFile(
  new URL(
    '../../android/app/src/main/java/io/github/marvinbaudach/reprise/NowPlayingScene.kt',
    import.meta.url,
  ),
  'utf8',
);
const nativeSide = Number(nativeScene.match(/const val COVER_SIZE_DP = ([\d.]+)/)?.[1]);
const nativeRadius = Number(nativeScene.match(/const val COVER_RADIUS_DP = ([\d.]+)/)?.[1]);

async function assertNativePhoneCard(evaluate, scope) {
  const card = await evaluate(`(() => {
    const canvas = document.querySelector('${scope} canvas');
    const rect = canvas.getBoundingClientRect();
    const style = getComputedStyle(canvas);
    const corners = ['borderTopLeftRadius', 'borderTopRightRadius', 'borderBottomLeftRadius', 'borderBottomRightRadius'];
    return {ratio:rect.width/rect.height, radii:corners.map(key => style[key].endsWith('%')
      ? parseFloat(style[key])/100 : parseFloat(style[key])/rect.width)};
  })()`);
  assert.ok(
    Math.abs(card.ratio - 1) < 0.005,
    'phone visualization matches the square native cover',
  );
  assert.ok(
    card.radii.every((radius) => Math.abs(radius - nativeRadius / nativeSide) < 0.001),
    'phone visualization preserves all four native cover corner radii',
  );
}

export async function verifyPhoneEffects({ call, evaluate, until, screenshot }, mode = 'desktop') {
  await assertNativePhoneCard(evaluate, '.hero-product__phone');
  if (mode === 'desktop') {
    assert.equal(
      await evaluate('matchMedia("(hover: hover)").matches'),
      true,
      'hover-capable device',
    );
    const hover = async (selector) => {
      const point = await evaluate(`(() => {
        const r = document.querySelector('${selector}').getBoundingClientRect();
        return {x:r.x+r.width*.6,y:r.y+r.height*.4};
      })()`);
      await call('Input.dispatchMouseEvent', { type: 'mouseMoved', ...point });
      await delay(450);
      return evaluate(`getComputedStyle(document.querySelector('${selector}')).borderColor`);
    };
    const desktop = await hover('.hero-product__desktop');
    const phone = await hover('.hero-product__phone');
    assert.equal(phone, desktop, 'phone and desktop use the same hover edge');
    await call('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
  }
  const oil = (scope = '.hero-product__phone') =>
    evaluate(`(() => {
    const layer = document.querySelector('${scope} .phone-atmosphere__oil');
    return layer ? getComputedStyle(layer).transform : null;
  })()`);
  const first = await oil();
  assert.ok(first, 'phone has a moving oil atmosphere');
  if (mode === 'reduced') {
    await delay(350);
    assert.equal(await oil(), first, 'reduced motion freezes the phone atmosphere');
  } else {
    await until(
      () => oil(),
      (value) => value !== first,
      'phone oil atmosphere keeps moving',
    );
  }
  if (mode !== 'desktop') return;
  await evaluate('document.querySelector("#film").scrollIntoView({behavior:"instant"})');
  await delay(250);
  const hidden = await oil();
  await delay(350);
  assert.equal(await oil(), hidden, 'offscreen phone atmosphere stops');
  await evaluate('window.scrollTo({top:0,behavior:"instant"})');
  await until(
    () => oil(),
    (value) => value !== hidden,
    'phone atmosphere resumes',
  );
  await evaluate('document.querySelector(".hero-product__phone").click()');
  await until(() => oil('.lightbox'), Boolean, 'enlarged phone atmosphere exists');
  await assertNativePhoneCard(evaluate, '.lightbox');
  const enlarged = await oil('.lightbox');
  await until(
    () => oil('.lightbox'),
    (value) => value !== enlarged,
    'enlarged phone atmosphere moves',
  );
  const covered = await oil();
  await delay(350);
  assert.equal(await oil(), covered, 'covered phone atmosphere stops');
  await screenshot('phone-oil-lightbox.png');
  await evaluate(
    'document.querySelector(".lightbox").dispatchEvent(new KeyboardEvent("keydown", {key:"Escape",bubbles:true}))',
  );
  await until(
    () => evaluate('!document.querySelector(".lightbox")'),
    Boolean,
    'phone lightbox closed',
  );
  console.log('PASS: matching hover edges and phone oil motion, enlargement and pauses');
}

/**
 * The phone tiles of the feature grid: the visualizer tile draws, the cover tile
 * drifts, both only while in view and motion is allowed, and the library tile is
 * left alone because its screenshot shows a paused player.
 */
export async function verifyFeatureTileEffects({ evaluate, until }, mode = 'desktop') {
  const grid = '.feature-grid--phone';
  const fog = () =>
    evaluate(
      `getComputedStyle(document.querySelector('${grid} .cover-fog__bloom--sea')).transform`,
    );
  const plate = () =>
    evaluate(
      `document.querySelector('${grid} canvas[data-showcase="visualizer-plate"]')?.toDataURL() ?? null`,
    );
  await evaluate(
    `document.querySelector('${grid}').scrollIntoView({behavior:'instant',block:'center'})`,
  );
  await delay(300);
  assert.equal(
    await evaluate(
      `document.querySelectorAll('${grid} .feature canvas, ${grid} .feature .cover-fog').length`,
    ),
    2,
    'only the visualizer and cover tiles carry an effect',
  );
  const firstFog = await fog();
  if (mode === 'reduced') {
    await delay(400);
    assert.equal(await fog(), firstFog, 'reduced motion holds the cover fog still');
    assert.equal(
      await evaluate(
        `getComputedStyle(document.querySelector('${grid} canvas[data-showcase="visualizer-plate"]')).display`,
      ),
      'none',
      'reduced motion shows the screenshot instead of the visualizer plate',
    );
    assert.equal(
      await evaluate(
        `getComputedStyle(document.querySelector('${grid} .phone-atmosphere')).display`,
      ),
      'none',
      'reduced motion paints no frozen atmosphere over the screenshot',
    );
    console.log('PASS: phone tiles rest under reduced motion');
    return;
  }
  await until(
    () => fog(),
    (value) => value !== firstFog,
    'cover fog drifts',
  );
  const firstPlate = await plate();
  await until(
    () => plate(),
    (value) => value !== firstPlate,
    'visualizer tile keeps moving',
  );
  assert.ok(
    await evaluate(`(() => {
      const tile = document.querySelector('${grid} canvas[data-showcase="visualizer-plate"]').closest('button').getBoundingClientRect();
      const canvas = document.querySelector('${grid} canvas[data-showcase="visualizer-plate"]').getBoundingClientRect();
      return canvas.width > 0 && canvas.left >= tile.left && canvas.right <= tile.right
        && canvas.top >= tile.top && canvas.bottom <= tile.bottom;
    })()`),
    'the visualizer stays inside its tile',
  );
  await evaluate('document.querySelector("#film").scrollIntoView({behavior:"instant"})');
  await delay(300);
  const parkedFog = await fog();
  const parkedPlate = await plate();
  await delay(400);
  assert.equal(await fog(), parkedFog, 'the cover fog stops out of view');
  assert.equal(await plate(), parkedPlate, 'the visualizer tile stops out of view');
  // The enlargement flies out of a tile that carries a live layer: the flight
  // must land and leave no transform behind, and the tile's motion must not
  // keep the opened picture from settling.
  await evaluate(
    `document.querySelector('${grid}').scrollIntoView({behavior:'instant',block:'center'})`,
  );
  await delay(300);
  await evaluate(
    `document.querySelector('${grid} canvas[data-showcase="visualizer-plate"]').closest('button').click()`,
  );
  // The flight really ran: it was seen in the air, not merely landed.
  await until(
    () =>
      evaluate(
        'document.querySelector(".lightbox__zoom")?.getAnimations().some((a) => a.playState === "running") ?? false',
      ),
    Boolean,
    'the picture flies out of the animated tile',
  );
  await until(
    () => evaluate('document.querySelector(".lightbox__zoom")?.dataset.flight ?? null'),
    (value) => value === 'landed',
    'the picture flies out of the animated tile and lands',
  );
  assert.equal(
    await evaluate('getComputedStyle(document.querySelector(".lightbox__zoom")).transform'),
    'none',
    'a landed flight leaves no transform behind',
  );
  // The way out is a flight too: the dialog stays for it, then goes.
  assert.equal(
    await evaluate(`(() => {
      const dialog = document.querySelector('.lightbox');
      dialog.dispatchEvent(new KeyboardEvent('keydown', {key:'Escape',bubbles:true}));
      return dialog.isConnected && dialog.dataset.closing === ''
        && document.querySelector('.lightbox__zoom').getAnimations().length === 1;
    })()`),
    true,
    'closing sends the picture back to its tile',
  );
  await until(
    () => evaluate('!document.querySelector(".lightbox")'),
    Boolean,
    'tile lightbox closed',
  );
  console.log('PASS: phone tiles move in view and stop out of view');
}
