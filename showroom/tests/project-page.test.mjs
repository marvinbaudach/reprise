import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { test } from 'node:test';

const showroomRoot = new URL('..', import.meta.url).pathname;

async function prerenderedPage() {
  return readFile(join(showroomRoot, 'dist', 'index.html'), 'utf8');
}

/** The words a reader sees: the body, without scripts and styles, tags removed. */
function readableText(html) {
  const start = Math.max(0, html.indexOf('<body'));
  return html
    .slice(start)
    .replace(/<(script|style)\b[\s\S]*?<\/\1>/g, '')
    .replace(/<!-- -->/g, '')
    .replace(/<[^>]+>/g, ' ')
    .replace(/&#x27;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, '&')
    .replace(/\s+/g, ' ');
}

function section(html, id) {
  const found = html.match(new RegExp(`<section id="${id}"[\\s\\S]+?</section>`))?.[0];
  assert.ok(found, `the page has no section #${id}`);
  return found;
}

/**
 * The duration the encode itself declares, read from its `mvhd` box, so the
 * badge is checked against the file and not against a second typed number.
 */
async function encodedSeconds(name) {
  const bytes = await readFile(join(showroomRoot, 'public', 'media', 'showreel', name));
  const at = bytes.indexOf('mvhd');
  assert.ok(at > 0, `${name} carries no mvhd box`);
  const version = bytes.readUInt8(at + 4);
  assert.equal(version, 0, 'only a version 0 movie header is read here');
  const timescale = bytes.readUInt32BE(at + 16);
  const duration = bytes.readUInt32BE(at + 20);
  return duration / timescale;
}

test('show-23 the page presents the project in the order a visitor looks for things', async () => {
  const html = await prerenderedPage();

  assert.deepEqual(
    [...html.matchAll(/<section id="([^"]+)"/g)].map((match) => match[1]),
    [
      'rp-top',
      'film',
      'features',
      'details',
      'install',
      'automation',
      'contribute',
      'under-the-hood',
    ],
  );
  assert.doesNotMatch(html, /id="ch-0\d"|class="highlights|id="rhythmbox"[^>]*class="frame/);

  const header = html.match(/<header[^>]+class="site-header"[\s\S]+?<\/header>/)?.[0];
  assert.ok(header);
  const navigation = [...header.matchAll(/<a [^>]*href="([^"]+)"[^>]*>([^<]*)</g)]
    .map((match) => [match[1], match[2].replace(/<!-- -->/g, '').trim()])
    .filter(([href]) => href !== '#rp-top');
  assert.deepEqual(navigation, [
    ['#features', 'Features'],
    ['#film', 'Film'],
    ['#install', 'Install'],
    ['#automation', 'Automation'],
    ['https://github.com/marvinbaudach/reprise', 'Source ↗'],
  ]);

  const hero = section(html, 'rp-top');
  const heroText = readableText(hero);
  assert.match(heroText, /^\s*A music player for GNOME and Android\./);
  assert.match(heroText, /Your library on the desktop and in your pocket, written in Rust/);
  assert.match(heroText, /Free software · GPL-3\.0-or-later · Beta/);
  assert.match(hero, /href="#film"/);
  assert.match(hero, /href="#install"/);
  assert.match(heroText, /Install ↓/);

  const features = section(html, 'features');
  assert.match(features, /<h2[^>]*>Everything you listen to, in one place\.<\/h2>/);
  assert.match(features, />On your phone<\/h3>/);
  // Eight desktop views and three phone views, each with a title and one sentence.
  assert.equal((features.match(/<li class="feature"/g) ?? []).length, 11);
  assert.equal((features.match(/<button[^>]+data-shot=""/g) ?? []).length, 11);
  assert.equal((features.match(/class="feature__summary"/g) ?? []).length, 11);
  // The tile titles nest under their heading: h3 under the section's h2, and h4
  // under "On your phone".
  assert.equal((features.match(/<h3 class="feature__title"/g) ?? []).length, 8);
  assert.equal((features.match(/<h4 class="feature__title"/g) ?? []).length, 3);

  // The dialog renders the capture's own description, so the grid's wording has
  // to reach it and not the older strings in showcase.ts.
  const featureSource = await readFile(join(showroomRoot, 'src', 'data', 'features.ts'), 'utf8');
  assert.match(featureSource, /description: summary/);

  const details = section(html, 'details');
  assert.match(details, /<h2[^>]*>The shape of a track, at a glance\.<\/h2>/);
  assert.match(
    readableText(details),
    /The desktop follows GNOME and the phone follows Material\. Both draw the same spectral seek bar\./,
  );

  const install = section(html, 'install');
  assert.match(install, /<h2[^>]*>Get Reprise<\/h2>/);
  assert.match(
    install,
    /href="https:\/\/marvinbaudach\.github\.io\/reprise-flatpak\/reprise\.flatpakref"/,
  );
  assert.match(install, /href="https:\/\/github\.com\/marvinbaudach\/reprise\/releases\/latest"/);
  assert.match(install, /<h3[^>]*>Coming from Rhythmbox\?<\/h3>/);
  assert.match(install, /play counts and last played times/);
  assert.match(install, /first run or later from Preferences/);
  assert.match(install, /XDG music directory/);

  const contribute = section(html, 'contribute');
  assert.match(contribute, /<h2[^>]*>Reprise is in beta\. Help shape it\.<\/h2>/);
  for (const href of [
    'https://github.com/marvinbaudach/reprise/discussions/1348',
    'https://github.com/marvinbaudach/reprise/blob/main/CONTRIBUTING.md#translate-reprise',
  ]) {
    assert.match(contribute, new RegExp(`href="${href.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}"`));
  }
  assert.match(
    contribute,
    /href="https:\/\/github\.com\/marvinbaudach\/reprise\/issues\?q=[^"]*good\+first\+issue/,
  );

  const hood = readableText(section(html, 'under-the-hood'));
  assert.match(hood, /^\s*Under the hood /);
  assert.match(
    hood,
    /One Rust core runs the GNOME app, the Android app, a command-line tool and an MCP server\./,
  );
  assert.match(
    hood,
    /Reprise is built with AI assistance\. The source, the tests and the UX rulebook are public\./,
  );
  for (const label of ['Source', 'Rulebook', 'How it is tested', 'Measurements']) {
    assert.match(hood, new RegExp(label));
  }

  const footer = html.match(/<footer[^>]+class="site-footer"[\s\S]+?<\/footer>/)?.[0];
  assert.ok(footer);
  assert.match(footer, /src="\/reprise\/brand\/reprise-mark\.svg"/);
  assert.match(footer, /href="https:\/\/github\.com\/marvinbaudach\/reprise"/);
  assert.match(footer, /GPL-3\.0-or-later · beta/);
});

