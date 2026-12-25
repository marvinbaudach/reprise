import assert from 'node:assert/strict';
import { readFile, stat } from 'node:fs/promises';
import { join } from 'node:path';
import { test } from 'node:test';
import { gunzipSync } from 'node:zlib';

import { createListenerLife, directionTo, lidClosed } from '../src/lib/listenerLife.ts';
import { DEEPEST_NOD, followLevel, nodAngle } from '../src/lib/listenerNod.ts';

const showroomRoot = new URL('..', import.meta.url).pathname;
const beat = Array.from({ length: 640 }, (_, timestamp) => timestamp);

/** Runs the figure at 60 frames a second and returns every pose. */
function live(life, milliseconds, target, { from = 0, movedAt = from, nod = 0 } = {}) {
  const poses = [];
  for (let at = from; at < from + milliseconds; at += 16) {
    poses.push(life.step(at, target, movedAt, nod));
  }
  return poses;
}

test('silence leaves the head at rest, and a louder track takes it further down', () => {
  assert.ok(beat.every((at) => nodAngle(at, 0) === 0));
  const deepest = (energy) => Math.max(...beat.map((at) => nodAngle(at, energy)));
  assert.ok(deepest(0.3) < deepest(0.7));
  assert.ok(deepest(1) > DEEPEST_NOD - 0.1);
  assert.ok(beat.every((at) => nodAngle(at, 5) <= DEEPEST_NOD));
});

test('the head follows a jump in level without jerking', () => {
  const afterOneFrame = followLevel(0, 1, 16);
  assert.ok(afterOneFrame > 0 && afterOneFrame < 0.1);
  let energy = 0;
  for (let at = 0; at < 2_000; at += 16) energy = followLevel(energy, 1, 16);
  assert.ok(energy > 0.99);
  assert.equal(followLevel(1, 1, 5_000), 0, 'after a pause the nod begins at rest');
  assert.equal(followLevel(0.4, 1, -5), 0.4, 'a clock that runs backwards moves nothing');
});

test('head and eyes together look at the pointer, also while the head nods', () => {
  for (const nod of [0, 10]) {
    for (const target of [directionTo(200, 60, 90), directionTo(-200, -40, 90)]) {
      const pose = live(
        createListenerLife(() => 0.5),
        3_000,
        target,
        { nod },
      ).at(-1);
      assert.ok(Math.abs(pose.head.yaw + pose.eyes.yaw - target.yaw) < 1);
      assert.ok(Math.abs(pose.head.pitch + pose.eyes.pitch - target.pitch) < 1);
    }
  }
});

test('the eyes arrive before the head, and neither turns further than a neck does', () => {
  const target = directionTo(100_000, 0, 90);
  const poses = live(
    createListenerLife(() => 0.5),
    3_000,
    target,
  );
  assert.ok(poses[8].eyes.yaw > 25, 'the eyes are there after an eighth of a second');
  assert.ok(poses[8].head.yaw < 5, 'the head is still on its way');
  assert.ok(poses.every((pose) => pose.head.yaw <= 26 && Math.abs(pose.eyes.yaw) <= 30));
});

test('a resting pointer is not stared at for ever', () => {
  const target = directionTo(150, 0, 90);
  const gaze = ({ head, eyes }) => head.yaw + eyes.yaw;
  const poses = live(
    createListenerLife(() => 0.3),
    12_000,
    target,
  );
  assert.ok(Math.abs(gaze(poses[200]) - target.yaw) < 1);
  assert.ok(poses.slice(260).some((pose) => Math.abs(gaze(pose) - target.yaw) > 10));
});

test('it blinks with both eyes every few seconds and opens them again', () => {
  const poses = live(
    createListenerLife(() => 0.5),
    30_000,
    null,
  );
  const shut = poses.filter(
    (pose, index) => pose.closed[0] === 1 && poses[index - 1]?.closed[0] !== 1,
  );
  assert.ok(shut.length >= 5 && shut.length <= 25, `${shut.length} blinks in 30 s`);
  assert.ok(poses.every(({ closed }) => closed[0] === closed[1]));
  assert.ok(poses.filter(({ closed }) => closed[0] > 0).length < poses.length * 0.15);
  assert.equal(lidClosed(-1, 190), 0);
  assert.equal(lidClosed(191, 190), 0);
});

test('coming back after a pause does not make the head jump', () => {
  const life = createListenerLife(() => 0.5);
  const before = live(life, 2_000, directionTo(-300, 0, 90)).at(-1);
  const after = life.step(60_000, directionTo(300, 0, 90), 60_000, 0);
  assert.ok(Math.abs(after.head.yaw - before.head.yaw) < 16);
});

test('a wink closes one eye only, and a second one has to wait', () => {
  const life = createListenerLife(() => 0.5);
  live(life, 2_000, null);
  life.wink(2_000);
  const winked = live(life, 600, null, { from: 2_000 });
  assert.ok(winked.some(({ closed }) => closed[1] === 1 && closed[0] === 0));
  life.wink(2_600);
  assert.ok(live(life, 300, null, { from: 2_600 }).every(({ closed }) => closed[0] === closed[1]));
});

test('the page ships the still picture and leaves the model to the script', async () => {
  const html = await readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8');
  const figure = html.match(/<div class="listener"[\s\S]+?<\/div>/)?.[0];
  assert.ok(figure);
  assert.match(figure, /aria-hidden="true"/);
  assert.match(figure, /listener-still\.webp"[^>]*loading="lazy"/);
  assert.doesNotMatch(html, /listener\.bin|listener-materials\.webp/);

  const sizes = await Promise.all(
    ['listener.bin', 'listener-materials.webp', 'listener-still.webp'].map(
      async (name) => (await stat(join(showroomRoot, 'dist/media/listener', name))).size,
    ),
  );
  assert.ok(sizes.reduce((sum, size) => sum + size, 0) < 400 * 1024, `the figure weighs ${sizes}`);
});

test('the mesh is whole: every index names a vertex, every vertex a known part and material', async () => {
  const mesh = gunzipSync(
    await readFile(join(showroomRoot, 'public/media/listener', 'listener.bin')),
  );
  const vertices = mesh.readUInt32LE(0);
  const indices = mesh.readUInt32LE(4);
  assert.equal(mesh.length, 8 + vertices * 16 + indices * 2);
  for (let index = 0; index < indices; index += 1) {
    assert.ok(mesh.readUInt16LE(8 + vertices * 16 + index * 2) < vertices);
  }
  for (let vertex = 0; vertex < vertices; vertex += 1) {
    assert.ok(mesh[8 + vertex * 16 + 12] <= 9 && mesh[8 + vertex * 16 + 13] <= 7);
  }
});
