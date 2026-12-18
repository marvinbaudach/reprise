import { useEffect } from 'react';
import { drawSeekTracks, SEEK_FRAME_EVENT } from '../lib/seekRenderer';

const HEADER_SCROLL_PX = 60;
const NAV_ACTIVE_FRACTION = 0.4;

/** Reading updates navigation only. Content never waits for a scroll animation. */
export function usePageChoreography(still: boolean): void {
  useEffect(() => {
    const root = document.getElementById('showroom-root');
    if (!root) return undefined;
    const progress = document.getElementById('scroll-progress');
    const header = document.getElementById('site-header');
    const links = Array.from(root.querySelectorAll<HTMLAnchorElement>('[data-navlink]')).map(
      (link) => ({ link, target: document.getElementById(link.hash.slice(1)) }),
    );
    let frame: number | null = null;
    let disposed = false;
    // Whether the frame about to run also has to rescan the navigation. The seek
    // bars ask for frames of their own all the time while one is on screen; only
    // scrolling, resizing and layout growth move what the navigation reads.
    let navigationStale = false;
    const scanNavigation = () => {
      const top = window.scrollY;
      const max = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
      if (progress) progress.style.width = `${Math.min(100, (top / max) * 100)}%`;
      if (header) header.dataset.lifted = String(top > HEADER_SCROLL_PX);
      // The navigation need not list the sections in page order, so the current
      // one is the section whose top passed the line last, not the last link.
      let active: HTMLAnchorElement | null = null;
      let activeTop = Number.NEGATIVE_INFINITY;
      for (const { link, target } of links) {
        if (!target) continue;
        const targetTop = target.getBoundingClientRect().top;
        if (targetTop <= window.innerHeight * NAV_ACTIVE_FRACTION && targetTop > activeTop) {
          active = link;
          activeTop = targetTop;
        }
      }
      for (const { link } of links) {
        link.dataset.current = String(link === active);
        if (link === active) link.setAttribute('aria-current', 'location');
        else link.removeAttribute('aria-current');
      }
    };
    const tick = (timestamp: number) => {
      frame = null;
      if (navigationStale) {
        navigationStale = false;
        scanNavigation();
      }
      if (drawSeekTracks(timestamp, still)) scheduleFrame();
    };
    const scheduleFrame = () => {
      if (!disposed && frame === null) frame = requestAnimationFrame(tick);
    };
    const scheduleScan = () => {
      navigationStale = true;
      scheduleFrame();
    };
    window.addEventListener('scroll', scheduleScan, { passive: true });
    window.addEventListener('resize', scheduleScan, { passive: true });
    window.addEventListener(SEEK_FRAME_EVENT, scheduleFrame);
    const growth = new ResizeObserver(scheduleScan);
    growth.observe(root);
    document.fonts?.ready.then(scheduleScan).catch(() => undefined);
    scheduleScan();
    return () => {
      disposed = true;
      window.removeEventListener('scroll', scheduleScan);
      window.removeEventListener('resize', scheduleScan);
      window.removeEventListener(SEEK_FRAME_EVENT, scheduleFrame);
      growth.disconnect();
      if (frame !== null) cancelAnimationFrame(frame);
    };
  }, [still]);
}
