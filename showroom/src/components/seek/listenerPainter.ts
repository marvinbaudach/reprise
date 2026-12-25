import { followLevel, NOD_REST, NOD_STEPS, nodStep } from '../../lib/listenerNod';
import type { SeekSample } from '../../lib/seekRenderer';

/** Both sheets hold the nod steps in rows of four (scripts/showroom-listener/pack.py). */
const ACROSS = 4;
const REST_LIGHT = 0.35;

export interface ListenerSheets {
  readonly figure: HTMLImageElement;
  readonly light: HTMLImageElement;
}

export type ListenerPainter = (sample: SeekSample, timestamp: number, still: boolean) => void;

async function loadSheet(name: string): Promise<HTMLImageElement> {
  const image = new Image();
  image.src = `${import.meta.env.BASE_URL}media/listener/${name}`;
  await image.decode();
  return image;
}

export async function loadListenerSheets(): Promise<ListenerSheets> {
  const [figure, light] = await Promise.all([
    loadSheet('listener.webp'),
    loadSheet('listener-light.webp'),
  ]);
  return { figure, light };
}

/** Neighbouring steps are little more than a degree apart, so blending two reads as one pose. */
function drawPose(context: CanvasRenderingContext2D, sheet: HTMLImageElement, pose: number): void {
  const side = context.canvas.width;
  const cell = sheet.naturalWidth / ACROSS;
  const low = Math.min(NOD_STEPS - 1, Math.floor(pose));
  const drawStep = (step: number, alpha: number) => {
    context.globalAlpha = alpha;
    const x = (step % ACROSS) * cell;
    const y = Math.floor(step / ACROSS) * cell;
    context.drawImage(sheet, x, y, cell, cell, 0, 0, side, side);
  };
  drawStep(low, 1);
  if (low + 1 < NOD_STEPS && pose > low) drawStep(low + 1, pose - low);
  context.globalAlpha = 1;
}

export function createListenerPainter(
  canvas: HTMLCanvasElement,
  { figure, light }: ListenerSheets,
): ListenerPainter | null {
  const context = canvas.getContext('2d');
  const tint = document.createElement('canvas').getContext('2d');
  if (!context || !tint) return null;
  tint.canvas.width = light.naturalWidth / ACROSS;
  tint.canvas.height = tint.canvas.width;
  let energy = 0;
  let last = 0;

  return ({ colour, level }, timestamp, still) => {
    energy = still ? level : followLevel(energy, level, timestamp - last);
    last = timestamp;
    const pose = still ? NOD_REST : nodStep(timestamp, energy);

    context.clearRect(0, 0, canvas.width, canvas.height);
    drawPose(context, figure, pose);

    // The light sheet is only opacity; it takes the colour the bar has here.
    const side = tint.canvas.width;
    tint.clearRect(0, 0, side, side);
    drawPose(tint, light, pose);
    tint.globalCompositeOperation = 'source-in';
    tint.fillStyle = `rgb(${colour.map((channel) => Math.round(channel * 255)).join(' ')})`;
    tint.fillRect(0, 0, side, side);
    tint.globalCompositeOperation = 'source-over';

    context.globalCompositeOperation = 'lighter';
    context.globalAlpha = REST_LIGHT + (1 - REST_LIGHT) * energy;
    context.drawImage(tint.canvas, 0, 0, canvas.width, canvas.height);
    context.globalCompositeOperation = 'source-over';
    context.globalAlpha = 1;
  };
}
