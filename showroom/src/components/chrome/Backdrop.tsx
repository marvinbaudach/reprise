import './backdrop.css';

/**
 * Two soft lights drift behind the page on their own clock. Nothing here
 * follows the pointer or the scroll position: the ground breathes, the
 * document stays where the reader put it.
 */
export function Backdrop() {
  return (
    <div className="backdrop-ground" aria-hidden="true">
      <span className="backdrop-ground__light backdrop-ground__light--teal" />
      <span className="backdrop-ground__light backdrop-ground__light--violet" />
    </div>
  );
}
