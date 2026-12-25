import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { verifyDesktopScene } from './desktop-scene.mjs';
import { verifyLightboxLift } from './lightbox-lift.mjs';
import { verifyListener } from './listener-life.mjs';
import { verifyFeatureTileEffects, verifyPhoneEffects } from './phone-effects.mjs';

// Browser verification is opt-in: serve the showroom first, then run this file.
// No dependency or personal browser profile is used.
const output = join(homedir(), '.cache/reprise-scratch/showcase-calm-player');
await mkdir(output, { recursive: true });
const profile = await mkdtemp(join(output, 'browser-'));
const browser = spawn(
  process.env.CHROMIUM ?? '/usr/bin/chromium',
  [
    '--headless=new',
    '--mute-audio',
    '--disable-gpu',
    '--enable-unsafe-swiftshader',
    '--no-first-run',
    '--disable-extensions',
    '--blink-settings=availableHoverTypes=2,primaryHoverType=2,availablePointerTypes=4,primaryPointerType=4',
    '--remote-debugging-port=0',
    `--user-data-dir=${profile}`,
    'about:blank',
  ],
  { stdio: 'ignore' },
);
let socket;
let serial = 0;
const pending = new Map();
const errors = [];
async function until(read, accept, label) {
  for (let attempt = 0; attempt < 120; attempt += 1) {
    const value = await read();
    if (accept(value)) return value;
    await delay(100);
  }
  throw new Error(`Timed out: ${label}`);
}
function call(method, params = {}) {
  const id = ++serial;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(method));
    }, 15000);
    pending.set(id, { resolve, reject, timer });
    socket.send(JSON.stringify({ id, method, params }));
  });
}
async function evaluate(expression) {
  const reply = await call('Runtime.evaluate', {
    expression,
    returnByValue: true,
    awaitPromise: true,
    userGesture: true,
  });
  if (reply.exceptionDetails) throw new Error(JSON.stringify(reply.exceptionDetails));
  return reply.result.value;
}
async function screenshot(name) {
  const { data } = await call('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(output, name), Buffer.from(data, 'base64'));
}
async function phoneFrame() {
  return evaluate('document.querySelector(".hero-product__phone canvas")?.toDataURL() ?? null');
}
async function assertPhoneAnimates(label) {
  await until(() => phoneFrame(), Boolean, `${label}: phone canvas exists`);
  const first = await phoneFrame();
  await until(
    () => phoneFrame(),
    (frame) => frame !== first,
    `${label}: phone visualization moves`,
  );
  const running = await phoneFrame();
  await until(
    () => phoneFrame(),
    (frame) => frame !== running,
    `${label}: phone visualization keeps moving after its first frame`,
  );
  assert.ok(
    await evaluate(`(() => {
      const phone = document.querySelector('.hero-product__phone').getBoundingClientRect();
      const canvas = document.querySelector('.hero-product__phone canvas').getBoundingClientRect();
      return canvas.width > 0 && canvas.height > 0 && canvas.left >= phone.left
        && canvas.right <= phone.right && canvas.top >= phone.top && canvas.bottom <= phone.bottom;
    })()`),
    `${label}: visualization stays inside the phone`,
  );
}
try {
  const port = await until(
    async () => {
      try {
        return (await readFile(join(profile, 'DevToolsActivePort'), 'utf8')).split('\n')[0];
      } catch {
        return null;
      }
    },
    Boolean,
    'Chromium endpoint',
  );
  const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
  socket = new WebSocket(targets.find((target) => target.type === 'page').webSocketDebuggerUrl);
  await new Promise((resolve) => socket.addEventListener('open', resolve, { once: true }));
  socket.addEventListener('message', ({ data }) => {
    const message = JSON.parse(data);
    if (message.method === 'Runtime.exceptionThrown') errors.push(message.params);
    const request = pending.get(message.id);
    if (!request) return;
    pending.delete(message.id);
    clearTimeout(request.timer);
    if (message.error) request.reject(new Error(JSON.stringify(message.error)));
    else request.resolve(message.result);
  });
  await call('Runtime.enable');
  await call('Page.enable');
  // A headless window starts unfocused and Chromium refuses fullscreen for it
  // ("TypeError: not granted") even from a user gesture. Activating the page
  // makes it the focused window, as it is for a person who just opened it.
  await call('Page.bringToFront');
  await call('Emulation.setDeviceMetricsOverride', {
    width: 1440,
    height: 1000,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await call('Page.navigate', {
    url: process.env.SHOWROOM_URL ?? 'http://127.0.0.1:4175/reprise/',
  });
  await until(
    () => evaluate('document.readyState'),
    (state) => state === 'complete',
    'page loaded',
  );
  await delay(500);
  assert.equal(
    await evaluate('!!document.querySelector(\'button[aria-label="Play film"]\')'),
    true,
    'a central play button must invite playback',
  );
  assert.equal(
    await evaluate('!!document.querySelector(\'input[aria-label="Seek film"]\')'),
    true,
    'the film must have a seek control',
  );
  assert.equal(await evaluate('document.querySelector("video").paused'), true);
  assert.equal(
    await evaluate('document.querySelector("video").readyState'),
    0,
    'media stays unfetched before play',
  );
  assert.equal(
    await evaluate('document.querySelector(".film__error")?.textContent ?? null'),
    null,
    'no false error before playback',
  );
  assert.equal(
    await evaluate('getComputedStyle(document.querySelector(".film__controls")).visibility'),
    'hidden',
    'before the first play the toolbar stays off the poster',
  );
  assert.equal(
    await evaluate('document.querySelector(".film__badge")?.textContent ?? null'),
    '1:31',
    'before the first play the duration badge names the length',
  );
  assert.ok(
    await evaluate(
      'document.querySelector("#film").getBoundingClientRect().top < document.querySelector("#features").getBoundingClientRect().top',
    ),
  );
  await assertPhoneAnimates('desktop');
  await verifyPhoneEffects({ call, evaluate, until, screenshot });
  await verifyDesktopScene({ evaluate, until, screenshot });
  await screenshot('desktop.png');
  console.log('PASS: player is discoverable and waits for an explicit start');
  await evaluate('document.querySelector("#film").scrollIntoView({behavior:"instant"})');
  await screenshot('player-poster.png');
  const offscreenPhone = await phoneFrame();
  await delay(350);
  assert.equal(await phoneFrame(), offscreenPhone, 'offscreen phone stops drawing');
  assert.ok(
    (await evaluate(
      '(() => { const f = document.querySelector(".film").getBoundingClientRect().width; const r = document.querySelector(".film-heading").getBoundingClientRect().width; return f / r; })()',
    )) < 0.75,
    'before the first play the film waits as a compact preview',
  );
  await evaluate('document.querySelector(\'button[aria-label="Play film"]\').click()');
  await until(
    () => evaluate('document.querySelector("video").currentTime'),
    (value) => value > 0.2,
    'film playing',
  );
  await until(
    () =>
      evaluate(
        '(() => { const f = document.querySelector(".film").getBoundingClientRect().width; const r = document.querySelector(".film-heading").getBoundingClientRect().width; return f / r; })()',
      ),
    (ratio) => ratio > 0.99,
    'the first play widens the film to the full frame',
  );
  await screenshot('player-playing.png');
  assert.equal(
    await evaluate('!!document.querySelector(".film__badge")'),
    false,
    'once playback has started, the duration badge is gone',
  );
  await evaluate('document.querySelector(\'button[aria-label="Pause"]\').click()');
  assert.equal(await evaluate('document.querySelector("video").paused'), true);
  await evaluate(`(() => {
    const slider = document.querySelector('input[aria-label="Seek film"]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(slider, '20');
    slider.dispatchEvent(new Event('input', {bubbles:true}));
    slider.dispatchEvent(new Event('change', {bubbles:true}));
  })()`);
  await until(
    () => evaluate('document.querySelector("video").currentTime'),
    (value) => Math.abs(value - 20) < 0.2,
    'seek while paused',
  );
  assert.equal(await evaluate('document.querySelector("video").paused'), true);
  await evaluate('document.querySelector(\'button[aria-label="Mute"]\').click()');
  assert.equal(await evaluate('document.querySelector("video").muted'), true);
  assert.equal(
    await evaluate('document.querySelector("video").paused'),
    true,
    'mute must not start a paused film',
  );
  await evaluate('document.querySelector(\'button[aria-label="Full screen"]\').click()');
  await until(
    () => evaluate('!!document.querySelector(\'button[aria-label="Exit full screen"]\')'),
    Boolean,
    'fullscreen entered',
  );
  await evaluate('document.querySelector(\'button[aria-label="Exit full screen"]\').click()');
  await until(() => evaluate('!document.fullscreenElement'), Boolean, 'fullscreen exited');
  await evaluate('document.querySelector(".film__screen").focus()');
  await call('Input.dispatchKeyEvent', { type: 'keyDown', key: 'ArrowRight', code: 'ArrowRight' });
  await call('Input.dispatchKeyEvent', { type: 'keyUp', key: 'ArrowRight', code: 'ArrowRight' });
  await until(
    () => evaluate('document.querySelector("video").currentTime'),
    (value) => Math.abs(value - 25) < 0.2,
    'keyboard seek',
  );
  await screenshot('player-paused.png');
  await evaluate(`(() => {
    const volume = document.querySelector('input[aria-label="Volume"]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(volume, '.5');
    volume.dispatchEvent(new Event('input', {bubbles:true}));
    volume.dispatchEvent(new Event('change', {bubbles:true}));
  })()`);
  assert.equal(await evaluate('document.querySelector("video").volume'), 0.5);
  assert.equal(await evaluate('document.querySelector("video").muted'), false);
  await evaluate('document.querySelector(\'button[aria-label="Play"]\').click()');
  await evaluate('document.activeElement.blur()');
  await until(
    () => evaluate('getComputedStyle(document.querySelector(".film__controls")).opacity'),
    (value) => value === '0',
    'playing controls settle out of view',
  );
  await evaluate('document.querySelector(\'input[aria-label="Seek film"]\').focus()');
  await call('Input.dispatchKeyEvent', { type: 'keyDown', key: 'ArrowRight', code: 'ArrowRight' });
  await call('Input.dispatchKeyEvent', { type: 'keyUp', key: 'ArrowRight', code: 'ArrowRight' });
  await until(
    () => evaluate('getComputedStyle(document.querySelector(".film__controls")).opacity'),
    (value) => value === '1',
    'keyboard focus reveals controls',
  );
  await evaluate('document.querySelector("video").pause()');
  await until(
    () => evaluate('!!document.querySelector(\'button[aria-label="Play"]\')'),
    Boolean,
    'paused toolbar',
  );
  await evaluate('document.querySelector(\'button[aria-label="Play"]\').click()');
  await evaluate(
    'document.querySelector("video").currentTime = document.querySelector("video").duration - .2',
  );
  await until(
    () => evaluate('!!document.querySelector(\'button[aria-label="Watch again"]\')'),
    Boolean,
    'replay offered',
  );
  assert.equal(await evaluate('document.querySelector("video").paused'), true);
  assert.ok(
    await evaluate(
      'document.querySelector("video").currentTime < document.querySelector("video").duration - .5',
    ),
    'film rests before the black fade',
  );
  assert.ok(
    await evaluate(
      'document.querySelector("video").duration - document.querySelector("video").currentTime > 1',
    ),
    'film rests on the lit end card, not on the fade',
  );
  assert.equal(
    await evaluate('document.querySelector(".film__time").textContent.trim()'),
    '1:31 / 1:31',
    'finished playback reports the full duration while holding the end card',
  );
  await evaluate('document.querySelector(\'button[aria-label="Watch again"]\').click()');
  await until(
    () => evaluate('document.querySelector("video").currentTime'),
    (value) => value > 0 && value < 2,
    'replay from beginning',
  );
  await evaluate('document.querySelector("video").pause()');
  assert.deepEqual(errors, [], 'no uncaught browser exceptions');
  console.log(
    'PASS: play, pause, seek, volume, keyboard, fullscreen, control visibility, end card and replay',
  );
  for (const width of [390, 320, 768, 1440]) {
    await call('Emulation.setDeviceMetricsOverride', {
      width,
      height: 844,
      deviceScaleFactor: 1,
      mobile: width < 500,
    });
    await call('Emulation.setTouchEmulationEnabled', { enabled: width < 500 });
    if (width === 390) {
      await call('Page.navigate', {
        url: process.env.SHOWROOM_URL ?? 'http://127.0.0.1:4175/reprise/',
      });
      await until(
        () => evaluate('!!document.querySelector(\'button[aria-label="Play film"]\')'),
        Boolean,
        'fresh mobile player',
      );
      await delay(300);
    }
    await evaluate('window.scrollTo({top:0,behavior:"instant"})');
    await delay(250);
    assert.ok(
      await evaluate('document.documentElement.scrollWidth <= innerWidth'),
      `no horizontal overflow at ${width}`,
    );
    if (width === 390) {
      assert.ok(
        await evaluate(
          'document.querySelector(".hero-product").getBoundingClientRect().top < innerHeight',
        ),
        'product appears on the first mobile screen',
      );
      await assertPhoneAnimates('mobile');
      await verifyPhoneEffects({ call, evaluate, until }, 'mobile');
      await verifyDesktopScene({ evaluate, until, screenshot }, 'mobile');
      await screenshot('mobile.png');
    }
    if (width === 390 || width === 1440) {
      await verifyLightboxLift({ evaluate, until }, width === 390);
    }
    await evaluate('document.querySelector("#film").scrollIntoView({behavior:"instant"})');
    await delay(250);
    if (width === 390) {
      await screenshot('mobile-player.png');
      const point = await evaluate(
        `(() => { const r=document.querySelector('.film__big-play').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`,
      );
      await call('Input.dispatchTouchEvent', {
        type: 'touchStart',
        touchPoints: [{ ...point, radiusX: 1, radiusY: 1 }],
      });
      await call('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await until(
        () => evaluate('document.querySelector("video").currentTime'),
        (value) => value > 0.2,
        'touch starts playback',
      );
      assert.ok(
        await evaluate('document.querySelector("video").currentSrc.includes("720")'),
        'mobile selects the smaller encode',
      );
      const pausePoint = await evaluate(`(() => {
        const r = document.querySelector('.film__toolbar button[aria-label="Pause"]').getBoundingClientRect();
        return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
      })()`);
      await call('Input.dispatchTouchEvent', {
        type: 'touchStart',
        touchPoints: [pausePoint],
      });
      await call('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await until(
        () => evaluate('document.querySelector("video").paused'),
        Boolean,
        'touch pauses',
      );
      const track = await evaluate(`(() => {
        const v = document.querySelector('video');
        const r = document.querySelector('.film__seek').getBoundingClientRect();
        return { x: r.x + 6 + (r.width - 12) * v.currentTime / v.duration,
          end: r.x + r.width * 0.65, y: r.y + r.height / 2 };
      })()`);
      await call('Input.dispatchTouchEvent', {
        type: 'touchStart',
        touchPoints: [{ x: track.x, y: track.y }],
      });
      for (let step = 1; step <= 8; step += 1) {
        await call('Input.dispatchTouchEvent', {
          type: 'touchMove',
          touchPoints: [
            {
              x: track.x + ((track.end - track.x) * step) / 8,
              y: track.y,
            },
          ],
        });
        await delay(25);
      }
      await call('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await until(
        () => evaluate('document.querySelector("video").currentTime'),
        // The drag ends at 65% of the 91.9 s trailer, about 60 s.
        (value) => value > 50 && value < 70,
        'finger drag seeks',
      );
      assert.ok(
        await evaluate('document.querySelector("video").paused'),
        'touch seeking preserves pause',
      );
      await screenshot('mobile-player-seek.png');
    }
    const controls = await evaluate(`(() => {
      const frame = document.querySelector('.film__screen').getBoundingClientRect();
      return [...document.querySelectorAll('.film__toolbar button, .film__toolbar input')].every((item) => {
        const rect = item.getBoundingClientRect();
        return rect.left >= frame.left && rect.right <= frame.right + 1;
      });
    })()`);
    assert.ok(controls, `controls fit at ${width}`);
  }
  await call('Emulation.setDeviceMetricsOverride', {
    width: 844,
    height: 390,
    deviceScaleFactor: 1,
    mobile: true,
  });
  await evaluate(
    'document.querySelector(".film__screen").scrollIntoView({block:"end",behavior:"instant"})',
  );
  await delay(250);
  assert.ok(
    await evaluate(`(() => {
      const frame = document.querySelector('.film__screen').getBoundingClientRect();
      const header = document.querySelector('.site-header').getBoundingClientRect();
      return frame.top >= header.bottom && frame.bottom <= innerHeight + 1;
    })()`),
    'landscape keeps the complete player below the fixed header',
  );
  await screenshot('mobile-landscape.png');
  await evaluate('document.querySelector(".film__fullscreen").click()');
  await until(() => evaluate('!!document.fullscreenElement'), Boolean, 'landscape fullscreen');
  assert.ok(
    await evaluate(
      'document.querySelector("video").getBoundingClientRect().height >= innerHeight - 1',
    ),
    'full screen uses the complete landscape height',
  );
  await evaluate('document.exitFullscreen()');
  await call('Emulation.setDeviceMetricsOverride', {
    width: 1440,
    height: 844,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await evaluate('document.querySelector("#features").scrollIntoView({behavior:"instant"})');
  await delay(250);
  assert.equal(
    await evaluate('document.querySelectorAll("#features .feature").length'),
    11,
    'the feature grid lists every view',
  );
  assert.ok(
    await evaluate(
      '[...document.querySelectorAll("#features .feature")].every(x => x.getBoundingClientRect().width > 0)',
    ),
    'every feature tile is laid out',
  );
  await until(
    () => evaluate('document.querySelector("[data-navlink][aria-current]")?.hash'),
    (hash) => hash === '#features',
    'navigation follows the features, although the film link comes later in the bar',
  );
  await verifyFeatureTileEffects({ evaluate, until });
  await screenshot('features.png');
  await evaluate('document.querySelector("#details").scrollIntoView({behavior:"instant"})');
  // The seek bar in the section is drawn, non-blank and live: its readout runs
  // while time passes, and a click scrubs it, after which it carries on.
  const seekSlider = '[data-showcase="spectral-seek-track"] [role="slider"]';
  await evaluate(
    `document.querySelector('${seekSlider}').scrollIntoView({behavior:'instant',block:'center'})`,
  );
  await delay(250);
  // The readout follows the playhead frame by frame; the canvas picture alone
  // would change with the playhead's pulsing halo even if nothing advanced.
  const seekRead = () =>
    evaluate(`(() => {
      const canvas = document.querySelector('[data-showcase="spectral-seek-track"] canvas[data-seek-canvas]');
      if (!canvas || canvas.width === 0) return null;
      const copy = document.createElement('canvas');
      copy.width = canvas.width;
      copy.height = canvas.height;
      const url = canvas.toDataURL();
      const slider = canvas.closest('[role="slider"]');
      const [minutes, seconds] = document
        .querySelector('[data-showcase="spectral-seek-track"] .seek-readout > span')
        .textContent.split(':').map(Number);
      return { url, blank: url === copy.toDataURL(), elapsed: minutes * 60 + seconds,
        now: slider ? Number(slider.getAttribute('aria-valuenow')) : null,
        max: slider ? Number(slider.getAttribute('aria-valuemax')) : null };
    })()`);
  const firstSeek = await until(
    seekRead,
    (read) => read !== null && !read.blank && read.now !== null,
    'seek bar drawn and operable',
  );
  const trackSeconds = firstSeek.max;
  assert.ok(trackSeconds > 0, 'the slider reports the track length');
  await until(
    seekRead,
    (read) => read !== null && Math.abs(read.elapsed - firstSeek.elapsed) > 3,
    'live seek bar advances while motion is allowed',
  );
  await until(
    async () => (await seekRead()).now,
    (now) => now !== firstSeek.now,
    'an unfocused slider is refreshed on its coarse tick',
  );
  // The bar's own animation redraws it every frame, and must not drag the
  // navigation scan along: that one is for scrolling and resizing. Count the
  // scan by the reads it makes of a section's position, over two idle seconds.
  const scansWhileSeekRuns = await evaluate(`(async () => {
    const target = document.getElementById(document.querySelector('[data-navlink]').hash.slice(1));
    const read = target.getBoundingClientRect.bind(target);
    let scans = 0;
    target.getBoundingClientRect = () => { scans += 1; return read(); };
    await new Promise((resolve) => setTimeout(resolve, 2000));
    target.getBoundingClientRect = read;
    return scans;
  })()`);
  assert.ok(
    scansWhileSeekRuns <= 2,
    `a running seek bar does not rescan the navigation every frame (${scansWhileSeekRuns} scans in 2 s)`,
  );
  // The readout is written only when what it shows has changed, not at every
  // frame: rewriting an unchanged string still replaces the text node. Five
  // fields at 60 frames a second would be about 600 writes in two seconds; the
  // time fields change once a second and the others only as the track moves.
  const readoutWrites = await evaluate(`(async () => {
    const section = document.querySelector('[data-showcase="spectral-seek-track"]');
    let writes = 0;
    const watch = new MutationObserver((records) => { writes += records.length; });
    watch.observe(section, { subtree: true, childList: true, characterData: true, attributes: true });
    await new Promise((resolve) => setTimeout(resolve, 2000));
    watch.disconnect();
    return writes;
  })()`);
  assert.ok(
    readoutWrites <= 200,
    `the seek readout is not rewritten at every frame (${readoutWrites} writes in 2 s)`,
  );
  const seekPoint = await evaluate(`(() => {
    const r = document.querySelector('${seekSlider}').getBoundingClientRect();
    return { x: r.x + r.width * 0.2, y: r.y + r.height / 2 };
  })()`);
  await call('Input.dispatchMouseEvent', { type: 'mouseMoved', ...seekPoint });
  await call('Input.dispatchMouseEvent', {
    type: 'mousePressed',
    ...seekPoint,
    button: 'left',
    buttons: 1,
    clickCount: 1,
  });
  await delay(150);
  const held = (await seekRead()).now;
  assert.ok(
    Math.abs(held / trackSeconds - 0.2) < 0.03,
    `a click scrubs to about 20%, read ${held} s`,
  );
  await delay(500);
  assert.equal((await seekRead()).now, held, 'a held drag suspends the auto-advance');
  await call('Input.dispatchMouseEvent', {
    type: 'mouseReleased',
    ...seekPoint,
    button: 'left',
    buttons: 0,
    clickCount: 1,
  });
  await call('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 });
  await until(
    async () => (await seekRead()).elapsed,
    (elapsed) => elapsed > held + 5,
    'the playhead carries on from where the scrub left it',
  );
  // The clock moves the playhead several seconds per second, which a screen
  // reader focused on the slider must not be told about; a key press it must.
  assert.equal(
    await evaluate(`document.activeElement === document.querySelector('${seekSlider}')`),
    true,
    'the scrubbed slider keeps focus',
  );
  const quiet = (await seekRead()).now;
  await delay(1500);
  assert.equal((await seekRead()).now, quiet, 'a focused slider is not rewritten by the clock');
  await call('Input.dispatchKeyEvent', { type: 'keyDown', key: 'ArrowRight', code: 'ArrowRight' });
  await call('Input.dispatchKeyEvent', { type: 'keyUp', key: 'ArrowRight', code: 'ArrowRight' });
  assert.notEqual((await seekRead()).now, quiet, 'a key press announces the new position');
  // Behind an enlarged view the page is inert and the bar stops drawing.
  const seekCanvas = () =>
    evaluate(
      `document.querySelector('[data-showcase="spectral-seek-track"] canvas[data-seek-canvas]').toDataURL()`,
    );
  await evaluate('document.getElementById("showroom-root").setAttribute("inert", "")');
  await delay(250);
  const covered = await seekCanvas();
  await delay(400);
  assert.equal(await seekCanvas(), covered, 'the seek bar stops drawing while the page is inert');
  await evaluate('document.getElementById("showroom-root").removeAttribute("inert")');
  await until(
    seekCanvas,
    (url) => url !== covered,
    'the seek bar draws again once the page is back',
  );
  await evaluate('document.querySelector("#install").scrollIntoView({behavior:"instant"})');
  await until(
    () => evaluate('document.querySelector("[data-navlink][aria-current]")?.hash'),
    (hash) => hash === '#install',
    'navigation follows the install section',
  );
  await screenshot('install.png');
  await call('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
  });
  await evaluate('window.scrollTo({top:0,behavior:"instant"})');
  await delay(250);
  const reducedPhone = await phoneFrame();
  await delay(350);
  assert.equal(await phoneFrame(), reducedPhone, 'reduced motion keeps a still phone frame');
  await verifyPhoneEffects({ call, evaluate, until }, 'reduced');
  await verifyFeatureTileEffects({ evaluate, until }, 'reduced');
  await evaluate('document.querySelector("#details").scrollIntoView({behavior:"instant"})');
  const restingSeek = await until(
    seekRead,
    (read) =>
      read !== null &&
      !read.blank &&
      read.now !== null &&
      Math.abs(read.now / trackSeconds - 0.68) < 0.02,
    'reduced-motion seek bar drawn at its resting position',
  );
  await delay(500);
  const stillSeek = await seekRead();
  assert.equal(stillSeek.url, restingSeek.url, 'reduced motion keeps the seek bar still');
  assert.ok(
    Math.abs(stillSeek.now / trackSeconds - 0.68) < 0.02,
    `reduced motion rests the seek bar at about two thirds, read ${stillSeek.now} s`,
  );
  // A finger that lands on the bar and then swipes up to scroll the page is
  // not seeking: the browser takes the gesture for panning and cancels the
  // pointer, and the playhead goes back to where it rested.
  await evaluate(
    `document.querySelector('${seekSlider}').scrollIntoView({behavior:'instant',block:'center'})`,
  );
  await delay(250);
  const swipe = await evaluate(`(() => {
    const r = document.querySelector('${seekSlider}').getBoundingClientRect();
    return { x: r.x + r.width * 0.2, y: r.y + r.height / 2 };
  })()`);
  await call('Emulation.setTouchEmulationEnabled', { enabled: true });
  await call('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [swipe] });
  await delay(100);
  assert.ok(
    Math.abs((await seekRead()).now / trackSeconds - 0.2) < 0.03,
    'a touch on the bar seeks at once',
  );
  for (let step = 1; step <= 8; step += 1) {
    await call('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [{ x: swipe.x, y: swipe.y - step * 12 }],
    });
    await delay(25);
  }
  await call('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await delay(300);
  const swiped = await seekRead();
  assert.ok(
    Math.abs(swiped.now / trackSeconds - 0.68) < 0.02,
    `a swipe that scrolls the page leaves the playhead at rest, read ${swiped.now} s`,
  );
  await call('Emulation.setTouchEmulationEnabled', { enabled: false });
  await verifyDesktopScene({ evaluate, until, screenshot }, 'reduced');
  assert.ok(
    await evaluate(
      '[...document.querySelectorAll("h1, h2, [data-counter]")].filter(x => x.getClientRects().length).every(x => getComputedStyle(x).opacity === "1")',
    ),
    'content stays readable under reduced motion',
  );
  await call('Network.enable');
  await call('Network.setBlockedURLs', { urls: ['*.webm', '*.mp4'] });
  await call('Page.navigate', {
    url: process.env.SHOWROOM_URL ?? 'http://127.0.0.1:4175/reprise/',
  });
  await until(
    () => evaluate('!!document.querySelector(\'button[aria-label="Play film"]\')'),
    Boolean,
    'player for unavailable media',
  );
  await evaluate('document.querySelector(\'button[aria-label="Play film"]\').click()');
  await until(
    () => evaluate('document.querySelector(".film__error")?.textContent ?? ""'),
    (value) => value.includes('Open video'),
    'unavailable media offers recovery',
  );
  assert.equal(
    await evaluate('!!document.querySelector(".film__loading")'),
    false,
    'unavailable media does not load forever',
  );
  await call('Network.setBlockedURLs', { urls: [] });
  await evaluate('document.querySelector(\'button[aria-label="Play film"]\').click()');
  await until(
    () => evaluate('document.querySelector("video").currentTime'),
    (value) => value > 0.2,
    'retry recovers without a reload',
  );
  await evaluate('document.querySelector("video").pause()');
  await verifyListener({ call, evaluate, until });
  assert.deepEqual(errors, []);
  console.log(
    'PASS: responsive layout at 320, 390, 768 and 1440 px, feature grid and reduced motion',
  );
} finally {
  socket?.close();
  browser.kill();
  await new Promise((resolve) => browser.once('exit', resolve));
  await rm(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
