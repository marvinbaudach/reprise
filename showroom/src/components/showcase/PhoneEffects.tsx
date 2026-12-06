import type { ProductCapture } from '../../data/showcase';
import { VisualizerPlate } from '../../visualizer/VisualizerPlate';
import { CoverFog } from './CoverFog';
import { PhoneAtmosphere } from './PhoneAtmosphere';

/**
 * The thin layer of life over a phone screenshot in the feature grid, chosen by
 * what the screenshot itself shows. The library capture carries none: its
 * mini-player is paused and no row is playing, so any motion there would
 * contradict the picture under it.
 */
export function PhoneEffects({ capture }: { readonly capture: ProductCapture }) {
  return (
    <>
      {capture.visualizer && (
        <>
          <PhoneAtmosphere />
          <VisualizerPlate />
        </>
      )}
      {capture.coverFog && <CoverFog />}
    </>
  );
}
