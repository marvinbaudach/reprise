import { type RefObject, useEffect, useRef, useState } from 'react';
import { createListenerLife, directionTo, REST_POSE } from '../../lib/listenerLife';
import { followLevel, nodAngle } from '../../lib/listenerNod';
import { registerSeekRenderer, requestSeekFrame, type SeekSample } from '../../lib/seekRenderer';
import { createListenerModel, type ListenerModel, loadListenerAssets } from './listenerModel';
import './listener.css';

/** The model is fetched when the figure is about a screen away, never with the page. */
const LOAD_MARGIN = '600px 0px';
const REST_SHINE = 0.35;
/** Before the bar has drawn once: silence, in the brand's teal. */
const SILENCE: Pick<SeekSample, 'colour' | 'level'> = { colour: [0.31, 0.86, 0.83], level: 0 };
/** Where the face is in the square picture, and how big, as shares of its side. */
const FACE = { x: 0.48, y: 0.36, size: 0.34 };

interface ListenerProps {
  /** What the bar last drew. */
  readonly sample: RefObject<SeekSample | null>;
}

/** Draws the figure whenever the page draws a frame, and lets it follow the pointer. */
function bringToLife(
  canvas: HTMLCanvasElement,
  model: ListenerModel,
  sample: RefObject<SeekSample | null>,
  isVisible: () => boolean,
  onDrawn: () => void,
): () => void {
  const life = createListenerLife();
  let pointer: { x: number; y: number; movedAt: number } | null = null;
  let onFace = false;
  let energy = 0;
  let last = Number.NEGATIVE_INFINITY;

  const follow = (event: PointerEvent) => {
    pointer = { x: event.clientX, y: event.clientY, movedAt: performance.now() };
  };
  const forget = (event: PointerEvent) => {
    // A finger leaves the page with every tap; what it touched stays interesting for a while.
    if (event.pointerType !== 'touch') pointer = null;
  };
  const press = (event: PointerEvent) => {
    follow(event);
    // A new touch or click on the face counts as a new visit.
    onFace = false;
  };
  window.addEventListener('pointermove', follow, { passive: true });
  window.addEventListener('pointerdown', press, { passive: true });
  document.documentElement.addEventListener('pointerleave', forget);

  const draw = (timestamp: number, still: boolean) => {
    const { colour, level } = sample.current ?? SILENCE;
    if (still) {
      model.draw(REST_POSE, 0, colour, REST_SHINE + (1 - REST_SHINE) * level);
      onDrawn();
      return;
    }
    energy = followLevel(energy, level, timestamp - last);
    last = timestamp;
    let target = null;
    if (pointer) {
      const box = canvas.getBoundingClientRect();
      const dx = pointer.x - (box.left + box.width * FACE.x);
      const dy = pointer.y - (box.top + box.height * FACE.y);
      const size = box.width * FACE.size;
      target = directionTo(dx, dy, size);
      const near = Math.hypot(dx, dy) < size * 0.6;
      if (near && !onFace) life.wink(timestamp);
      onFace = near;
    }
    const pose = life.step(timestamp, target, pointer?.movedAt ?? 0, nodAngle(timestamp, energy));
    const breath = 0.012 * Math.sin(timestamp / 640);
    model.draw(pose, breath, colour, REST_SHINE + (1 - REST_SHINE) * energy);
    onDrawn();
  };
  const unregister = registerSeekRenderer({ draw, isVisible });

  return () => {
    unregister();
    window.removeEventListener('pointermove', follow);
    window.removeEventListener('pointerdown', press);
    document.documentElement.removeEventListener('pointerleave', forget);
  };
}

/**
 * A figure listening to the measured track. It is decoration beside a control
 * that already says everything in words, so it stays out of the accessibility
 * tree; until the model arrives, or if it never does, the still picture stands
 * in its place.
 */
export function Listener({ sample }: ListenerProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [live, setLive] = useState(false);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || typeof IntersectionObserver === 'undefined') return undefined;
    let current = true;
    let visible = false;
    let stop: (() => void) | undefined;
    // An enlarged view makes the page inert; the bar asks for a frame when that ends.
    const root = canvas.closest('#showroom-root');

    const inView = new IntersectionObserver((entries) => {
      visible = entries.at(-1)?.isIntersecting ?? false;
      if (visible) requestSeekFrame();
    });
    const nearby = new IntersectionObserver(
      (entries) => {
        if (!entries.some((entry) => entry.isIntersecting)) return;
        nearby.disconnect();
        loadListenerAssets().then(
          (assets) => {
            const model = current ? createListenerModel(canvas, assets) : null;
            if (!model) return;
            stop = bringToLife(
              canvas,
              model,
              sample,
              () => visible && !root?.hasAttribute('inert'),
              () => setLive(true),
            );
          },
          () => undefined,
        );
      },
      { rootMargin: LOAD_MARGIN },
    );
    const giveUp = () => {
      stop?.();
      setLive(false);
    };
    canvas.addEventListener('webglcontextlost', giveUp);
    inView.observe(canvas);
    nearby.observe(canvas);
    return () => {
      current = false;
      stop?.();
      canvas.removeEventListener('webglcontextlost', giveUp);
      inView.disconnect();
      nearby.disconnect();
    };
  }, [sample]);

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