test('show-24 the page speaks about the project, never about its author or its process', async () => {
  const html = await prerenderedPage();
  // The footer shows the repository address as text, and its owner's account
  // name is part of that address. Everything else must be free of the name.
  const text = readableText(html).replace(/github\.com\/\s*marvinbaudach\/\s*reprise/g, '');

  assert.doesNotMatch(text, /Marvin|Baudach|one engineer|Designed and built by/i);
  // No first person, singular or plural: the page describes the app, not a speaker.
  assert.doesNotMatch(text, /\bI\b|\b(?:[Mm]e|[Mm]y|[Mm]ine|[Ww]e|[Uu]s|[Oo]ur|[Oo]urs)\b/);
  // The engineering case studies are gone from the page, not just folded.
  assert.doesNotMatch(
    text,
    /lines of code|code breakdown|quality case study|Sources and methodology|From idea to alpha|\d+ weeks|Title queries take/i,
  );
  // The author's name stays out of the head as well, apart from repository URLs.
  const head = html.slice(0, html.indexOf('<body'));
  assert.doesNotMatch(head.replace(/https?:\/\/[^\s"]+/g, ''), /Marvin|Baudach|author/i);
  assert.doesNotMatch(html, /<meta[^>]+name="author"/i);

  assert.match(head, /<title>Reprise: a music player for GNOME and Android<\/title>/);
  assert.match(head, /property="og:title" content="Reprise: a music player for GNOME and Android"/);
  const description =
    'A native music player for GNOME and Android, written in Rust: your library, lyrics, podcasts, YouTube channels, radio and phone sync. Free software, in beta.';
  assert.match(head, new RegExp(`name="description"\\s+content="${description}"`));
  // The messengers cut a preview description short, so the shared one is the brief version.
  const shareDescription =
    'Your library, podcasts, YouTube channels and radio, synced between desktop and phone. Free software, in beta.';
  assert.match(head, new RegExp(`property="og:description"\\s+content="${shareDescription}"`));
  assert.match(head, new RegExp(`name="twitter:description"\\s+content="${shareDescription}"`));
});

test("the film badge in the hero and on the poster is the encode's own whole-second length", async () => {
  const html = await prerenderedPage();
  const seconds = await encodedSeconds('showreel-720.mp4');
  const whole = Math.floor(seconds);
  const label = `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;

  // The trailer is about 91.9 seconds; the page may only say "90 seconds" in words.
  assert.ok(seconds > 91 && seconds < 92, `the encode runs ${seconds} s`);
  assert.equal(label, '1:31');
  assert.match(readableText(section(html, 'rp-top')), new RegExp(`Watch the film ${label}\\b`));
  assert.match(section(html, 'film'), /<h2 id="film-heading">Reprise in 90 seconds\.<\/h2>/);
  // The poster badge is drawn by the enhanced player, so its source is checked.
  const source = await readFile(join(showroomRoot, 'src', 'data', 'film.ts'), 'utf8');
  assert.match(source, /FILM_DURATION_SECONDS = 91\.9;/);
  assert.doesNotMatch(html, /0:58|0:57|58 seconds/);
});
