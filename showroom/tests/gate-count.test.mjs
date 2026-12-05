import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { test } from 'node:test';

const showroomRoot = new URL('..', import.meta.url).pathname;
const repoRoot = new URL('../..', import.meta.url).pathname;

/**
 * The gate names, derived here a second time and independently of the build. If
 * the page and this list disagree, one of them was not rebuilt, which is the
 * whole point of deriving instead of typing.
 */
async function gateNames() {
  const script = await readFile(join(repoRoot, 'scripts', 'check-merge-readiness.sh'), 'utf8');
  const names = [...script.matchAll(/^\s*gate\s+(["'])([^"']+)\1(?:\s|$)/gm)].map(
    (match) => match[2],
  );
  assert.ok(names.length > 0, 'the gate script must carry gate calls');
  return names;
}

async function sourceFiles() {
  const files = [];
  // Where a reader meets the number: the components and the data behind them.
  const roots = [join(showroomRoot, 'src', 'components'), join(showroomRoot, 'src', 'data')];
  while (roots.length) {
    const dir = roots.pop();
    for (const entry of await readdir(dir, { withFileTypes: true })) {
      const full = join(dir, entry.name);
      if (entry.isDirectory()) roots.push(full);
      else if (/\.tsx?$/.test(entry.name)) files.push(full);
    }
  }
  return files;
}

test('show-10 the gate count is nowhere a literal and the page shows the derived number', async () => {
  const count = String((await gateNames()).length);

  for (const file of await sourceFiles()) {
    const source = await readFile(file, 'utf8');
    assert.doesNotMatch(
      source,
      // `_` is the numeric separator: `30_000` is thirty thousand, not the count 30.
      new RegExp(`(?<![\\d._])${count}(?![\\d._])`),
      `${file} types the gate count instead of deriving it`,
    );
  }

  const html = await readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8');
  const hood = html.match(/<section id="under-the-hood"[\s\S]+?<\/section>/)?.[0];
  assert.ok(hood);
  assert.match(
    hood.replace(/<!-- -->/g, ''),
    new RegExp(`Every change passes ${count} automated checks before it merges\\.`),
  );

  // The count is no longer part of the meta description, and no placeholder is left.
  assert.doesNotMatch(html, /%GATE_COUNT%/);
  const template = await readFile(join(showroomRoot, 'index.html'), 'utf8');
  assert.doesNotMatch(template, /%GATE_COUNT%|\bgates\b/);
});
