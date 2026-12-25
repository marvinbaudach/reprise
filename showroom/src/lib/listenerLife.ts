/**
 * What makes the listener look alive: where it looks, when it blinks, when it winks.
 *
 * Angles are degrees as seen by the visitor: yaw to the right, pitch down.
 */
import { ease } from './listenerNod.ts';

export interface Direction {
  readonly yaw: number;
  readonly pitch: number;
}

export interface ListenerPose {
  readonly head: Direction & { readonly roll: number };
  /** Where the eyes point, measured from straight ahead of the head. */
  readonly eyes: Direction;
  /** How far each eye is closed, 0 to 1: the one on the visitor's left, then the right. */
  readonly closed: readonly [number, number];
  /** 0 to 1: lifts the lower lids and the brows. */
  readonly smile: number;
}

/** Listening, eyes on the track that begins on its left. */
const TOWARDS_TRACK: Direction = { yaw: -24, pitch: 14 };
const TOWARDS_VISITOR: Direction = { yaw: 0, pitch: 3 };
const GLANCES: readonly Direction[] = [
  TOWARDS_TRACK,
  TOWARDS_VISITOR,
  { yaw: -40, pitch: 8 },
  TOWARDS_VISITOR,
  { yaw: 14, pitch: -8 },
];

export const REST_POSE: ListenerPose = {
  head: { yaw: -17, pitch: 3, roll: 0 },
  eyes: { yaw: 14, pitch: 0 },
  closed: [0, 0],
  smile: 0.3,
};

const HEAD_SHARE = 0.62;
const HEAD_PACE_MS = 300;
const EYE_PACE_MS = 45;
const HEAD_LIMIT = { left: -44, right: 26, up: -16, down: 18 };
const EYE_LIMIT = { side: 30, up: -20, down: 22 };
/** A pointer that rests is not stared at for ever. */
const ATTENTION_MS = 4_000;
const BLINK_MS = 190;
const WINK_MS = 520;
const WINK_ROLL = 7;

const between = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

/** Where a point on the page lies as seen from the face, both in CSS pixels. */
export function directionTo(dx: number, dy: number, faceSize: number): Direction {
  // The visitor sits a few faces away from the page, so nothing on it is ever fully sideways.
  const distance = faceSize * 3.2;
  const degrees = 180 / Math.PI;
  return { yaw: Math.atan2(dx, distance) * degrees, pitch: Math.atan2(dy, distance) * degrees };
}

/** Lids fall faster than they rise; a wink also stays shut for a moment. */
export function lidClosed(elapsedMs: number, durationMs: number): number {
  const t = elapsedMs / durationMs;
  if (t <= 0 || t >= 1) return 0;
  const edge = t < 0.35 ? t / 0.35 : t < 0.5 ? 1 : (1 - t) / 0.5;
  return edge * edge * (3 - 2 * edge);
}

export interface ListenerLife {
  /** `target` is where the pointer is, or null when there is none; `movedAt` is when it last moved. */
  step(timestamp: number, target: Direction | null, movedAt: number, nod: number): ListenerPose;
  wink(timestamp: number): void;
}

export function createListenerLife(random: () => number = Math.random): ListenerLife {
  let head: Direction = REST_POSE.head;
  let roll = 0;
  let eyes: Direction = REST_POSE.eyes;
  let smile = REST_POSE.smile;
  let last: number | null = null;
  let glance = 0;
  let nextGlance = 0;
  let nextBlink = 0;
  let blinkAt = Number.NEGATIVE_INFINITY;
  let winkAt = Number.NEGATIVE_INFINITY;

  return {
    wink(timestamp) {
      if (timestamp - winkAt > WINK_MS * 2) winkAt = timestamp;
    },
    step(timestamp, target, movedAt, nod) {
      if (last === null) {
        nextBlink = timestamp + 900;
        nextGlance = timestamp + 1_600;
      }
      // After a pause (out of view, hidden tab) it goes on from where it was.
      const elapsed = Math.min(100, timestamp - (last ?? timestamp));
      last = timestamp;

      const attentive = target !== null && timestamp - movedAt < ATTENTION_MS;
      if (!attentive && timestamp >= nextGlance) {
        glance = (glance + 1 + Math.floor(random() * (GLANCES.length - 1))) % GLANCES.length;
        nextGlance = timestamp + 1_400 + random() * 2_600;
        // People blink when their eyes jump.
        if (random() < 0.5) nextBlink = timestamp;
      }
      if (timestamp >= nextBlink) {
        blinkAt = timestamp;
        // Now and then a second blink follows at once.
        nextBlink = timestamp + (random() < 0.15 ? 280 : 2_200 + random() * 3_600);
      }
      const at = attentive ? target : (GLANCES[glance] ?? TOWARDS_TRACK);

      const winking = lidClosed(timestamp - winkAt, WINK_MS);
      head = {
        yaw: ease(
          head.yaw,
          between(at.yaw * HEAD_SHARE, HEAD_LIMIT.left, HEAD_LIMIT.right),
          elapsed,
          HEAD_PACE_MS,
        ),
        pitch: ease(
          head.pitch,
          between(at.pitch * HEAD_SHARE, HEAD_LIMIT.up, HEAD_LIMIT.down),
          elapsed,
          HEAD_PACE_MS,
        ),
      };
      roll = ease(roll, winking > 0 ? WINK_ROLL : head.yaw * 0.08, elapsed, 160);
      const pitch = head.pitch + nod;
      // The eyes make up for the head, the nod included: the look stays where it is.
      eyes = {
        yaw: ease(
          eyes.yaw,
          between(at.yaw - head.yaw, -EYE_LIMIT.side, EYE_LIMIT.side),
          elapsed,
          EYE_PACE_MS,
        ),
        pitch: ease(
          eyes.pitch,
          between(at.pitch - pitch, EYE_LIMIT.up, EYE_LIMIT.down),
          elapsed,
          EYE_PACE_MS,
        ),
      };
      smile = ease(smile, winking > 0 ? 1 : attentive ? 0.6 : 0.3, elapsed, 180);
      const blinking = lidClosed(timestamp - blinkAt, BLINK_MS);
      return {
        head: { ...head, pitch, roll },
        eyes,
        closed: [blinking, Math.max(blinking, winking)],
        smile,
      };
    },
  };
}
