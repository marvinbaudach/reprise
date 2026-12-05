import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import { defineConfig, type Plugin } from 'vite';

const GATE_SCRIPT = fileURLToPath(new URL('../scripts/check-merge-readiness.sh', import.meta.url));

const MERGE_GATES = 'virtual:merge-gates';

/**
 * The gate names, in script order. One `gate <quoted name>` call is one check; the
 * preparation steps above them are preconditions and carry no `gate` call, which
 * is what keeps this count honest.
 */
export function parseGateNames(text: string, source: string): readonly string[] {
  const invocationLines = text.split(/\r?\n/).filter((line) => {
    const trimmed = line.trimStart();
    return !trimmed.startsWith('#') && /^gate[\t ]+/.test(trimmed);
  });
  const names: string[] = [];
  for (const match of text.matchAll(/^\s*gate\s+(["'])([^"']+)\1(?:\s|$)/gm)) {
    const name = match[2];
    if (name !== undefined) names.push(name);
  }
  if (names.length !== invocationLines.length) {
    throw new Error(
      `parsed ${names.length} of ${invocationLines.length} gate invocations from ${source} — a call no longer has a static quoted name`,
    );
  }
  // An empty derivation is the one failure that would look like success: the
  // number 0, silently agreeing with itself.
  if (names.length === 0) {
    throw new Error(`derived no gate names from ${source} — the expression or the script moved`);
  }
  const duplicates = names.filter((name, index) => names.indexOf(name) !== index);
  if (duplicates.length > 0) {
    throw new Error(
      `duplicate merge gate names in ${source}: ${[...new Set(duplicates)].join(', ')}`,
    );
  }
  return names;
}

function readGates(): readonly string[] {
  return parseGateNames(readFileSync(GATE_SCRIPT, 'utf8'), GATE_SCRIPT);
}

/**
 * The one fact the page derives from the repository at build time: how many
 * checks the merge gate runs. It is read out of the gate script rather than
 * typed next to the words, so changing the script changes the page, or turns a
 * test red, which is the point.
 */
function derivedFacts(): Plugin {
  const gates = readGates();
  const resolved = `\0${MERGE_GATES}`;

  return {
    name: 'reprise-derived-facts',
    resolveId(id) {
      return id === MERGE_GATES ? resolved : null;
    },
    load(id) {
      return id === resolved ? `export const GATES = ${JSON.stringify(gates)};\n` : null;
    },
    configureServer(server) {
      // The script does not live under the Vite root, so the dev server would
      // not watch it on its own.
      server.watcher.add(GATE_SCRIPT);
    },
  };
}

// Pages serves the site from https://marvinbaudach.github.io/reprise/, so every
// asset URL needs that prefix. Getting this wrong produces a page that loads
// locally and 404s in production — the one failure mode a preview never shows.
export default defineConfig({
  base: '/reprise/',
  plugins: [react(), derivedFacts()],
  build: {
    target: 'es2022',
    // Vite 8 minifies CSS with Lightning CSS against a widely-available baseline,
    // and that baseline still predates `oklch()`: every colour then ships twice,
    // once as a hex approximation and once as `lab()`. The whole palette is
    // authored in oklch, so the site would go out in a downlevelled colour space
    // it never asked for — and the built stylesheet, which the display rules are
    // asserted against, would stop showing the colours the design speaks in.
    // These four are the floor for `oklch()` support; below it there is no site
    // to look at anyway.
    cssTarget: ['chrome120', 'edge120', 'firefox120', 'safari17'],
    cssCodeSplit: false,
    assetsInlineLimit: 2048,
  },
});
