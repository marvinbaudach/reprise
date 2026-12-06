import { useEffect, useRef } from 'react';
import { observeSceneActivity } from '../../visualizer/activity';
import './cover-fog.css';

/**
 * A fog in the artwork's own colours, drifting behind the cover the way the
 * app's Now Playing scene does. It is CSS only: the script merely says when the
 * layer is in view and motion is wanted, and the stylesheet does the drifting.
 */
export function CoverFog() {
  const fogRef = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const fog = fogRef.current;
    if (!fog) return;
    return observeSceneActivity(fog, (active) => {
      fog.dataset.active = String(active);
    });
  }, []);

  return (
    <span ref={fogRef} className="cover-fog" data-active="false" aria-hidden="true">
      <span className="cover-fog__bloom cover-fog__bloom--sea" />
      <span className="cover-fog__bloom cover-fog__bloom--dawn" />
    </span>
  );
}
