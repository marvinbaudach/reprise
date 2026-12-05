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

test('the automation section presents the exact CLI commands and seven MCP capability defaults', async () => {
  const html = await readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8');
  const css = await builtCss();
  const authoredCss = await readFile(
    join(showroomRoot, 'src', 'components', 'chapters', 'AutomationSection.css'),
    'utf8',
  );
  const section = html.match(/<section id="automation"[\s\S]+?<\/section>/)?.[0];

  assert.ok(section);
  assert.match(section, /data-ground="oklch\(13% 0\.016 269\)"/);
  assert.match(section, /The same library, ready for automation\./);
  assert.doesNotMatch(section, / style=/);
  // The captions name the tool; the figure they once numbered is gone.
  assert.match(section, /<span>reprise-cli<\/span>/);
  assert.match(section, /<span>reprise-mcp<\/span>/);
  assert.doesNotMatch(section, /frontend 0\d/);
  for (const command of [
    'library summary',
    'search &quot;portishead&quot;',
    'playlist create &quot;Focus&quot;',
    'scan ~/Music',
    'instrumental create 481',
    'jobs status --batch b-2f9c',
    'events tail --since 0',
    'concerts list --all --json',
  ]) {
    assert.match(section, new RegExp(`reprise-cli ${command}`));
  }
  for (const [capability, state] of [
    ['library:read', 'on'],
    ['playback:control', 'on'],
    ['playlist:create', 'off'],
    ['playlist:manage', 'off'],
    ['sources:manage', 'off'],
    ['tags:write', 'off'],
    ['device:sync', 'off'],
  ]) {
    assert.match(
      section,
      new RegExp(
        `${capability}[\\s\\S]+?class="capability__state capability__state--${state}">${state}<`,
      ),
    );
  }
  assert.equal((section.match(/class="capability"/g) ?? []).length, 7);
  assert.match(
    css,
    /\.headless-grid\{[^}]*grid-template-columns:repeat\(auto-fit,minmax\(min\(100%,340px\),1fr\)/,
  );
  assert.match(
    css,
    /\.headless-card\{[^}]*border:1px solid oklch\(28% \.018 269\)[^}]*border-radius:12px/,
  );
  assert.match(authoredCss, /background: oklch\(17% 0\.016 269 \/ 0\.72\)/);
});
