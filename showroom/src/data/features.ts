import { GALLERY_CAPTURES, HERO_CAPTURES, type ProductCapture } from './showcase';

/**
 * What each screenshot in the feature grid is about. The sentences state what
 * the app does, taken from the README, the module descriptions in
 * `reprise-core` and the screenshots themselves.
 */
export interface Feature {
  readonly capture: ProductCapture;
  readonly title: string;
  readonly summary: string;
}

const CAPTURES: ReadonlyMap<string, ProductCapture> = new Map(
  [...HERO_CAPTURES, ...GALLERY_CAPTURES].map((capture) => [capture.id, capture]),
);

function capture(id: string): ProductCapture {
  const found = CAPTURES.get(id);
  if (!found) throw new Error(`the feature grid names an unknown capture: ${id}`);
  return found;
}

function feature(id: string, title: string, summary: string, alt?: string): Feature {
  // The dialog shows the capture's own title and description, so both carry the
  // grid's wording instead of the older strings in `showcase.ts`. The grid's
  // title is also the tile's accessible name, which keeps it apart from the
  // hero tiles when a capture appears in both places.
  const base = capture(id);
  return {
    capture: { ...base, title, description: summary, alt: alt ?? base.alt },
    title,
    summary,
  };
}

export const DESKTOP_FEATURES: readonly Feature[] = [
  feature(
    'gnome-library-list',
    'Library',
    'Sortable columns, search, playlists and tag editing over a local database.',
  ),
  feature(
    'gnome-podcasts',
    'Podcasts',
    'Subscribe to podcast feeds, search for shows and queue episodes beside your tracks.',
  ),
  feature(
    'gnome-youtube',
    'YouTube',
    'Subscribe to YouTube channels and play their audio from the same library.',
  ),
  feature(
    'gnome-radio',
    'Radio',
    'Find stations in the open radio-browser directory or paste a stream URL, and keep them as favourites.',
  ),
  feature(
    'gnome-listening-stats',
    'Listening statistics',
    'Rankings and totals from your own play history, stored on your computer.',
  ),
  feature(
    'gnome-library-doctor',
    'Library Doctor',
    'Fixes stray spaces and casing in your tags, asks about the spellings it cannot decide, and can undo it all in one step.',
  ),
  feature(
    'gnome-device-sync',
    'Device sync',
    'Copy playlists to an Android phone over USB, with a capacity bar for Music, Other and Free space.',
  ),
  feature(
    'gnome-layout-controls',
    'Layout controls',
    'Put the player bar at the top or bottom and switch the navigation sidebar, filter bar and details sidebar on or off.',
  ),
];

export const PHONE_FEATURES: readonly Feature[] = [
  feature(
    'android-library',
    'Library',
    'A compact list with search, favourites and a mini-player that stays in view.',
  ),
  feature(
    'android-visualizer',
    'Song visualizer',
    'An audio-reactive visualizer above the track title, with the spectral seek bar and transport below.',
    'The Now Playing screen in Reprise on Android: a colourful spectrum visualizer in place of the cover, the title Harbour Clock by Pelmore & Haig, a spectral seek bar and the transport buttons',
  ),
  feature(
    'android-cover',
    'Artwork mode',
    'The scene recedes behind the album cover, and the transport and seek bar stay as they are.',
  ),
];

/** Every capture the grid opens, in the order the lightbox steps through them. */
export const FEATURE_CAPTURES: readonly ProductCapture[] = [
  ...DESKTOP_FEATURES,
  ...PHONE_FEATURES,
].map((entry) => entry.capture);
