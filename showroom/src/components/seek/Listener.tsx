import { type RefObject, useEffect, useRef, useState } from 'react';
import { requestSeekFrame } from '../../lib/seekRenderer';
import { createListenerPainter, type ListenerPainter, loadListenerSheets } from './listenerPainter';
import './listener.css';

/** The sheets are fetched when the figure is about a screen away, never with the page. */
const LOAD_MARGIN = '600px 0px';

interface ListenerProps {
  /** Filled once the pictures are in; the bar's own frame calls it with every sample. */
  readonly painter: RefObject<ListenerPainter | null>;
}

/**
 * A rendered figure listening to the measured track. It is decoration beside a
 * control that already says everything in words, so it stays out of the
 * accessibility tree; until the sheets arrive, or if they never do, the still
 * picture stands in its place.
 */
export function Listener({ painter }: ListenerProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [live, setLive] = useState(false);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || typeof IntersectionObserver === 'undefined') return undefined;
    let current = true;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((entry) => entry.isIntersecting)) return;
        observer.disconnect();
        loadListenerSheets().then(
          (sheets) => {
            if (!current) return;
            const paint = createListenerPainter(canvas, sheets);
            if (!paint) return;
            // The bar calls only while it is on screen itself, which can be well after the
            // figure: the still picture gives way with the first pose, not with the files.
            painter.current = (sample, timestamp, still) => {
              paint(sample, timestamp, still);
              setLive(true);
            };
            requestSeekFrame();
          },
          () => undefined,
        );
      },
      { rootMargin: LOAD_MARGIN },
    );
    observer.observe(canvas);
    return () => {
      current = false;
      painter.current = null;
      observer.disconnect();
    };
  }, [painter]);

  return (
    <div className="listener" data-live={live} aria-hidden="true" data-showcase="listener">
      <img
        src={`${import.meta.env.BASE_URL}media/listener/listener-still.webp`}
        alt=""
        width="640"
        height="640"
        loading="lazy"
        decoding="async"
      />
      <canvas ref={canvasRef} width="640" height="640" />
    </div>
  );
}
