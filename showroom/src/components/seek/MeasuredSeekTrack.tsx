import { useCallback, useEffect, useRef, useState } from 'react';
import {
  createSeekRenderer,
  registerSeekRenderer,
  requestSeekFrame,
  type SeekSample,
} from '../../lib/seekRenderer';
import { formatSeekTime, loadSeekTrack, type MeasuredSeekTrack } from '../../lib/seekTrack';
import { Listener } from './Listener';
import './measured-seek-track.css';

export interface ReadyTrack {
  readonly status: 'ready';
  readonly track: MeasuredSeekTrack;
}

export interface PendingTrack {
  readonly status: 'loading' | 'failed';
}

export type TrackState = ReadyTrack | PendingTrack;

interface SeekCanvasProps {
  readonly hero?: boolean;
  /** Names the control for anyone who cannot see the bar it draws. */
  readonly label: string;
  readonly onSample: (sample: SeekSample) => void;
  /** How long the playhead takes across the bar; the track's length when absent. */
  readonly passMs?: number;
  readonly reducedMotion: boolean;
  /** Where the playhead rests when motion is off and nobody has moved it. */
  readonly restAt?: number;
  readonly state: TrackState;
}

export function useMeasuredSeekTrack(): TrackState {
  const [state, setState] = useState<TrackState>({ status: 'loading' });
  useEffect(() => {
    let current = true;
    loadSeekTrack().then(
      (track) => {
        if (current) setState({ status: 'ready', track });
      },
      () => {
        if (current) setState({ status: 'failed' });
      },
    );
    return () => {
      current = false;
    };
  }, []);
  return state;
}

/** Arrow keys move by five seconds, Page keys by half a minute. */
const SEEK_STEP_MS = 5_000;
const SEEK_PAGE_MS = 30_000;
/** How often a bar the clock runs ahead of real time refreshes its slider value. */
const ARIA_REFRESH_MS = 5_000;

