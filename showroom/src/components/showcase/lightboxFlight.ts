const FLIGHT_MS = 460;
const FLIGHT_EASING = 'cubic-bezier(0.16, 1, 0.3, 1)';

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
  const flight = picture.animate(
    [
      { transform: `translate(${dx}px, ${dy}px) scale(${scale})`, opacity: 0.55 },
      { opacity: 1, offset: 0.45 },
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
