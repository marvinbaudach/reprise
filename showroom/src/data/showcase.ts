export interface ProductCapture {
  readonly id: string;
  readonly title: string;
  readonly platform: 'GNOME' | 'Android';
  readonly description: string;
  readonly alt: string;
  readonly filename: string;
  readonly width: number;
  readonly height: number;
  /**
   * The layout width this capture actually occupies, measured across five
   * viewports rather than guessed, so the browser picks a step from
   * `captureSrcSet` instead of always taking the widest file.
   */
  readonly sizes: string;
  /** Carries the live visualizer plate wherever the capture is shown. */
  readonly visualizer?: boolean;
  readonly desktopScene?: boolean;
  /** Lays a slowly drifting fog in the cover's colours around the artwork. */
  readonly coverFog?: boolean;
}

function capture(
  value: Omit<ProductCapture, 'filename'> & { readonly filename: `${string}.webp` },
): ProductCapture {
  return value;
}

/**
 * The width a feature-grid image really occupies, read from `features.css` and
 * measured at 1440 px (354 px). The section's own padding sits inside the frame,
 * so a column is narrower than the frame divided by its count: one column below
 * 40rem (about 80% of the viewport), two from 40rem (about 40%), three from 64rem
 * (about 26%), and from 84rem the frame stops growing, which fixes a column at
 * 22.5rem. The phone grid keeps its tracks at 13rem at every width.
 */
export const FEATURE_SIZES = {
  desktop: '(min-width: 84rem) 22.5rem, (min-width: 64rem) 26vw, (min-width: 40rem) 40vw, 82vw',
  phone: '13rem',
} as const;

export const HERO_CAPTURES: readonly [ProductCapture, ProductCapture] = [
  capture({
    id: 'gnome-library',
    title: 'Music library',
    platform: 'GNOME',
    description:
      'The music library with every module in the sidebar and a looping song visualization.',
    alt: 'Reprise on GNOME playing Copper Hours by Dahlia Reyes, with the full sidebar, the music library and a song visualization beside it',
    filename: 'gnome-visualizer.webp',
    width: 2560,
    height: 1440,
    sizes: '(max-width: 900px) 90vw, 43vw',
    desktopScene: true,
  }),
  capture({
    id: 'android-visualizer',
    title: 'Now Playing',
    platform: 'Android',
    description: 'Now Playing with a looping song visualization and a softly drifting color field.',
    alt: 'Reprise on Android showing the audio-reactive Now Playing scene',
    filename: 'android-visualizer.webp',
    width: 1080,
    height: 2404,
    sizes: '(max-width: 480px) 28vw, (max-width: 900px) 22vw, 11vw',
    visualizer: true,
  }),
] as const;