function SeekCanvas({
  hero = false,
  label,
  onSample,
  passMs,
  reducedMotion,
  restAt,
  state,
}: SeekCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const frameRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const frame = frameRef.current;
    if (!canvas || !frame || state.status !== 'ready') return undefined;
    const durationMs = state.track.durationMs;
    let visible = typeof IntersectionObserver === 'undefined';
    let announced = -1;

    // The readout follows the pointer on the wide bar, so what the slider
    // reports is the playhead itself, never the value under the cursor. Only
    // whole seconds are written back: assistive technology is read to a person,
    // and sixty announcements a second is noise, not information.
    //
    // A bar paced faster than the music (the section's) crosses about seven
    // seconds of track in every real second, which would still be a stream for
    // someone focused on it. While the clock alone moves that playhead the
    // slider is therefore only refreshed every few seconds and not at all while
    // focused; a person moving it, or arriving on it, always hears the position.
    const paced = passMs !== undefined && passMs < durationMs;
    let dragging = false;
    let lastWritten = Number.NEGATIVE_INFINITY;
    const announce = () => {
      const seconds = Math.round(renderer.position() * (durationMs / 1_000));
      lastWritten = performance.now();
      if (seconds === announced) return;
      announced = seconds;
      frame.setAttribute('aria-valuenow', String(seconds));
      frame.setAttribute(
        'aria-valuetext',
        `${formatSeekTime(seconds * 1_000)} of ${formatSeekTime(durationMs)}`,
      );
    };
    const publish = (sample: SeekSample) => {
      const clockOnly = paced && !dragging;
      if (
        !clockOnly ||
        (document.activeElement !== frame && performance.now() - lastWritten >= ARIA_REFRESH_MS)
      ) {
        announce();
      }
      onSample(sample);
    };

    const renderer = createSeekRenderer({
      canvas,
      track: state.track,
      hero,
      passMs,
      restAt,
      onSample: publish,
    });

    const drawNow = () => {
      renderer.draw(performance.now(), reducedMotion);
      // Without motion no frame follows by itself, and the listener takes its colour from the bar.
      if (reducedMotion) requestSeekFrame();
    };

    const drawPointer = (event: PointerEvent) => {
      if (hero) return;
      renderer.setHover(renderer.positionAt(event.clientX));
      drawNow();
    };
    const clearPointer = () => {
      if (hero) return;
      renderer.setHover(null);
      drawNow();
    };

    const seekFromPointer = (event: PointerEvent) => {
      renderer.scrubTo(renderer.positionAt(event.clientX));
      announce();
      requestSeekFrame();
      drawNow();
    };
    const startDrag = (event: PointerEvent) => {
      if (event.button > 0) return;
      // Without this the browser starts a text selection or an image drag as
      // soon as the pointer moves, and the scrub turns into a drag of the page.
      event.preventDefault();
      frame.focus({ preventScroll: true });
      dragging = true;
      frame.dataset.dragging = 'true';
      frame.setPointerCapture(event.pointerId);
      seekFromPointer(event);
    };
    const moveDrag = (event: PointerEvent) => {
      if (dragging) seekFromPointer(event);
    };
    // A drag ends three ways. Letting go commits the position. A cancel, which a
    // touch screen sends when a vertical swipe turns out to be scrolling the page,
    // puts the playhead back: the finger was passing over the bar, not seeking.
    // Losing the capture without either leaves nothing to hold the drag, so it
    // ends like a release.
    const finishDrag = (event: PointerEvent, commit: boolean) => {
      if (!dragging) return;
      dragging = false;
      delete frame.dataset.dragging;
      if (frame.hasPointerCapture(event.pointerId)) frame.releasePointerCapture(event.pointerId);
      if (commit) renderer.releaseScrub();
      else renderer.cancelScrub();
      requestSeekFrame();
      drawNow();
      announce();
    };
    const endDrag = (event: PointerEvent) => finishDrag(event, true);
    const cancelDrag = (event: PointerEvent) => finishDrag(event, false);

    const KEY_MOVES: Record<string, number> = {
      ArrowLeft: -SEEK_STEP_MS,
      ArrowDown: -SEEK_STEP_MS,
      ArrowRight: SEEK_STEP_MS,
      ArrowUp: SEEK_STEP_MS,
      PageDown: -SEEK_PAGE_MS,
      PageUp: SEEK_PAGE_MS,
    };
    const onKeyDown = (event: KeyboardEvent) => {
      const move = KEY_MOVES[event.key];
      const target =
        event.key === 'Home'
          ? 0
          : event.key === 'End'
            ? 1
            : move === undefined
              ? null
              : renderer.position() + move / durationMs;
      if (target === null) return;
      event.preventDefault();
      renderer.scrubTo(target);
      renderer.releaseScrub();
      announce();
      requestSeekFrame();
      drawNow();
    };

    canvas.addEventListener('pointermove', drawPointer, { passive: true });
    canvas.addEventListener('pointerleave', clearPointer, { passive: true });
    frame.addEventListener('pointerdown', startDrag);
    frame.addEventListener('pointermove', moveDrag);
    frame.addEventListener('pointerup', endDrag);
    frame.addEventListener('pointercancel', cancelDrag);
    frame.addEventListener('lostpointercapture', endDrag);
    frame.addEventListener('focus', announce);
    frame.addEventListener('keydown', onKeyDown);

    const observer =
      typeof IntersectionObserver === 'undefined'
        ? null
        : new IntersectionObserver((entries) => {
            visible = entries.some((entry) => entry.isIntersecting);
            requestSeekFrame();
          });
    observer?.observe(canvas);
    // An enlarged view makes the page inert; like the phone effects, the bar
    // stops drawing behind it and picks up again when the page does.
    const root = frame.closest('#showroom-root');
    const covered =
      typeof MutationObserver === 'undefined' ? null : new MutationObserver(requestSeekFrame);
    if (root) covered?.observe(root, { attributes: true, attributeFilter: ['inert'] });
    const unregister = registerSeekRenderer({
      draw: (timestamp, still) => renderer.draw(timestamp, still),
      isVisible: () => visible && !root?.hasAttribute('inert'),
    });
    return () => {
      canvas.removeEventListener('pointermove', drawPointer);
      canvas.removeEventListener('pointerleave', clearPointer);
      frame.removeEventListener('pointerdown', startDrag);
      frame.removeEventListener('pointermove', moveDrag);
      frame.removeEventListener('pointerup', endDrag);
      frame.removeEventListener('pointercancel', cancelDrag);
      frame.removeEventListener('lostpointercapture', endDrag);
      frame.removeEventListener('focus', announce);
      frame.removeEventListener('keydown', onKeyDown);
      observer?.disconnect();
      covered?.disconnect();
      unregister();
    };
  }, [hero, onSample, passMs, reducedMotion, restAt, state]);

  if (state.status === 'failed') {
    return <p className="seek-track__unavailable">Measured track unavailable.</p>;
  }

  // The strip only becomes a control once the measured track is in hand. Until
  // then there is nothing to seek through, and a prerendered document that
  // offers a focusable slider which cannot move is worse than one that offers
  // none: it takes a tab stop and answers nothing.
  const durationS = state.status === 'ready' ? Math.round(state.track.durationMs / 1_000) : 0;
  const control =
    state.status === 'ready'
      ? ({
          role: 'slider',
          tabIndex: 0,
          'aria-label': label,
          'aria-orientation': 'horizontal',
          'aria-valuemin': 0,
          'aria-valuemax': durationS,
          'aria-valuenow': 0,
          'aria-valuetext': `0:00 of ${formatSeekTime(durationS * 1_000)}`,
        } as const)
      : {};

  return (
    <span
      ref={frameRef}
      className={`seek-track__canvas-frame${hero ? ' seek-track__canvas-frame--hero' : ''}`}
      {...control}
    >
      {/* `slider` is a leaf role: the canvas under it is never announced, and
          marking it hidden as well would only hide a focusable element. */}
      <canvas ref={canvasRef} className="seek-track__canvas" data-seek-canvas="" />
    </span>
  );
}

