/**
 * How the listener beside the measured track nods.
 *
 * The seek data holds a level per slice and no beat, so the tempo is a fixed
 * one and only the depth of the nod is measured: silence leaves the head at
 * rest, the loudest slice takes it all the way down.
 */
export const DEEPEST_NOD = 12;
const BEAT_MS = 640;
/** How quickly the head follows a change of level, so a seek does not jerk it. */
const FOLLOW_MS = 260;
/** Longer than this between two frames means the figure was out of sight. */
const PAUSE_MS = 250;

/** How far the head is down on this beat, in degrees. */
export function nodAngle(timestamp: number, energy: number): number {
  const phase = (timestamp % BEAT_MS) / BEAT_MS;
  // The exponent puts the lowest point early in the beat: down fast, up slowly.
  const depth = 0.5 - 0.5 * Math.cos(2 * Math.PI * phase ** 0.7);
  return depth * Math.min(1, Math.max(0, energy)) * DEEPEST_NOD;
}

/** After a pause the nod starts from rest again: the beat has gone on, and the head would jump. */
export function followLevel(energy: number, level: number, elapsedMs: number): number {
  if (elapsedMs > PAUSE_MS) return 0;
  return ease(energy, level, elapsedMs, FOLLOW_MS);
}

/** Goes from one value towards another at a pace that does not depend on the frame rate. */
export function ease(from: number, to: number, elapsedMs: number, paceMs: number): number {
  return from + (to - from) * (1 - Math.exp(-Math.max(0, elapsedMs) / paceMs));
}
