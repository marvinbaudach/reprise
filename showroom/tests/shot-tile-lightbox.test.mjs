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

function assertShownCaptureDrivesRatio(source) {
  assert.match(source, /const capture = captures\[shownIndex\];/);
  assert.match(source, /'--lb-ratio': capture\.width \/ capture\.height/);
  assert.equal(
    (source.match(/\bconst capture\s*=/g) ?? []).length,
    1,
    'the frame ratio and bitmap must share the sole capture binding',
  );
}

test('ShotTile owns the still frame the loading sweep and the zoom cue', async () => {
  const html = await readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8');
  const css = await builtCss();
  const source = await readFile(
    join(showroomRoot, 'src', 'components', 'showcase', 'ShotTile.tsx'),
    'utf8',
  );

  // The hero pair, then the eleven tiles of the features grid.
  assert.equal((html.match(/<button[^>]+class="[^"]*shot-tile[^"]*"/g) ?? []).length, 13);
  for (const attribute of ['data-shot', 'data-sweep', 'data-zoom']) {
    assert.match(html, new RegExp(`${attribute}=""`));
  }

  // The picture wrap keeps the hero phone's visualizer canvas — a sibling of
  // the image — on the same geometry as the screenshot.
  assert.match(source, /className="shot-tile__picture"[\s\S]*?<ProductShot[\s\S]*?\{children\}/);
  // No tile component drives frames. The one frame-driven layer over a phone
  // screenshot is the visualizer plate, which lives outside the tiles and is
  // gated by the page's activity rule; the phone-effects test holds that line.
  assert.doesNotMatch(source, /requestAnimationFrame/);
  const tiles = join(showroomRoot, 'src', 'components', 'showcase');
  for (const entry of (await readdir(tiles)).filter((name) => name.endsWith('.tsx'))) {
    assert.doesNotMatch(
      await readFile(join(tiles, entry), 'utf8'),
      /requestAnimationFrame/,
      `${entry} must not drive frames`,
    );
  }
  assert.match(css, /@keyframes rp-sweep/);
  // Lightning CSS rewrites the `animation` shorthand into its canonical order, so
  // the parts are asserted, not the sequence they were authored in.
  const sweep = css.match(/animation:[^;}]*rp-sweep[^;}]*/)?.[0];
  assert.ok(sweep, 'the sweep must be driven by an animation shorthand');
  for (const part of ['1.5s', 'linear', 'infinite']) {
    assert.ok(sweep.includes(part), `the sweep animation must carry ${part}`);
  }
  assert.match(
    css,
    /prefers-reduced-motion:reduce[^}]*\}[\s\S]*?\.shot-tile__sweep[^}]*display:none/,
  );
  assert.match(
    css,
    /prefers-reduced-motion:reduce[^{]*\{[^}]*\.shot-tile__zoom[^}]*transition:none/,
  );
});

test('a ShotTile has no visible text, so its aria-label names the view and the platform', async () => {
  const html = await readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8');
  const tiles = [...html.matchAll(/<button\b[^>]*class="[^"]*shot-tile[^"]*"[^>]*>/g)].map(
    ([tag]) => tag,
  );

  // The hero pair comes first, in page order, then the features grid. The label
  // is the tile's only accessible name: the picture's alt text describes the
  // image, not the action.
  assert.equal(tiles.length, 13);
  for (const tile of tiles)
    assert.match(tile, /\baria-label="Open screenshot: [^"]+ \((?:GNOME|Android)\)"/);
  assert.match(tiles[0], /\baria-label="Open screenshot: Music library \(GNOME\)"/);
  assert.match(tiles[1], /\baria-label="Open screenshot: Now Playing \(Android\)"/);
});

