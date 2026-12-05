/**
 * The trailer, as the page states it. The encodes under `public/media/showreel/`
 * run 91.9 seconds (the WebM pair 91.908).
 */
export const FILM_DURATION_SECONDS = 91.9;

/**
 * The player shows whole seconds, rounded down, so the badge, the hero button
 * and the time beside the seek bar all read the same: 91.9 and 91.908 are both
 * 1:31. A duration that sat just under a whole second would flicker between two
 * labels across encodes, which is why the badge is derived from this number and
 * not typed.
 */
export function timeLabel(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
}

export const FILM_DURATION_LABEL = timeLabel(FILM_DURATION_SECONDS);

/**
 * The encode fades to black over its last 0.9 s after the end card. Resting
 * 1.2 s before the end lands on the lit card, with a margin for the encode's
 * frame timing.
 */
export const END_CARD_HOLD_SECONDS = 1.2;
