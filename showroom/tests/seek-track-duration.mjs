import { readFile } from 'node:fs/promises';
import { join } from 'node:path';

import { parseSeekTrack } from '../src/lib/seekTrack.ts';

const showroomRoot = new URL('..', import.meta.url).pathname;

/** The length of the measured track the seek bars are drawn from, read from the shipped file. */
export async function measuredDuration() {
  const binary = await readFile(join(showroomRoot, 'public/media/showroom/seek-track.bin'));
  return parseSeekTrack(
    binary.buffer.slice(binary.byteOffset, binary.byteOffset + binary.byteLength),
  ).durationMs;
}