test('Lightbox traps focus and restores its trigger around keyboard navigation and click zoom', async () => {
  const source = await readFile(
    join(showroomRoot, 'src', 'components', 'showcase', 'Lightbox.tsx'),
    'utf8',
  );
  const css = await builtCss();

  assert.match(source, /role="dialog"/);
  assert.match(source, /aria-modal="true"/);
  assert.match(source, /event\.key === 'Escape'/);
  assert.match(source, /event\.key === 'ArrowRight'/);
  assert.match(source, /event\.key === 'ArrowLeft'/);
  assert.match(source, /event\.key !== 'Tab'/);
  assert.match(source, /document\.documentElement\.style\.overflow = 'hidden'/);
  assert.match(source, /returnFocus\.focus\(\)/);
  assert.match(source, /scale\(2\.1\)/);
  assert.match(source, /transformOrigin/);
  // Same rewrite as the sweep above, plus one drop: `ease` is the initial timing
  // function, so Lightning CSS leaves it out of the shorthand. The eased curve is
  // still what runs — asserting the literal word would assert the minifier.
  const fade = css.match(/animation:[^;}]*rp-fade[^;}]*/)?.[0];
  assert.ok(fade, 'the backdrop must fade in through an animation shorthand');
  for (const part of ['.17s', 'both']) {
    assert.ok(fade.includes(part), `the fade animation must carry ${part}`);
  }
  // The ground closes first and the dialog's own text follows it, so the page
  // underneath is never legible next to a half-drawn dialog.
  const zoomIn = css.match(/\.lightbox__zoom\{[^}]*\}/)?.[0];
  assert.ok(zoomIn, '.lightbox__zoom must exist in the built CSS');
  for (const part of ['.32s', 'cubic-bezier(.16,1,.3,1)', '.11s', 'both', 'rp-lb-in']) {
    assert.ok(zoomIn.includes(part), `the opening animation must carry ${part}`);
  }
  assert.match(css, /backdrop-filter:blur\(14px\)/);
  // A phone drops the blur and closes the ground instead: the blur is a
  // compositing pass per frame there, and translucency without it leaves the
  // page's headlines readable straight through the dialog.
  // Lightning CSS rewrites `max-width: 720px` to the range form.
  assert.match(
    css,
    /@media \(width<=720px\)\{\.lightbox\{[^}]*backdrop-filter:none[^}]*background:oklch\(7% \.012 269\)\}/,
  );
  const frame = css.match(/\.lightbox__frame\{[^}]*\}/)?.[0];
  assert.ok(frame, '.lightbox__frame must exist in the built CSS');
  // The frame fits itself on whichever axis binds first. `height:100%` with
  // `width:auto` only fitted while the height was the binding side: on a phone
  // the width clamped, the height stayed at 100%, and the picture sat as a band
  // inside a tall empty bordered box.
  for (const declaration of ['width:min(100cqw, 100cqh * var(--lb-ratio', 'height:auto']) {
    assert.ok(frame.includes(declaration), `.lightbox__frame must carry ${declaration}`);
  }
  assert.match(css, /\.lightbox__viewport\{[^}]*container-type:size/);
  // The entry animation may not live on the frame: with `fill: both` it keeps
  // writing its final `transform:none` after it ends, which outranks the inline
  // transform the zoom sets and leaves the zoom dead.
  assert.ok(!frame.includes('animation'), '.lightbox__frame must not carry an animation');
  assert.match(css, /\.lightbox__image\{[^}]*width:100%[^}]*height:100%/);
});

