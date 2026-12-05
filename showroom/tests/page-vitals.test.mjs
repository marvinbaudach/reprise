import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { test } from 'node:test';

const showroomRoot = new URL('..', import.meta.url).pathname;

async function builtPage() {
  const html = await readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8');
  const assets = await readdir(join(showroomRoot, 'dist', 'assets'));
  const styles = await Promise.all(
    assets
      .filter((name) => name.endsWith('.css'))
      .map((name) => readFile(join(showroomRoot, 'dist', 'assets', name), 'utf8')),
  );
  return { html, css: styles.join('\n') };
}

test('the page fetches nothing from a third party', async () => {
  const { html, css } = await builtPage();
  // The two families used to arrive over two Google origins: a render-blocking
  // stylesheet on one, the files it named on the other. Every visitor paid both
  // round trips before any text could be set in the real face, and the swap that
  // followed moved everything under the hero — the page's whole layout shift.
  for (const source of [html, css]) {
    assert.doesNotMatch(source, /fonts\.googleapis\.com|fonts\.gstatic\.com/);
  }
  // Links out to the code are fine; loading from elsewhere is not.
  assert.doesNotMatch(html, /<(?:link|script)[^>]+(?:href|src)="https?:\/\//);
});

test('both faces are served from here and started with the document', async () => {
  const { html, css } = await builtPage();
  for (const face of ['archivo-latin', 'martian-mono-latin']) {
    assert.match(
      html,
      new RegExp(`rel="preload"[^>]*href="/reprise/brand/fonts/${face}\\.woff2"`),
      `${face} is declared but never preloaded`,
    );
    assert.match(css, new RegExp(`url\\(/reprise/brand/fonts/${face}\\.woff2\\)`));
  }
  assert.match(css, /font-display:swap/);

  const fonts = await readdir(join(showroomRoot, 'public/brand/fonts'));
  // Redistributing an OFL face means shipping its licence beside it.
  assert.ok(fonts.includes('OFL-Archivo.txt'));
  assert.ok(fonts.includes('OFL-MartianMono.txt'));
});

test('the two pictures above the fold are painted, not faded in', async () => {
  const { html } = await builtPage();
  const hero = html.match(/<section[^>]+data-showcase="design-hero"[\s\S]+?<\/section>/)?.[0];
  assert.ok(hero);

  // A tile fades its picture in as it arrives, which is right for the tiles a
  // reader scrolls onto and wrong for the largest paint of the page: the fade
  // is added straight onto the time the page takes to show something.
  const heroTiles = hero.match(/data-loading="[a-z]+"/g) ?? [];
  assert.equal(heroTiles.length, 2);
  assert.deepEqual(heroTiles, ['data-loading="false"', 'data-loading="false"']);

  for (const image of hero.match(/<img class="product-shot"[^>]+>/g) ?? []) {
    assert.match(image, /loading="eager"/);
    assert.match(image, /fetchPriority="high"/);
  }

  // Below the fold there is the film, and it waits its turn the same way the
  // mosaic it replaced did: nothing is fetched and nothing plays until the
  // reader asks for it.
  const film = html.slice(html.indexOf('data-showcase="showreel-film"'));
  assert.match(film, /preload="none"/);
  assert.doesNotMatch(film, /autoplay/i);
  assert.doesNotMatch(film, /fetchPriority="high"/);
  assert.doesNotMatch(film, /data-loading="false"/);
});

test('the prerendered HTML does not hide the feature images', async () => {
  const { html, css } = await builtPage();
  const features = html.match(/<section id="features"[\s\S]+?<\/section>/)?.[0];
  assert.ok(features);

  // A tile hides its picture only while script waits for the file, so without
  // JavaScript the server's markup must not carry that state at all.
  const tiles = [...features.matchAll(/<button\b[^>]*data-shot=""[^>]*>/g)].map(([tag]) => tag);
  assert.equal(tiles.length, 11);
  for (const tile of tiles) assert.doesNotMatch(tile, /data-loading=/);
  assert.match(css, /\.shot-tile\[data-loading=["']?true["']?\]/);
});

test('the feature grid sizes its images for its own columns', async () => {
  const { html } = await builtPage();
  const features = html.match(/<section id="features"[\s\S]+?<\/section>/)?.[0];
  assert.ok(features);

  const sizes = [...features.matchAll(/<img\b[^>]*\bsizes="([^"]+)"/g)].map((match) => match[1]);
  assert.equal(sizes.length, 11);
  assert.equal(sizes.filter((value) => value === '13rem').length, 3);
  assert.equal(sizes.filter((value) => value.startsWith('(min-width: 84rem) 22.5rem,')).length, 8);
});
