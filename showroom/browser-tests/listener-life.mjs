import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';

/**
 * Notes what the figure is drawn with. The page refuses to draw it without a graphics card, which a
 * headless browser does not have, so that one wish is taken out of the request.
 */
const SPY = `{
  const real = HTMLCanvasElement.prototype.getContext;
  window.listenerSpy = { frames: 0, head: [], music: [] };
  HTMLCanvasElement.prototype.getContext = function (kind, options) {
    if (kind !== 'webgl2') return real.call(this, kind, options);
    const gl = real.call(this, kind, { ...options, failIfMajorPerformanceCaveat: false });
    if (!gl) return gl;
    const { uniform3f, drawElements } = gl;
    let set = [];
    gl.uniform3f = (...given) => { set.push(given.slice(1)); uniform3f.apply(gl, given); };
    gl.drawElements = (...given) => {
      [window.listenerSpy.head, window.listenerSpy.music] = set;
      set = [];
      window.listenerSpy.frames += 1;
      drawElements.apply(gl, given);
    };
    return gl;
  };
}`;

const FIGURE = `document.querySelector('[data-showcase="listener"]')`;

export async function verifyListener({ call, evaluate, until }) {
  const spy = () => evaluate('window.listenerSpy');
  const move = (x, y) => call('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
  const open = async (motion) => {
    await call('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: motion }],
    });
    // The page before this one answers until the new one is there.
    await evaluate('window.leaving = true');
    await call('Page.navigate', {
      url: process.env.SHOWROOM_URL ?? 'http://127.0.0.1:4175/reprise/',
    });
    await until(
      () => evaluate(`!window.leaving && !!window.listenerSpy && !!${FIGURE}`),
      Boolean,
      'the listener is on the page',
    );
    await evaluate(`${FIGURE}.scrollIntoView({ block: 'center', behavior: 'instant' })`);
    await until(
      () => evaluate(`${FIGURE}.dataset.live`),
      (live) => live === 'true',
      'the model',
    );
    return evaluate(`(() => { const { left, top, width } = ${FIGURE}.getBoundingClientRect();
      return { x: left + width * 0.48, y: top + width * 0.36 }; })()`);
  };

  await call('Emulation.setDeviceMetricsOverride', {
    width: 1440,
    height: 1000,
    deviceScaleFactor: 1,
    mobile: false,
  });
  const { identifier } = await call('Page.addScriptToEvaluateOnNewDocument', { source: SPY });

  const face = await open('no-preference');
  await move(20, face.y);
  await delay(1_500);
  const left = (await spy()).head[0];
  await move(1_420, face.y);
  await delay(1_500);
  const right = (await spy()).head[0];
  assert.ok(right - left > 0.8, `the head follows the pointer (${left} to ${right})`);

  // Longer than the eyes need for a glance elsewhere, shorter than the attention lasts.
  await move(20, face.y);
  await delay(1_500);
  const touchPoints = [{ x: 1_420, y: face.y }];
  await call('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints });
  await call('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await delay(2_500);
  assert.ok((await spy()).head[0] > 0.6, 'the look stays on the last touch');

  await evaluate(`document.querySelector('#showroom-root').setAttribute('inert', '')`);
  await delay(200);
  const covered = (await spy()).frames;
  await delay(500);
  assert.equal((await spy()).frames, covered, 'nothing is drawn behind an enlarged view');
  await evaluate(`document.querySelector('#showroom-root').removeAttribute('inert')`);
  await until(spy, ({ frames }) => frames > covered, 'the figure goes on afterwards');

  await open('reduce');
  await delay(500);
  const still = await spy();
  const bar = await evaluate(`(() => { const { left, top, width, height } =
    document.querySelector('[data-showcase="spectral-seek-track"] canvas[data-seek-canvas]')
      .getBoundingClientRect(); return { left, y: top + height / 2, width }; })()`);
  await move(bar.left + bar.width * 0.9, bar.y);
  await delay(300);
  const hovered = await spy();
  assert.deepEqual(hovered.head, still.head, 'the pose rests under reduced motion');
  assert.notDeepEqual(hovered.music, still.music, 'the colour still follows the bar');

  await call('Page.removeScriptToEvaluateOnNewDocument', { identifier });
  console.log('PASS: the listener follows pointer and touch, and rests when it should');
}
