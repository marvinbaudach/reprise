import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { test } from 'node:test';

const showroomRoot = new URL('..', import.meta.url).pathname;

async function builtCss() {
  const assets = join(showroomRoot, 'dist', 'assets');
  const stylesheet = (await readdir(assets)).find((entry) => entry.endsWith('.css'));
  assert.ok(stylesheet);
  return readFile(join(assets, stylesheet), 'utf8');
}

/** The body of the first innermost rule whose selector is exactly `selector`. */
function ruleBody(css, selector) {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const body = css.match(new RegExp(`(?:^|[}{;])${escaped}\\{([^{}]*)\\}`))?.[1];
  assert.ok(body !== undefined, `the stylesheet has a rule for ${selector}`);
  return body;
}

function tile(html, title) {
  const found = html.match(
    new RegExp(
      `<button[^>]*aria-label="Open screenshot: ${title} \\(Android\\)"[\\s\\S]+?</button>`,
    ),
  )?.[0];
  assert.ok(found, `the feature grid has a phone tile named ${title}`);
  return found;
}

test('show-28 the phone tiles carry the effect their screenshot supports and no other', async () => {
  const [html, css] = await Promise.all([
    readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8'),
    builtCss(),
  ]);

  // The visualizer tile: the recorded visualizer, drawn by the engine over the
  // region of the picture where the screenshot shows its bars.
  const visualizer = tile(html, 'Song visualizer');
  assert.match(visualizer, /<canvas[^>]+data-showcase="visualizer-plate"/);
  assert.match(visualizer, /class="phone-atmosphere"/);
  const plate = ruleBody(css, '.hero-product__visualizer');
  for (const part of ['left:19.26%', 'top:24.63%', 'width:61.48%', 'height:27.62%']) {
    assert.ok(plate.includes(part), `the plate sits on the screenshot's bars: ${part}`);
  }
  // Under reduced motion the screenshot's own bars stand in for the plate.
  assert.match(css, /prefers-reduced-motion:reduce[^{]*\{[^}]*\.feature-grid--phone/);
  // Nor does the grid keep the atmosphere's two frozen washes over that still.
  assert.match(
    css,
    /prefers-reduced-motion:reduce[^{]*\{[^}]*\.feature-grid--phone \.phone-atmosphere[^{]*\{[^}]*display:none/,
  );

  // The cover tile: a fog in the cover's colours that is paused until the
  // element is in view and motion is wanted, and gone under reduced motion.
  const cover = tile(html, 'Artwork mode');
  assert.match(cover, /class="cover-fog"[^>]*data-active="false"/);
  assert.doesNotMatch(cover, /<canvas/);
  assert.match(ruleBody(css, '.cover-fog__bloom'), /animation-play-state:paused/);
  assert.match(css, /\.cover-fog\[data-active=["']?true["']?\] \.cover-fog__bloom\{[^}]*running/);
  assert.match(
    css,
    /prefers-reduced-motion:reduce[^{]*\{[^}]*\.cover-fog \.cover-fog__bloom\{[^}]*animation:none/,
  );
  // The artwork's own rectangle is cut out, so the fog never tints the cover.
  assert.match(ruleBody(css, '.cover-fog'), /clip-path:polygon\(evenodd/);

  // The library tile stays a still: its mini-player is paused and no row plays.
  const library = tile(html, 'Library');
  assert.doesNotMatch(library, /<canvas|cover-fog|phone-atmosphere/);

  // The motion never follows the pointer.
  const source = await Promise.all(
    ['CoverFog.tsx', 'PhoneEffects.tsx'].map((name) =>
      readFile(join(showroomRoot, 'src', 'components', 'showcase', name), 'utf8'),
    ),
  );
  for (const text of source) assert.doesNotMatch(text, /pointer|mouse|hover/i);
});

test('show-28 frame-driven motion lives only in the gated phone effect layer', async () => {
  const frameDrivers = [];
  async function scan(directory) {
    for (const entry of await readdir(directory, { withFileTypes: true })) {
      const path = join(directory, entry.name);
      if (entry.isDirectory()) await scan(path);
      else if (/\.tsx?$/.test(entry.name)) {
        const text = await readFile(path, 'utf8');
        if (/requestAnimationFrame/.test(text)) frameDrivers.push(path.slice(showroomRoot.length));
      }
    }
  }
  await scan(join(showroomRoot, 'src', 'components'));
  assert.deepEqual(frameDrivers, [], 'no component draws frames itself');

  const plate = await readFile(
    join(showroomRoot, 'src', 'visualizer', 'VisualizerPlate.tsx'),
    'utf8',
  );
  const fog = await readFile(
    join(showroomRoot, 'src', 'components', 'showcase', 'CoverFog.tsx'),
    'utf8',
  );
  // The plate is the one frame-driven phone layer, and it starts frames only
  // when the activity rule says the canvas is in view and motion is wanted.
  assert.match(plate, /observeSceneActivity\(canvas,/);
  assert.match(plate, /if \(!active \|\| !track\) return/);
  assert.match(fog, /observeSceneActivity\(fog,/);
  assert.doesNotMatch(fog, /requestAnimationFrame|setInterval/);
});

test('the phone feature grid centres its tiles instead of leaving the row lopsided', async () => {
  // The columns stop growing at 13rem, so three phone tiles fill only part of a
  // wide row; the leftover space is shared by both sides, not left on the right.
  const rule = ruleBody(await builtCss(), '.feature-grid--phone');
  assert.match(rule, /justify-content:center/);
  // `auto-fill` would keep a fourth, empty column at wide widths and the three
  // tiles would sit centred among four; `auto-fit` collapses the empty one.
  assert.match(rule, /repeat\(auto-fit,/);
});
