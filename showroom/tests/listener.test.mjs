import assert from 'node:assert/strict';
import { readFile, stat } from 'node:fs/promises';
import { join } from 'node:path';
import { test } from 'node:test';

import { followLevel, NOD_REST, NOD_STEPS, nodStep } from '../src/lib/listenerNod.ts';

const showroomRoot = new URL('..', import.meta.url).pathname;
const beat = Array.from({ length: 640 }, (_, timestamp) => timestamp);

test('silence leaves the head at rest, and a louder track takes it further down', () => {
  assert.ok(beat.every((at) => nodStep(at, 0) === NOD_REST));
  const deepest = (energy) => Math.max(...beat.map((at) => nodStep(at, energy)));
  assert.ok(deepest(0.3) < deepest(0.7));
  assert.ok(deepest(1) > NOD_STEPS - 1.1);
  assert.ok(
    beat.every((at) => nodStep(at, 5) <= NOD_STEPS - 1),
    'no step beyond the sheet',
  );
});

test('the head follows a jump in level without jerking', () => {
  const afterOneFrame = followLevel(0, 1, 16);
  assert.ok(afterOneFrame > 0 && afterOneFrame < 0.1);
  assert.ok(followLevel(0, 1, 2_000) > 0.99);
  assert.equal(followLevel(0.4, 1, -5), 0.4, 'a clock that runs backwards moves nothing');
});

test('the page ships the still picture and leaves the sheets to the script', async () => {
  const html = await readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8');
  const figure = html.match(/<div class="listener"[\s\S]+?<\/div>/)?.[0];
  assert.ok(figure);
  assert.match(figure, /aria-hidden="true"/);
  assert.match(figure, /listener-still\.webp"[^>]*loading="lazy"/);
  assert.doesNotMatch(html, /listener\.webp|listener-light\.webp/);

  const sizes = await Promise.all(
    ['listener.webp', 'listener-light.webp', 'listener-still.webp'].map(
      async (name) => (await stat(join(showroomRoot, 'dist/media/listener', name))).size,
    ),
  );
  assert.ok(sizes.reduce((sum, size) => sum + size, 0) < 400 * 1024, `sheets weigh ${sizes}`);
});