test('the Lightbox inerts the page behind it and forgets its zoom with the picture', async () => {
  const source = await readFile(
    join(showroomRoot, 'src', 'components', 'showcase', 'Lightbox.tsx'),
    'utf8',
  );

  // The dialog sits in a portal on <body>, so the whole page can go inert.
  assert.match(source, /createPortal\(/);
  assert.match(source, /document\.body,/);
  assert.match(source, /getElementById\('showroom-root'\)/);
  assert.match(source, /setAttribute\('inert', ''\)/);
  assert.match(source, /setAttribute\('aria-hidden', 'true'\)/);
  assert.match(source, /removeAttribute\('inert'\)/);
  assert.match(source, /removeAttribute\('aria-hidden'\)/);
  // Focus may only return once the page is reachable again.
  const cleanup = source.match(/removeAttribute\('aria-hidden'\)[\s\S]*?returnFocus\.focus\(\)/);
  assert.ok(cleanup, 'returnFocus must be restored after the inert attributes are dropped');

  // The zoom belongs to one picture, not to a bare boolean. Its display follows
  // the requested index so the outgoing shot settles before the incoming one
  // replaces it.
  assert.match(source, /zoom\.index === activeIndex/);
  assert.match(source, /setZoom\(\{\s*index: shownIndex/);
  // ...and the origin outlives the zoom itself: dropping the state outright
  // would snap the origin back to the centre while the picture is still
  // travelling, swinging it across the viewport instead of letting it settle.
  assert.match(source, /transformOrigin: frameZoom\?\.origin/);
  assert.match(source, /setZoom\(\{ \.\.\.activeZoom, zoomed: false \}\)/);

  // Neither the closing backdrop nor any other tabindex="-1" node is a tab stop.
  assert.match(source, /className="lightbox__backdrop"[\s\S]*?tabIndex=\{-1\}/);
  assert.match(source, /button:not\(\[disabled\]\):not\(\[tabindex="-1"\]\)/);
});

test('the full view holds its frame until the next picture has decoded', async () => {
  const source = await readFile(
    join(showroomRoot, 'src', 'components', 'showcase', 'Lightbox.tsx'),
    'utf8',
  );

  // The frame's ratio comes from the capture it draws, and the image inside it
  // is `object-fit: contain`. Advancing the ratio on the press re-letterboxes
  // the picture that is still on screen — the outgoing shot visibly rescales
  // for as long as the next file takes to arrive, which on a cold phone is
  // seconds. So the frame draws a picture that lags the request.
  assert.match(source, /const \[shownIndex, setShownIndex\] = useState\(activeIndex\)/);
  assertShownCaptureDrivesRatio(source);

  const preloadEffect = source.match(
    /useEffect\(\(\) => \{\s*if \(activeIndex === shownIndex\)[\s\S]*?\}, \[activeIndex, shownIndex, captures\]\);/,
  )?.[0];
  assert.ok(
    preloadEffect,
    'the preload effect must stay scoped to the requested and shown captures',
  );

  // The gate waits for pixels, not bytes, and survives a file it cannot decode.
  assert.match(preloadEffect, /new Image\(\)/);
  assert.match(preloadEffect, /preload\.decode\(\)\.then\(settle, settle\)/);
  assert.match(preloadEffect, /preload\.onerror = settle/);

  // A transfer that never settles must eventually release the held frame, and
  // both a normal settlement and effect cleanup must disarm that recovery.
  assert.match(source, /const IMAGE_PRELOAD_TIMEOUT_MS = 10_000/);
  assert.match(preloadEffect, /let timedOut = false/);
  const timeoutCommit = preloadEffect.match(/const commit = \(\) => \{([\s\S]*?)^\s*\};/m)?.[1];
  assert.ok(
    timeoutCommit,
    'the preload timeout must identify its forced commit before releasing the frame',
  );
  assert.match(timeoutCommit, /timedOut = true;/);
  assert.match(timeoutCommit, /settle\(\);/);
  assert.match(
    preloadEffect,
    /const timeout = window\.setTimeout\(commit, IMAGE_PRELOAD_TIMEOUT_MS\)/,
  );
  const settleBody = preloadEffect.match(/const settle = \(\) => \{([\s\S]*?)^\s*\};/m)?.[1];
  assert.ok(settleBody, 'the preload effect must define a settle function');
  assert.match(settleBody, /window\.clearTimeout\(timeout\);/);

  // A second press must supersede the first preload rather than race it: a
  // stale resolution landing late would send the reader back a picture, while
  // leaving its fetch alive would compete with the picture now being requested.
  assert.match(preloadEffect, /let superseded = false/);
  assert.match(preloadEffect, /if \(!superseded\) setShownIndex\(activeIndex\)/);
  const preloadCleanup = preloadEffect.match(/return \(\) => \{([\s\S]*?)^\s*\};/m)?.[1];
  assert.ok(preloadCleanup, 'the preload effect must return a cleanup function');
  for (const statement of [
    /superseded = true;/,
    /window\.clearTimeout\(timeout\);/,
    /preload\.src = '';/,
    /preload\.srcset = '';/,
  ]) {
    assert.match(preloadCleanup, statement);
  }
  assert.match(preloadCleanup, /if \(!timedOut\) \{/);

  // The press still needs a visual and assistive answer while the frame holds.
  assert.match(source, /data-swapping=\{swapping \? 'true' : 'false'\}/);
  assert.match(source, /aria-busy=\{swapping \? 'true' : undefined\}/);
  const counterTag = source.match(/<span\b[^>]*\bclassName="lightbox__counter"[^>]*>/)?.[0];
  assert.ok(counterTag, 'the lightbox counter must remain a span');
  assert.match(counterTag, /aria-live="polite"/);
  assert.match(counterTag, /aria-atomic="true"/);
  const counterStart = source.indexOf(counterTag);
  const counterRegion = source.slice(counterStart, source.indexOf('<button', counterStart));
  assert.match(counterRegion, /className="visually-hidden"/);
  assert.match(counterRegion, /\{capture\.title\}/);
  assert.match(counterRegion, /\{counter\}/);
});

test('the full view carries the live plate for the capture that has one', async () => {
  const source = await readFile(
    join(showroomRoot, 'src', 'components', 'showcase', 'Lightbox.tsx'),
    'utf8',
  );
  const data = await readFile(join(showroomRoot, 'src', 'data', 'showcase.ts'), 'utf8');

  assert.match(source, /import \{ VisualizerPlate \}/);
  assert.match(source, /capture\.visualizer && <VisualizerPlate \/>/);
  // The frame, not the image, carries the zoom — otherwise the plate stays put
  // while the picture under it grows.
  assert.match(
    source,
    /className="lightbox__frame"[\s\S]*?transform: activeZoom \? 'scale\(2\.1\)'/,
  );
  assertShownCaptureDrivesRatio(source);
  // Exactly one capture claims the plate today: the Android Now Playing scene.
  assert.equal((data.match(/visualizer: true/g) ?? []).length, 1);
  assert.match(data, /id: 'android-visualizer'[\s\S]{0,420}?visualizer: true/);
});

test('show-26 an opened picture flies out of its tile and leaves no transform behind', async () => {
  const flight = await readFile(
    join(showroomRoot, 'src/components/showcase/lightboxFlight.ts'),
    'utf8',
  );
  // Measured from the tile that was pressed, not from a fixed starting size.
  assert.match(flight, /tile\.getBoundingClientRect\(\)/);
  assert.match(flight, /picture\.getBoundingClientRect\(\)/);
  // Reduced motion gets no flight at all.
  assert.match(flight, /matchMedia\('\(prefers-reduced-motion: reduce\)'\)\.matches\) return/);
  // A filled animation would keep writing `transform: none` and kill the zoom.
  assert.doesNotMatch(flight, /fill:/);
  assert.doesNotMatch(flight, /pointermove|requestAnimationFrame/);

  const lightbox = await readFile(
    join(showroomRoot, 'src/components/showcase/Lightbox.tsx'),
    'utf8',
  );
  assert.match(lightbox, /flyFromTile\(picture, openedFrom\.current\)/);

  const css = await readFile(join(showroomRoot, 'src/components/showcase/lightbox.css'), 'utf8');
  // The plain entrance steps aside, or both would run on the same element.
  assert.match(css, /\.lightbox__zoom\[data-flight\]\s*\{\s*animation: none;/);
  // Only while flying may the picture cross the viewport box; landed, the box
  // clips again so the click zoom stays inside it.
  assert.match(
    css,
    /\.lightbox__viewport:has\(\.lightbox__zoom\[data-flight="flying"\]\)\s*\{\s*overflow: visible;/,
  );
});

test('show-30 a picture opened from a tile nearly its own size lifts off the page', async () => {
  const flight = await readFile(
    join(showroomRoot, 'src/components/showcase/lightboxFlight.ts'),
    'utf8',
  );
  // Decided by the measured growth, not by a viewport width: a phone tile on a
  // desktop can be as close to its full view as a desktop tile on a phone.
  assert.match(flight, /const LIFT_FROM_SCALE = 0\.85;/);
  assert.match(flight, /scale >= LIFT_FROM_SCALE/);
  assert.doesNotMatch(flight, /max-width|innerWidth/);
  // The lift is a crest inside the same unfilled flight, still starting on the
  // tile's own rectangle and still ending without a transform.
  assert.match(flight, /const LIFT_CREST = 1\.035;/);
  assert.match(flight, /transform: `scale\(\$\{LIFT_CREST\}\)`, offset: LIFT_CREST_AT/);
  assert.match(flight, /\{ transform: 'none', opacity: 1 \},\s*\]/);
});

test('the lightbox controls draw their icons and centre them in the button', async () => {
  const lightbox = await readFile(
    join(showroomRoot, 'src/components/showcase/Lightbox.tsx'),
    'utf8',
  );
  // A typed arrow sits on its font's baseline, below the middle of the button.
  assert.doesNotMatch(lightbox, /[←→✕]/u);
  for (const name of ['previous', 'next', 'close']) {
    assert.match(lightbox, new RegExp(`<LightboxIcon name="${name}" />`));
  }
  const css = await readFile(join(showroomRoot, 'src/components/showcase/lightbox.css'), 'utf8');
  const button = css.match(/\.lightbox__controls button\s*\{[^}]*\}/)?.[0] ?? '';
  assert.match(button, /display: grid;/);
  assert.match(button, /place-items: center;/);
  assert.match(button, /padding: 0;/);
});

test('show-29 a closed picture flies back into the tile it was opened from', async () => {
  const flight = await readFile(
    join(showroomRoot, 'src/components/showcase/lightboxFlight.ts'),
    'utf8',
  );
  const back = flight.slice(flight.indexOf('export function flyToTile'));
  assert.notEqual(back, flight.slice(-1), 'flyToTile exists');
  // No tile, no flight; reduced motion closes at once.
  assert.match(back, /if \(!tile \|\| typeof picture\.animate !== 'function'\) return false;/);
  assert.match(back, /matchMedia\('\(prefers-reduced-motion: reduce\)'\)\.matches\) return false;/);
  // Only a landed picture at 1x flies; mid-entrance or zoomed it closes at once.
  assert.match(back, /if \(picture\.dataset\.flight !== 'landed'\) return false;/);
  assert.match(back, /querySelector\('\[data-zoomed="true"\]'\)\) return false;/);
  assert.match(back, /picture\.getBoundingClientRect\(\)/);
  assert.match(back, /tile\.getBoundingClientRect\(\)/);
  // The dialog must close whether the flight finishes or is cancelled.
  // It lands opaque: the tile underneath shows the same picture, so a
  // half-faded landing would end in a blink instead of a hand-over.
  assert.doesNotMatch(back, /opacity/);
  assert.match(back, /addEventListener\('finish', land\)/);
  assert.match(back, /addEventListener\('cancel', land\)/);

  const lightbox = await readFile(
    join(showroomRoot, 'src/components/showcase/Lightbox.tsx'),
    'utf8',
  );
  assert.match(lightbox, /flyToTile\(picture, openedFrom\.current, onClose\)/);
  // Every way out takes the same path: Escape, the cross and the ground.
  assert.doesNotMatch(lightbox, /onClick=\{onClose\}/);
  assert.equal((lightbox.match(/onClick=\{requestClose\}/g) ?? []).length, 2);
  // After an arrow press the shown picture no longer belongs to that tile.
  assert.match(lightbox, /openedFrom\.current = null;/);
  // A dialog on its way out answers neither pointer nor arrow keys.
  assert.match(lightbox, /dialog\.inert = true;/);
  assert.match(
    lightbox,
    /handleKeyDown = \(event: KeyboardEvent\) => \{\s*if \(closing\.current\) return;/,
  );

  const css = await readFile(join(showroomRoot, 'src/components/showcase/lightbox.css'), 'utf8');
  // The scroll lock must not move the page: the tile the flight is measured
  // against would sit elsewhere once the scrollbar comes back.
  const global = await readFile(join(showroomRoot, 'src/styles/global.css'), 'utf8');
  assert.match(global, /^html \{[^}]*scrollbar-gutter: stable;/m);
  assert.match(css, /\.lightbox\[data-closing\] \.lightbox__viewport\s*\{\s*overflow: visible;/);
  assert.match(css, /\.lightbox\[data-closing\]\s*\{[^}]*background-color: transparent;/);
});
