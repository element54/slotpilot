// The block `standings`: the standings as a list, leader first, of the
// lanes the display shows (`viewRows`, lib/views/standings.ts): the place,
// the lane's colour and the driver, then the columns its settings choose.
// The list is sized to its field: so many lines high and so many letters
// wide, in `em` of its text, which the component fits into the field.

import type { FormDescription, FormValues } from '../form/described';
import type { MessageKey } from '../i18n';
import { isRace, type SessionKind } from '../protocol';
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

/** The width of each column in `em` of the list's text; the name takes
 * what is left, at least `NAME`. */
const WIDTHS: Record<'place' | 'lane' | StandingsColumn, number> = {
  place: 2,
  lane: 0.35,
  laps: 2.8,
  last: 4.6,
  best: 4.6,
  gap: 5.4,
};
const NAME = 7;
/** Between the columns, and the height of a line, in `em`. */
const GAP = 0.6;
const LINE = 1.7;

/** The columns switched on, of those the run has: the gap only in a
 * race. */
export function shownColumns(options: Readonly<FormValues>, kind: SessionKind): StandingsColumn[] {
  return standingsColumns.filter(
    (column) => isOn(options, column) && (column !== 'gap' || isRace(kind)),
  );
}

/** The CSS columns of a line of the list: the place, the lane's colour,
 * the name and `columns`. */
export function columnTemplate(columns: readonly StandingsColumn[]): string {
  const fixed = (width: number) => `${width}em`;
  return [
    fixed(WIDTHS.place),
    fixed(WIDTHS.lane),
    'minmax(0, 1fr)',
    ...columns.map((column) => fixed(WIDTHS[column])),
  ].join(' ');
}

/** How large the list is in `em` of its text with `columns` and `rows`
 * lines below its heading: so many wide with the name at its least, so
 * many high. */
export function listSize(
  columns: readonly StandingsColumn[],
  rows: number,
): { width: number; height: number } {
  const widths = [WIDTHS.place, WIDTHS.lane, NAME, ...columns.map((column) => WIDTHS[column])];
  return {
    width: widths.reduce((sum, width) => sum + width, 0) + (widths.length - 1) * GAP,
    height: (Math.max(1, rows) + 1) * LINE,
  };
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
