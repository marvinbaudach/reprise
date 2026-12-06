import assert from 'node:assert/strict';
import { access, readFile, stat } from 'node:fs/promises';
import { join } from 'node:path';
import { test } from 'node:test';

const showroomRoot = new URL('..', import.meta.url).pathname;
const outputPath = join(showroomRoot, 'dist', 'index.html');

async function prerenderedPage() {
  return readFile(outputPath, 'utf8');
}

test('the prerendered page opens with real GNOME and Android product media', async () => {
  const html = await prerenderedPage();

  assert.match(html, /data-showcase="hero-product"/);
  assert.match(
    html,
    /Reprise on GNOME playing Copper Hours by Dahlia Reyes, with the full sidebar, the music library and a song visualization beside it/,
  );
  assert.match(html, /Reprise on Android showing the audio-reactive Now Playing scene/);
});

test('the screenshot mosaic is gone from the page and from the tree', async () => {
  const html = await prerenderedPage();

  // The features section is a captioned grid, one title and one sentence per
  // view. The old uncaptioned mosaic and its component stay deleted.
  assert.doesNotMatch(html, /data-showcase="product-gallery"/);
  assert.doesNotMatch(html, /data-layout="design-mosaic"/);
  assert.match(html, /data-showcase="showreel-film"/);
  await assert.rejects(
    access(join(showroomRoot, 'src', 'components', 'showcase', 'ProductGallery.tsx')),
    { code: 'ENOENT' },
  );
});

test('every screenshot the page ships is copied into the build and stays below one megabyte', async () => {
  const html = await prerenderedPage();
  const screenshots = [...html.matchAll(/<img\b[^>]*class="[^"]*product-shot[^"]*"[^>]*>/g)].map(
    ([tag]) => tag,
  );

  // The hero pair, then the eleven feature views. The Now Playing view appears in
  // both places, so thirteen tags name twelve files.
  assert.equal(screenshots.length, 13);
  for (const tag of screenshots) {
    assert.match(tag, /\balt="[^"]{12,}"/);
    assert.match(tag, /\bwidth="\d+"/);
    assert.match(tag, /\bheight="\d+"/);
  }

  const sources = [
    ...html.matchAll(/<img\b[^>]*class="[^"]*product-shot[^"]*"[^>]*src="([^"]+)"/g),
  ].map((match) => match[1]);

  assert.equal(new Set(sources).size, 12);
  for (const source of sources) {
    const relativePath = source.replace(/^\/reprise\//, '');
    const assetPath = join(showroomRoot, 'dist', relativePath);
    await access(assetPath);
    assert.ok((await stat(assetPath)).size < 1_000_000, `${relativePath} exceeds one megabyte`);
  }
});