export const GALLERY_CAPTURES: readonly ProductCapture[] = [
  capture({
    id: 'gnome-library-list',
    title: 'Library',
    platform: 'GNOME',
    description: 'The sortable music library with playlists, smart playlists and the player bar.',
    alt: 'The Reprise Music view listing 53 tracks, with cover thumbnails and columns for title, artist, album, year, length and rating, playlists and smart playlists in the sidebar, the playing cover on the right with the queue below it, and the player bar playing Copper Hours by Dahlia Reyes',
    filename: 'gnome-library.webp',
    width: 2400,
    height: 1350,
    sizes: FEATURE_SIZES.desktop,
  }),
  capture({
    id: 'gnome-podcasts',
    title: 'Podcasts',
    platform: 'GNOME',
    description: 'Shows, episodes, progress and downloads without leaving the library shell.',
    alt: 'The Reprise Podcasts view with three shows, two of them opened to list their episodes with a download button each, the Now Playing cover and its queue on the right, and the player bar playing Copper Hours',
    filename: 'gnome-podcasts.webp',
    width: 2400,
    height: 1350,
    sizes: FEATURE_SIZES.desktop,
  }),
  capture({
    id: 'gnome-youtube',
    title: 'YouTube',
    platform: 'GNOME',
    description: 'Subscribed channels become queueable audio sources with honest source identity.',
    alt: 'The Reprise YouTube view with one channel opened to list its videos, each with a thumbnail, date, length, New badge and download button, beside the Now Playing cover and its queue, with the player bar playing Copper Hours',
    filename: 'gnome-youtube.webp',
    width: 2400,
    height: 1350,
    sizes: FEATURE_SIZES.desktop,
  }),
  capture({
    id: 'gnome-radio',
    title: 'Radio',
    platform: 'GNOME',
    description: 'Saved radio stations with genre, bitrate and country, next to the music library.',
    alt: 'The Reprise Radio view listing eight saved stations with their genre, bitrate and country, an Add station button below the list, and the Now Playing cover and queue on the right',
    filename: 'gnome-radio.webp',
    width: 2400,
    height: 1350,
    sizes: FEATURE_SIZES.desktop,
  }),
  capture({
    id: 'gnome-listening-stats',
    title: 'Listening statistics',
    platform: 'GNOME',
    description: 'Portrait-led rankings turn local listening history into a private yearly report.',
    alt: 'The Reprise My Stats page for 2026 so far, with 30 hours of listening over 589 plays and 12 artists, a ranking of five artists ordered by listening time, the most played songs below, and the Now Playing queue on the right',
    filename: 'gnome-listening-stats.webp',
    width: 2400,
    height: 1350,
    sizes: FEATURE_SIZES.desktop,
  }),
  capture({
    id: 'gnome-library-doctor',
    title: 'Library Doctor',
    platform: 'GNOME',
    description:
      'Unambiguous tag fixes are applied and undoable, and unclear spellings are left to you.',
    alt: 'The Reprise Library Doctor with 9 fixes ready across 2 albums, each year correction preselected with its MusicBrainz source and an Apply 9 fixes button, beside the Now Playing cover and its queue',
    filename: 'gnome-library-doctor.webp',
    width: 2400,
    height: 1350,
    sizes: FEATURE_SIZES.desktop,
  }),
  capture({
    id: 'gnome-device-sync',
    title: 'Device sync',
    platform: 'GNOME',
    description: 'Capacity, playlists, transfer profile and deviations live in one explicit run.',
    alt: 'The Reprise device page for a connected Pixel 11 Pro, with its storage bar, three of six playlists chosen for sync, the Opus transfer profile and a Sync now button, beside the Now Playing cover and its queue',
    filename: 'gnome-device-sync.webp',
    width: 2400,
    height: 1350,
    sizes: FEATURE_SIZES.desktop,
  }),
  capture({
    id: 'gnome-layout-controls',
    title: 'Layout controls',
    platform: 'GNOME',
    description: 'The player bar position and the window regions can be moved or hidden.',
    alt: 'The Reprise Preferences dialog on its Layout page, with a diagram of the navigation, filter bar, details and player bar regions, the player bar position choice and switches for the navigation sidebar, filter bar and details sidebar, over the dimmed music library with the Now Playing queue',
    filename: 'gnome-layout-controls.webp',
    width: 2400,
    height: 1350,
    sizes: FEATURE_SIZES.desktop,
  }),
  capture({
    id: 'android-library',
    title: 'Android library',
    platform: 'Android',
    description:
      'A native compact list, fast search and a persistent mini-player for one-handed use.',
    alt: 'The Reprise Android library with album art search favourites and bottom navigation',
    filename: 'android-library.webp',
    width: 1080,
    height: 2404,
    sizes: FEATURE_SIZES.phone,
  }),
  capture({
    id: 'android-cover',
    title: 'Artwork mode',
    platform: 'Android',
    description:
      'The scene can recede behind the cover without changing transport or seek physics.',
    alt: 'Reprise Android Now Playing with album artwork colour fog and spectral seek',
    filename: 'android-cover.webp',
    width: 1080,
    height: 2404,
    sizes: FEATURE_SIZES.phone,
    coverFog: true,
  }),
] as const;

const BASE_URL = import.meta.env?.BASE_URL ?? '/reprise/';
const CAPTURE_BASE = `${BASE_URL}media/showroom/`;

export function captureUrl(capture: ProductCapture): string {
  return `${CAPTURE_BASE}${capture.filename}`;
}

/**
 * The rendered ladders. A capture is stored once at its full size and beside it
 * at the steps below; the full size keeps the plain filename so nothing that
 * links to a capture has to know the ladder exists.
 */
export const DESKTOP_CAPTURE_WIDTHS = [800, 1200, 1600, 2400] as const;
export const PHONE_CAPTURE_WIDTHS = [360, 540, 810, 1080] as const;

/**
 * The steps below the capture's own width, then the capture itself. A capture
 * narrower than the top step is never upscaled: it
 * tops its own ladder instead.
 */
export function captureWidths(capture: ProductCapture): readonly number[] {
  const steps = capture.platform === 'Android' ? PHONE_CAPTURE_WIDTHS : DESKTOP_CAPTURE_WIDTHS;
  return [...steps.filter((step) => step < capture.width), capture.width];
}

export function captureVariantFilename(capture: ProductCapture, width: number): string {
  if (width === capture.width) return capture.filename;
  return `${capture.filename.replace(/\.webp$/, '')}-${width}.webp`;
}

/** Every step of the ladder, widest last, as an `srcset` value. */
export function captureSrcSet(capture: ProductCapture): string {
  return captureWidths(capture)
    .map((width) => `${CAPTURE_BASE}${captureVariantFilename(capture, width)} ${width}w`)
    .join(', ');
}

/**
 * The lightbox fills the viewport and can zoom past it, so it always wants the
 * widest step the ladder has.
 */
export const LIGHTBOX_SIZES = '92vw';
