// The block `start-lights`: the start lights of the start mode as the
// race views show them over the screen (StartLightsPanel.svelte), here in
// the block's field, and below them the start marks of the lanes the
// display shows (false start, the countdown to a lane's own green, the
// reaction; `laneStart` in lib/startLights.ts), each with its lane.

import type { FormDescription, FormValues } from '../form/described';
import type { LaneStartSource, LaneStart } from '../startLights';
import { laneStart } from '../startLights';
import { isOn, switchSetting } from './settings';

/** The block's own settings: the lights while dark, and the lanes' marks. */
export const startLightsSettings: FormDescription = [
  switchSetting('dark', 'blocks.start_lights.dark'),
  switchSetting('marks', 'blocks.start_lights.marks'),
];

/** What the block shows besides the lights' state. */
export interface StartLightsShown {
  /** The lights stay in their field while nothing is lit. */
  dark: boolean;
  /** The start marks of the lanes shown that have one, in their order;
   * none when switched off. */
  marks: { lane: number; start: LaneStart }[];
}

/** What the block shows of `source` for the lanes `lanes` with the
 * settings `options`. */
export function startLightsShown(
  source: LaneStartSource,
  lanes: readonly number[],
  options: Readonly<FormValues>,
): StartLightsShown {
  const marks = isOn(options, 'marks')
    ? lanes.flatMap((lane) => {
        const start = laneStart(source, lane);
        return start === null ? [] : [{ lane, start }];
      })
    : [];
  return { dark: isOn(options, 'dark'), marks };
}
