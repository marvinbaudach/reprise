const FLIGHT_MS = 460;
const FLIGHT_EASING = 'cubic-bezier(0.16, 1, 0.3, 1)';
// A tile at least this close to the opened picture's width has no growth left
// to show: on a phone the two are within a few per cent of each other, and the
// flight then reads as nothing at all.
const LIFT_FROM_SCALE = 0.85;
// So such a picture lifts off the page instead: it crests a little above its
// final size and settles. The crest sits late in the eased progress, which
// puts it about a quarter of the way into the flight's time.
const LIFT_CREST = 1.035;
const LIFT_CREST_AT = 0.7;

/**
 * Lets the opened picture grow out of the tile it was opened from: it starts on
 * the tile's own rectangle and travels to its place in the dialog.
 *
 * The flight is a Web Animation without a fill, so nothing keeps writing a
 * transform once it has landed — the click zoom on the frame stays alive. The
 * `data-flight` mark tells the stylesheet to drop its plain entrance and to let
 * the picture cross the viewport box while it is on its way.
 */
export function flyFromTile(picture: HTMLElement, tile: HTMLElement | null): () => void {
  if (!tile || typeof picture.animate !== 'function') return () => {};
  if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return () => {};

  picture.dataset.flight = 'flying';
  const from = tile.getBoundingClientRect();
  const to = picture.getBoundingClientRect();
  if (from.width === 0 || to.width === 0) {
    picture.dataset.flight = 'landed';
    return () => {};
  }

  const dx = from.left + from.width / 2 - (to.left + to.width / 2);
  const dy = from.top + from.height / 2 - (to.top + to.height / 2);
  const scale = from.width / to.width;
  const lifts = scale >= LIFT_FROM_SCALE && scale < LIFT_CREST;
  const flight = picture.animate(
    [
      { transform: `translate(${dx}px, ${dy}px) scale(${scale})`, opacity: 0.55 },
      { opacity: 1, offset: 0.45 },
      ...(lifts ? [{ transform: `scale(${LIFT_CREST})`, offset: LIFT_CREST_AT }] : []),
      { transform: 'none', opacity: 1 },
    ],
    { duration: FLIGHT_MS, easing: FLIGHT_EASING },
  );
  const land = () => {
    picture.dataset.flight = 'landed';
  };
  flight.addEventListener('finish', land);
  flight.addEventListener('cancel', land);
  return () => flight.cancel();
}

const RETURN_MS = 300;
const RETURN_EASING = 'cubic-bezier(0.5, 0, 0.2, 1)';

/**
 * The way back: the picture shrinks onto the tile it was opened from, and
 * `onLanded` closes the dialog once it is there. Returns false when there is
 * no flight to wait for, so the caller closes at once.
 */
export function flyToTile(
  picture: HTMLElement,
  tile: HTMLElement | null,
  onLanded: () => void,
): boolean {
  if (!tile || typeof picture.animate !== 'function') return false;
  if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return false;
  // Only a picture at rest at 1x has a rectangle worth flying from: one still
  // on its way in would jump to full size first, a zoomed one would land
  // oversized.
  if (picture.dataset.flight !== 'landed') return false;
  if (picture.querySelector('[data-zoomed="true"]')) return false;

  const from = picture.getBoundingClientRect();
  const to = tile.getBoundingClientRect();
  if (from.width === 0 || to.width === 0) return false;

  const dx = to.left + to.width / 2 - (from.left + from.width / 2);
  const dy = to.top + to.height / 2 - (from.top + from.height / 2);
  const scale = to.width / from.width;
  const flight = picture.animate(
    [{ transform: 'none' }, { transform: `translate(${dx}px, ${dy}px) scale(${scale})` }],
    { duration: RETURN_MS, easing: RETURN_EASING },
  );
  // Unfilled like the way in, so the landed picture is hidden by hand: it must
  // not show at full size for the frame before the dialog is gone.
  const land = () => {
    picture.style.visibility = 'hidden';
    onLanded();
  };
  flight.addEventListener('finish', land);
  flight.addEventListener('cancel', land);
  return true;
}
