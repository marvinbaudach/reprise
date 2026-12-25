/**
 * How the listener beside the measured track moves.
 *
 * The seek data holds a level per slice and no beat, so the tempo is a fixed
 * one and only the depth of the nod is measured: silence leaves the head at
 * rest, the loudest slice takes it all the way down.
 */
export const NOD_STEPS = 16;
export const NOD_REST = 4;
const BEAT_MS = 640;
/** How quickly the head follows a change of level, so a seek does not jerk it. */
const FOLLOW_MS = 260;

/** The picture to show, 0 to NOD_STEPS - 1, with the fraction towards the next one. */
export function nodStep(timestamp: number, energy: number): number {
  const phase = (timestamp % BEAT_MS) / BEAT_MS;
  // The exponent puts the lowest point early in the beat: down fast, up slowly.
  const depth = 0.5 - 0.5 * Math.cos(2 * Math.PI * phase ** 0.7);
  return NOD_REST + depth * Math.min(1, Math.max(0, energy)) * (NOD_STEPS - 1 - NOD_REST);
}

export function followLevel(energy: number, level: number, elapsedMs: number): number {
  return energy + (level - energy) * (1 - Math.exp(-Math.max(0, elapsedMs) / FOLLOW_MS));
}
