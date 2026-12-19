// The block `standings`: the standings as a list, leader first, of the
// lanes the display shows (`viewRows`, lib/views/standings.ts): the place,
// the lane's colour and the driver, then the columns its settings choose.
// The list is sized to its field as every list of a block is (`list.ts`).

import type { FormDescription, FormValues } from '../form/described';
import type { MessageKey } from '../i18n';
import { isRace, type SessionKind } from '../protocol';
import { LANE_EM, LAPS_EM, PLACE_EM, TIME_EM, type ListColumn } from './list';
import { isOn, switchSetting } from './settings';

/** The columns a setting switches, in their order. */
export const standingsColumns = ['laps', 'last', 'best', 'gap'] as const;
export type StandingsColumn = (typeof standingsColumns)[number];

/** The list's own settings: a switch per column, all on. */
export const standingsSettings: FormDescription = [
  switchSetting('laps', 'blocks.standings.laps'),
  switchSetting('last', 'blocks.standings.last'),
  switchSetting('best', 'blocks.standings.best'),
  switchSetting('gap', 'blocks.standings.gap'),
];

/** The width of each column in `em` of the list's text. */
const WIDTHS: Record<StandingsColumn, number> = {
  laps: LAPS_EM,
  last: TIME_EM,
  best: TIME_EM,
  gap: 5.4,
};

/** The columns switched on, of those the run has: the gap only in a
 * race. */
export function shownColumns(options: Readonly<FormValues>, kind: SessionKind): StandingsColumn[] {
  return standingsColumns.filter(
    (column) => isOn(options, column) && (column !== 'gap' || isRace(kind)),
  );
}

/** The columns of a line of the list (`list.ts`): the place, the lane's
 * colour, the name and `columns`. */
export function listColumns(columns: readonly StandingsColumn[]): ListColumn[] {
  return [PLACE_EM, LANE_EM, 'name', ...columns.map((column) => WIDTHS[column])];
}

/** The heading of each column switched on; the gap's is the spread in a
 * consistency race. */
export function columnHeading(column: StandingsColumn, consistency: boolean): MessageKey {
  switch (column) {
    case 'laps':
      return 'view.laps_short';
    case 'last':
      return 'view.last_lap';
    case 'best':
      return 'view.best_lap';
    case 'gap':
      return consistency ? 'view.spread' : 'view.gap';
  }
}
