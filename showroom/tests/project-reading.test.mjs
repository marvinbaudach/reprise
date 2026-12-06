import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';

const root = new URL('..', import.meta.url);

test('the overview puts the film directly under the hero and before the features', async () => {
  const html = await readFile(new URL('dist/index.html', root), 'utf8');
  const hero = html.match(/data-showcase="design-hero"[\s\S]*?<\/section>/)?.[0];
  assert.ok(hero);
  assert.match(
    html,
    /<video[^>]+controls=""/,
    'native video controls are available before JavaScript enhancement',
  );
  assert.match(hero, /href="#film"/);
  assert.ok(html.indexOf('id="film"') < html.indexOf('id="features"'));
  assert.ok(html.indexOf('id="rp-top"') < html.indexOf('id="film"'));
  // Nothing about the engineering is folded away behind a disclosure any more,
  // and the removed case studies leave no trace.
  assert.doesNotMatch(html, /<summary[^>]*>(?:Code breakdown|Read the quality case study|Sources)/);
});

test('no label sits above a heading, and no record markup leaks into the text', async () => {
  const html = await readFile(new URL('dist/index.html', root), 'utf8');
  const body = html.slice(html.indexOf('<body')).replace(/<(script|style)\b[\s\S]*?<\/\1>/g, '');
  // Headings name their sections; a tracked label above them only repeated it.
  assert.doesNotMatch(body, /class="[^"]*\beyebrow\b/);
  assert.doesNotMatch(body, /chapter__eyebrow|availability__eyebrow|chapter-four__eyebrow/);
  // No raw Markdown reaches the page.
  const text = body.replace(/<[^>]+>/g, ' ');
  assert.doesNotMatch(text, /`/, 'a Markdown backtick reached the page');
});

test('reading never depends on entrances or count-up effects', async () => {
  const source = await readFile(new URL('src/hooks/usePageChoreography.ts', root), 'utf8');
  assert.doesNotMatch(
    source,
    /prepareReveals|sweepReveals|prepareCounter|runCounter|moveOil|onPointerMove/,
  );
  // The backdrop drifts again (SHOW-25), but it is decoration behind the text:
  // nothing a reader needs waits for it.
  const backdrop = await readFile(new URL('src/components/chrome/Backdrop.tsx', root), 'utf8');
  assert.match(backdrop, /aria-hidden="true"/);
});

/**
 * The page is a pitch, not a changelog. The prose a visitor sees without
 * opening a disclosure — paragraphs, list items, captions — has a word budget,
 * and no visible paragraph may grow past a quick read. Diagram labels and the
 * ledger table are figures, not prose, and do not count. A newly landed feature
 * earns a line in a feature list, never another paragraph; depth belongs
 * inside a `<details>`. The ledger price is exempt because it is quoted
 * verbatim from its measurement record.
 *
 * Reset on 2026-12-05 for the project-first page: the engineering chapters are
 * gone, and eight one-sentence feature tiles, the install and get-involved
 * sections took their place. The copy measured 502 words, so the budget is that
 * plus a small margin. Raising it needs a reason, not a new feature paragraph.
 *
 * Raised to 540 on 2026-12-05 when the Radio, Library Doctor and Layout controls
 * tiles came back: three more titles and one-sentence summaries took the copy
 * to 528 words.
 *
 * Raised to 550 on 2026-12-05 when the seek bar left its fold: its one-line
 * caption, which the page drew only after the track had loaded, is now part of
 * the prerendered section, 21 words. The bar's explanation stays inside a
 * `<details>` and does not count.
 */
const VISIBLE_PROSE_BUDGET = 550;
const PARAGRAPH_WORD_LIMIT = 30;

function visibleText(html) {
  return html
    .replace(/<(script|style)\b[\s\S]*?<\/\1>/g, '')
    .replace(/<details\b[\s\S]*?<\/details>/g, '');
}

function proseBlocks(html) {
  const visible = visibleText(html.slice(html.indexOf('<body')));
  return [...visible.matchAll(/<(p|li|figcaption)\b([^>]*)>([\s\S]*?)<\/\1>/g)]
    .map(([, , attributes, inner]) => ({ attributes, inner }))
    .filter(({ attributes }) => !/ledger__price/.test(attributes));
}

function countWords(fragment) {
  return fragment
    .replace(/<[^>]+>/g, ' ')
    .split(/\s+/)
    .filter(Boolean).length;
}

test('the prose visible without a disclosure stays within its word budget', async () => {
  const html = await readFile(new URL('dist/index.html', root), 'utf8');
  const words = proseBlocks(html).reduce((sum, { inner }) => sum + countWords(inner), 0);
  assert.ok(
    words <= VISIBLE_PROSE_BUDGET,
    `${words} visible prose words exceed the budget of ${VISIBLE_PROSE_BUDGET}`,
  );
});

test('no visible paragraph or caption is longer than a quick read', async () => {
  const html = await readFile(new URL('dist/index.html', root), 'utf8');
  for (const { inner } of proseBlocks(html)) {
    const words = countWords(inner);
    const start = inner.replace(/<[^>]+>/g, '').slice(0, 60);
    assert.ok(words <= PARAGRAPH_WORD_LIMIT, `${words} words: "${start}…"`);
  }
});