/** Writes only a changed string: assigning an equal one still replaces the text node. */
function writeText(element: HTMLElement | null, text: string): void {
  if (element && element.textContent !== text) element.textContent = text;
}

function remainingText(state: TrackState): string {
  return state.status === 'ready' ? `−${formatSeekTime(state.track.durationMs)}` : '−—:—';
}

export function HeroSeekTrack({ reducedMotion }: { readonly reducedMotion: boolean }) {
  const state = useMeasuredSeekTrack();
  const elapsedRef = useRef<HTMLSpanElement>(null);
  const remainingRef = useRef<HTMLSpanElement>(null);
  const updateSample = useCallback((sample: SeekSample) => {
    writeText(elapsedRef.current, formatSeekTime(sample.elapsedMs));
    writeText(remainingRef.current, `−${formatSeekTime(sample.remainingMs)}`);
  }, []);

  return (
    <div className="hero-seek" data-reveal="" data-showcase="hero-seek-track">
      <div className="hero-seek__bar">
        <img
          className="hero-seek__mark"
          src={`${import.meta.env.BASE_URL}brand/reprise-mark.svg`}
          alt=""
          width="24"
          height="24"
        />
        <span ref={elapsedRef} className="seek-track__time">
          0:00
        </span>
        <SeekCanvas
          hero
          label="Seek through the measured track"
          onSample={updateSample}
          reducedMotion={reducedMotion}
          state={state}
        />
        <span ref={remainingRef} className="seek-track__time">
          {remainingText(state)}
        </span>
      </div>
      <p className="hero-seek__caption">
        <span>The seek bar, shaped by reprise-view</span>
        <a href="#details">What the colours mean ↓</a>
      </p>
    </div>
  );
}

/**
 * The section's bar plays on its own, as if the track were running: one pass in
 * under a minute, where the measured track itself is six minutes long, so a
 * reader who looks for a moment sees the playhead cross the strip. With motion
 * off it rests well past the middle, where most bars show the spectral colour
 * they earn once played and the rest the grey the apps draw ahead of the playhead.
 */
const SECTION_PASS_MS = 50_000;
const SECTION_REST_AT = 0.68;

