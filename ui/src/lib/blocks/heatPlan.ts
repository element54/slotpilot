// The block `heat-plan`: the heats of a race in heats or the groups or
// drivers of a qualifying by turns (`heatsOf`), a line each, as
// race control's heat plan has them (HeatPlan.svelte, lib/meeting.ts): the
// heat's title, where it stands (driven, under way, next) and its drivers
// on their lanes. The heats driven may be left out.

import type { FormDescription, FormValues } from '../form/described';
import type { MessageKey, Params } from '../i18n';
import { entrantName, entrantOf, heatStatus, heatTitle, type HeatsPlan } from '../meeting';
import type { RaceStatus } from '../protocol';
import { isOn, switchSetting } from './settings';

/** Its own settings: the heats driven. */
export const heatPlanSettings: FormDescription = [
  switchSetting('driven', 'blocks.heat_plan.driven'),
];

/** A heat as the block shows it. */
export interface HeatLine {
  index: number;
  title: { key: MessageKey; params: Params };
  status: ReturnType<typeof heatStatus>;
  seats: { lane: number; name: string }[];
}

/** The heats of `meeting` while the race is in `state`, those driven only
 * if wished; none where nobody takes turns. */
export function plannedHeats(
  meeting: HeatsPlan | null,
  state: RaceStatus,
  options: Readonly<FormValues>,
): HeatLine[] {
  if (meeting === null) return [];
  const driven = isOn(options, 'driven');
  return meeting.heats.flatMap((heat, index) => {
    const status = heatStatus(meeting, index, state);
    if (status === 'driven' && !driven) return [];
    return [
      {
        index,
        title: heatTitle(meeting.heats, index),
        status,
        seats: heat.seats.map((seat) => {
          const entrant = entrantOf(meeting, seat.driver);
          return { lane: seat.lane, name: entrant ? entrantName(entrant) : '–' };
        }),
      },
    ];
  });
}

/** The most seats a heat of `heats` has, at least one. */
export function seatColumns(heats: readonly HeatLine[]): number {
  return Math.max(1, ...heats.map((heat) => heat.seats.length));
}
