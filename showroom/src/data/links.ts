/**
 * Where the page sends a reader, and the one commit its source links pin.
 *
 * The pin has to be a commit that carries every path the page cites, and it has
 * to be reachable from the published branch: `permalinks-resolve.test.mjs` fails
 * the build on a missing path or an unreachable commit. It follows the
 * promotions rather than standing still, and is safe to move exactly while it is
 * a commit on `main`.
 */

export const REPOSITORY = 'https://github.com/marvinbaudach/reprise';

export const BASELINE_COMMIT = 'a8d91469f8';

export function permalink(path: string): string {
  return `${REPOSITORY}/blob/${BASELINE_COMMIT}/${path}`;
}

export const FLATPAKREF_URL = 'https://marvinbaudach.github.io/reprise-flatpak/reprise.flatpakref';
export const ANDROID_RELEASE_URL = `${REPOSITORY}/releases/latest`;

export const FEEDBACK_URL = `${REPOSITORY}/discussions/1348`;
export const TRANSLATE_URL = `${REPOSITORY}/blob/main/CONTRIBUTING.md#translate-reprise`;
export const BEGINNER_ISSUES_URL = `${REPOSITORY}/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22`;

export const RULEBOOK = 'docs/ux-rules.md';
export const TESTING = 'TESTING.md';
export const MEASUREMENTS = 'docs/measurements/index-rebuild.md';