export function SpectralSeekTrack({ reducedMotion }: { readonly reducedMotion: boolean }) {
  const state = useMeasuredSeekTrack();
  const elapsedRef = useRef<HTMLSpanElement>(null);
  const remainingRef = useRef<HTMLSpanElement>(null);
  const colourRef = useRef<HTMLSpanElement>(null);
  const levelRef = useRef<HTMLSpanElement>(null);
  const swatchRef = useRef<HTMLSpanElement>(null);
  const swatchColour = useRef('');
  const lastSample = useRef<SeekSample | null>(null);
  const updateSample = useCallback((sample: SeekSample) => {
    lastSample.current = sample;
    writeText(elapsedRef.current, formatSeekTime(sample.elapsedMs));
    writeText(remainingRef.current, `−${formatSeekTime(sample.remainingMs)}`);
    writeText(colourRef.current, `centroid ${sample.centroid.toFixed(2)}`);
    writeText(levelRef.current, `level ${sample.level.toFixed(2)}`);
    if (swatchRef.current) {
      const [red, green, blue] = sample.colour;
      const colour = `rgb(${red * 255} ${green * 255} ${blue * 255})`;
      if (swatchColour.current !== colour) {
        swatchColour.current = colour;
        swatchRef.current.style.backgroundColor = colour;
      }
    }
  }, []);

  return (
    <figure
      className="seek-card seek-card--listener"
      data-reveal=""
      data-showcase="spectral-seek-track"
    >
      <Listener sample={lastSample} />
      <h3 className="seek-card__heading">
        Move across the measured track to read its level and its centroid.
      </h3>

      <div className="seek-card__canvas">
        <SeekCanvas
          label="Seek through the spectral track"
          onSample={updateSample}
          passMs={SECTION_PASS_MS}
          reducedMotion={reducedMotion}
          restAt={SECTION_REST_AT}
          state={state}
        />
      </div>

      <p className="seek-card__caption">
        Bar height is the level and colour the frequency, from coral for low and weighty to teal for
        high and airy.{reducedMotion ? '' : ' The listener nods harder where the track is louder.'}
      </p>

      <div className="seek-readout" aria-live="off">
        <span ref={elapsedRef}>0:00</span>
        <span className="seek-readout__measurements">
          <span>
            <span ref={swatchRef} className="seek-readout__swatch" aria-hidden="true" />
            <span ref={colourRef}>centroid 0.00</span>
          </span>
          <span ref={levelRef}>level 0.00</span>
        </span>
        <span ref={remainingRef}>{remainingText(state)}</span>
      </div>

      {/* The page's reading budget keeps depth inside a disclosure: the bar, its
          one-line caption and its readout are what a reader sees without opening. */}
      <details className="evidence-details seek-card__more">
        <summary>How the bars are shaped and coloured</summary>
        <p className="seek-card__note" data-reveal="">
          The bars are shaped by the same functions the apps use, in{' '}
          <a href="https://github.com/marvinbaudach/reprise/blob/main/crates/reprise-core/src/visuals/modes/bars.rs">
            bars.rs
          </a>
          ,{' '}
          <a href="https://github.com/marvinbaudach/reprise/blob/main/crates/reprise-view/src/waveform.rs">
            waveform.rs
          </a>{' '}
          and{' '}
          <a href="https://github.com/marvinbaudach/reprise/blob/main/crates/reprise-view/src/spectral_colour.rs">
            spectral_colour.rs
          </a>
          . Only the band values stand in for live PCM.
        </p>

        <div className="seek-legends">
          <article data-reveal="" data-seek-legend="height">
            <h4>Height shows the level</h4>
            <p>
              Every bar is the RMS of its slice, mapped through the track's own p10–p95 window and
              smoothed against flicker. A compressed master still shows verse against chorus instead
              of one loud wall.
            </p>
          </article>
          <article data-reveal="" data-seek-legend="colour">
            <h4>Colour shows the frequency</h4>
            <p>The tint is the spectral centroid: coral is low and weighty, teal high and airy.</p>
            <div className="seek-legends__axis" aria-hidden="true" />
            <div className="seek-legends__ends">
              <span>#FF6F5E · low</span>
              <span>high · #4FDBD4</span>
            </div>
          </article>
        </div>
      </details>
    </figure>
  );
}
