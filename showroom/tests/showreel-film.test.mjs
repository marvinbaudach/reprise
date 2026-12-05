import assert from 'node:assert/strict';
import { readFile, stat } from 'node:fs/promises';
import { join } from 'node:path';
import { test } from 'node:test';

const showroomRoot = new URL('..', import.meta.url).pathname;
const appSource = join(showroomRoot, 'src', 'App.tsx');
// Intentionally loose: a false positive fails loudly, while a false negative would fail silently.
const mounted = /ShowreelFilm/.test(await readFile(appSource, 'utf8'));
const filmDir = mounted
  ? join(showroomRoot, 'public', 'media', 'showreel')
  : join(showroomRoot, 'media', 'showreel');
const filmFiles = [
  'showreel-1080.mp4',
  'showreel-1080.webm',
  'showreel-720.mp4',
  'showreel-720.webm',
  'showreel-poster.jpg',
  'showreel-poster.webp',
];

test('the product film follows the hero and comes before the features', async () => {
  const html = await readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8');
  const chapter = html.match(/<section id="film"[\s\S]+?<section id="features"/)?.[0];
  assert.ok(chapter);

  // One product film, directly under the hero.
  assert.match(chapter, /data-showcase="showreel-film"/);
  assert.match(chapter, /<video/);
  assert.doesNotMatch(chapter, /data-layout="design-mosaic"/);
});

test('the film never starts itself', async () => {
  const source = await readFile(
    join(showroomRoot, 'src', 'components', 'showcase', 'ShowreelFilm.tsx'),
    'utf8',
  );

  // A self-start is a client-side effect, and the prerenderer never runs
  // effects, so the built page cannot expose this regression.
  assert.doesNotMatch(source, /IntersectionObserver/);
  assert.doesNotMatch(source, /useEffect/);
});

test('the film runs once, with sound, and offers itself again', async () => {
  const source = await readFile(
    join(showroomRoot, 'src', 'components', 'showcase', 'ShowreelFilm.tsx'),
    'utf8',
  );
  // Up to the first <source>: the arrow functions in the handlers make a
  // non-greedy match on `>` stop inside the open tag.
  const element = source.match(/<video[\s\S]+?<source/)?.[0];
  assert.ok(element);

  // A reader who presses play asked for the film, sound included, and asked for
  // it once — so neither attribute may come back onto the element.
  assert.doesNotMatch(element, /^\s*muted$/m);
  assert.doesNotMatch(element, /^\s*loop$/m);

  // Running out is a state of its own: the last frame stays up, and the button
  // has to offer the film again from the top.
  assert.match(element, /onEnded=/);
  assert.match(source, /currentTime = 0/);

  // The cut fades its end card to black, so the true last frame is an empty
  // rectangle. Coming to rest has to mean the card, not the black after it.
  assert.match(source, /duration - END_CARD_HOLD_SECONDS/);
  // The new encode fades to black over its last 0.9 s, so the hold has to be
  // longer than that fade to land on the lit card.
  const film = await readFile(join(showroomRoot, 'src', 'data', 'film.ts'), 'utf8');
  const hold = Number(film.match(/END_CARD_HOLD_SECONDS = ([\d.]+);/)?.[1]);
  assert.ok(hold > 0.9, `the end-card hold of ${hold} s does not clear the 0.9 s fade`);
  assert.equal(hold, 1.2);
});

test('nothing is left of the caption track', async () => {
  const source = await readFile(
    join(showroomRoot, 'src', 'components', 'showcase', 'ShowreelFilm.tsx'),
    'utf8',
  );

  // The CC toggle went unused, so the track went with it. A <track> that comes
  // back without its `showreel.vtt` would be a 404 on every play.
  assert.doesNotMatch(source, /<track/);
  assert.doesNotMatch(source, /textTracks/);
  assert.doesNotMatch(source, /\.vtt/);
});

test('the encodes are served exactly when the film is on the page', async () => {
  const publicFilmDir = join(showroomRoot, 'public', 'media', 'showreel');

  if (mounted) {
    for (const name of filmFiles) await stat(join(publicFilmDir, name));
    return;
  }

  await assert.rejects(stat(publicFilmDir), { code: 'ENOENT' });
  const repositoryFilmDir = join(showroomRoot, 'media', 'showreel');
  for (const name of filmFiles) await stat(join(repositoryFilmDir, name));
});

test('every file the film section names is present in the repository', async () => {
  for (const name of [
    'showreel-720.webm',
    'showreel-1080.webm',
    'showreel-720.mp4',
    'showreel-1080.mp4',
    'showreel-poster.webp',
  ]) {
    const info = await stat(join(filmDir, name));
    assert.ok(info.size > 0, `${name} is empty`);
  }
});

test('the ladder stays a ladder, and no step of it runs away', async () => {
  // Mounting the film puts these bytes into the deploy, and nothing in CI weighs
  // them. A visitor downloads exactly one encode, so the cap is per file — but
  // the smaller step has to stay the smaller step, or the ladder is decoration.
  const weigh = async (name) => (await stat(join(filmDir, name))).size;

  // The trailer runs 91.9 s, so the caps scale with it: the phone-sized steps
  // stay under eight megabytes, the 1080p steps under thirty-two.
  for (const name of ['showreel-720.mp4', 'showreel-720.webm']) {
    assert.ok((await weigh(name)) < 8_000_000, `${name} exceeds eight megabytes`);
  }
  for (const name of ['showreel-1080.mp4', 'showreel-1080.webm']) {
    assert.ok((await weigh(name)) < 32_000_000, `${name} exceeds thirty-two megabytes`);
  }
  assert.ok((await weigh('showreel-720.mp4')) < (await weigh('showreel-1080.mp4')));
  assert.ok((await weigh('showreel-720.webm')) < (await weigh('showreel-1080.webm')));
  assert.ok((await weigh('showreel-poster.webp')) < 200_000);
});
