import { type ReactNode, useEffect, useRef, useState } from 'react';
import type { ProductCapture } from '../../data/showcase';
import { ProductShot } from './ProductShot';
import './shot-tile.css';

interface ShotTileProps {
  readonly capture: ProductCapture;
  readonly className?: string;
  readonly eager?: boolean;
  readonly reveal?: string;
  /** Overrides the capture's own layout width, for a grid that sizes its tiles itself. */
  readonly sizes?: string;
  readonly variant: 'desktop' | 'phone';
  readonly children?: ReactNode;
  readonly onOpen: (trigger: HTMLButtonElement) => void;
}

export function ShotTile({
  capture,
  className = '',
  eager = false,
  reveal,
  sizes,
  variant,
  children,
  onOpen,
}: ShotTileProps) {
  const imageRef = useRef<HTMLImageElement>(null);
  // A tile fades its picture in when the file arrives — a reveal that belongs to
  // the tiles a reader scrolls onto. The two above the fold are loaded eagerly
  // and are the first thing painted: fading them in only delays the largest
  // paint by the length of the fade, so they start settled. Every other tile
  // starts undecided, which is also what the prerendered HTML carries: the
  // picture stays visible until script has taken over, so a reader without
  // JavaScript still sees it. Only the effect below may hide it.
  const [loading, setLoading] = useState<boolean | undefined>(eager ? false : undefined);

  useEffect(() => {
    setLoading((current) => current ?? !imageRef.current?.complete);
  }, []);

  return (
    <button
      className={`shot-tile shot-tile--${variant} ${className}`.trim()}
      type="button"
      data-shot=""
      data-reveal={reveal}
      data-loading={loading === undefined ? undefined : String(loading)}
      aria-label={`Open screenshot: ${capture.title} (${capture.platform})`}
      onClick={(event) => onOpen(event.currentTarget)}
    >
      {/*
       * The wrap holds the picture and whatever is laid over it — the hero
       * phone's visualizer canvas among them. The zoom runs on the wrap so the
       * canvas travels with the screenshot instead of standing still on top of a
       * growing image. The cue stays outside: it must not scale.
       */}
      <span className="shot-tile__picture">
        <ProductShot
          capture={capture}
          eager={eager}
          sizes={sizes}
          imageRef={imageRef}
          onLoad={() => setLoading(false)}
          onError={() => setLoading(false)}
        />
        {children}
      </span>
      <span className="shot-tile__sweep" data-sweep="" aria-hidden="true">
        <span />
      </span>
      {/* Phosphor `ArrowsOutSimple`, regular weight — see LICENSING.md. */}
      <span className="shot-tile__zoom" data-zoom="" aria-hidden="true">
        <svg viewBox="0 0 256 256" fill="currentColor" focusable="false" aria-hidden="true">
          <path d="M216,48V96a8,8,0,0,1-16,0V67.31l-50.34,50.35a8,8,0,0,1-11.32-11.32L188.69,56H160a8,8,0,0,1,0-16h48A8,8,0,0,1,216,48ZM106.34,138.34,56,188.69V160a8,8,0,0,0-16,0v48a8,8,0,0,0,8,8H96a8,8,0,0,0,0-16H67.31l50.35-50.34a8,8,0,0,0-11.32-11.32Z" />
        </svg>
      </span>
    </button>
  );
}
