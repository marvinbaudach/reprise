import assert from 'node:assert/strict';
import { readdir, readFile, stat } from 'node:fs/promises';
import { dirname, join, relative } from 'node:path';
import { test } from 'node:test';

const showroomRoot = new URL('..', import.meta.url).pathname;
const repoRoot = join(showroomRoot, '..');
const dist = join(showroomRoot, 'dist');
const privacyPath = join(dist, 'privacy', 'index.html');

/**
 * The privacy policy is a static page copied from `public/privacy/`, so Vite
 * never rewrites its URLs: a root-absolute one would load locally and 404 under
 * the `/reprise/` Pages base. It also has to read without JavaScript, because
 * a store reviewer opens it in whatever browser they have.
 */

test('priv-1 the policy ships with the site and reads without JavaScript', async () => {
  const html = await readFile(privacyPath, 'utf8');
  assert.doesNotMatch(html, /<script\b/i);
  assert.match(html, /<html lang="en">/);
  assert.match(html, /<meta name="viewport"/);
  assert.match(html, /<h1>Privacy policy<\/h1>/);
});

test('priv-2 every local URL on the policy resolves inside the built site', async () => {
  const html = await readFile(privacyPath, 'utf8');
  const urls = [
    ...html.matchAll(/\b(?:href|src)="([^"]+)"/g),
    ...html.matchAll(/url\("([^"]+)"\)/g),
  ]
    .map((match) => match[1])
    .filter((url) => !/^(?:https?:|mailto:|#)/.test(url));
  assert.ok(urls.length > 0, 'the page references no local asset at all');
  for (const url of urls) {
    assert.ok(!url.startsWith('/'), `${url} is root-absolute and would miss the Pages base`);
    const target = join(dirname(privacyPath), url);
    const inside = relative(dist, target);
    assert.ok(!inside.startsWith('..'), `${url} leaves the site`);
    const file = (await stat(target)).isDirectory() ? join(target, 'index.html') : target;
    await stat(file);
  }
});

test('priv-3 the footer of the main page links to the policy under the Pages base', async () => {
  const html = await readFile(join(dist, 'index.html'), 'utf8');
  const footer = html.match(/<footer[^>]+class="site-footer"[\s\S]+?<\/footer>/)?.[0];
  assert.ok(footer);
  assert.match(
    footer,
    /<a class="colophon__privacy" href="\/reprise\/privacy\/">Privacy policy<\/a>/,
  );
});

async function rustSources(dir) {
  const files = [];
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) files.push(...(await rustSources(full)));
    else if (
      entry.name.endsWith('.rs') &&
      !/tests?\.rs$|_tests?\.rs$|fixtures?\.rs$/.test(entry.name)
    ) {
      files.push(full);
    }
  }
  return files;
}

/** A source file without its unit-test module, so a fixture URL proves nothing. */
async function productionText(file) {
  const text = await readFile(file, 'utf8');
  const cut = text.indexOf('#[cfg(test)]');
  return cut === -1 ? text : text.slice(0, cut);
}

const coreSrc = join(repoRoot, 'crates', 'reprise-core', 'src');

/**
 * Hosts the production code never spells out in full, each with the reason and
 * the evidence the test still demands. Everything else must appear verbatim.
 */
const INDIRECT_HOSTS = {
  // Deezer's API returns the image URL; the code only accepts the `.dzcdn.net` suffix.
  'cdn-images.dzcdn.net': (code) => code.includes('.dzcdn.net'),
  // coverartarchive.org answers with a redirect to the Internet Archive.
  'archive.org': (code) => code.includes('coverartarchive.org'),
};

test('priv-4 every service host the policy names is requested by the shipped code', async () => {
  const html = await readFile(privacyPath, 'utf8');
  const lists = html.match(/<ul class="services">[\s\S]*?<\/ul>/g) ?? [];
  const hosts = lists.flatMap((list) =>
    [...list.matchAll(/<code>([a-z0-9.-]+\.[a-z]{2,})<\/code>/g)].map((m) => m[1]),
  );
  assert.ok(hosts.length >= 15, `expected the service hosts, found ${hosts.length}`);

  const code = (await Promise.all((await rustSources(coreSrc)).map(productionText))).join('\n');
  for (const host of hosts) {
    const proven = INDIRECT_HOSTS[host] ?? ((text) => text.includes(host));
    assert.ok(
      proven(code),
      `${host} is named on the policy but not in the shipped reprise-core code`,
    );
  }
});

test('priv-5 every https host the Android-reachable code spells out is named on the policy', async () => {
  // Deliberately limited to the files the Android app reaches and to `https://`
  // literals: a bare host string or a suffix check (see INDIRECT_HOSTS) cannot be
  // told from a comparison, so those stay on the explicit list above.
  const html = await readFile(privacyPath, 'utf8');
  const files = [
    ...(await rustSources(join(coreSrc, 'artist_portrait'))),
    ...(await rustSources(join(coreSrc, 'net'))),
    join(coreSrc, 'cover_download.rs'),
  ];
  const hosts = new Set();
  for (const file of files) {
    for (const match of (await productionText(file)).matchAll(/https:\/\/([a-z0-9.-]+)/g)) {
      hosts.add(match[1].replace(/\.$/, ''));
    }
  }
  assert.ok(hosts.size >= 5, `expected the Android hosts, found ${hosts.size}`);
  for (const host of hosts) {
    assert.ok(
      html.includes(host),
      `${host} is requested by the Android-reachable code but not named on the policy`,
    );
  }
});
