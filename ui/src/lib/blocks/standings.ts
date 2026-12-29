// The block `standings`: the standings as a list, leader first, of the
// lanes the display shows (`viewRows`, lib/views/standings.ts): the place,
// the lane's colour and the driver, then the columns its settings choose.
// The list is sized to its field as every list of a block is (`list.ts`),
// and grows with it: with few drivers its text is larger and its lines
// higher. A narrow field leaves out the columns that give way first, so
// that the text can be larger (`fittingColumns`), and a tall, narrow one
// puts the numbers below the name, two rows a line, where that makes the
// text clearly larger (`fittingStandings`).

import type { FormDescription, FormValues } from '../form/described';
import type { MessageKey } from '../i18n';
import { isRace, type SessionKind } from '../protocol';
import type { ViewArea } from '../views/viewApi';
import {
  fittingChoice,
  fittingRows,
  LANE_EM,
  LAPS_EM,
  listText,
  NAME_EM,
  PLACE_EM,
  spanningName,
  TIME_EM,
  type ListColumn,
} from './list';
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

/** The width of each column in `em` of the list's text; the gap's fits
 * "+12 Runden". */
const WIDTHS: Record<StandingsColumn, number> = {
  laps: LAPS_EM,
  last: TIME_EM,
  best: TIME_EM,
  gap: 6,
};
/** The width of the laps with a metre lap of `digits` digits: up to four
 * digits, the comma and the marks, such as "1234,047". */
const metreLapsEm = (digits: number) => 3.2 + 0.6 * digits;

/** The columns switched on, of those the run has: the gap only in a
 * race. */
export function shownColumns(options: Readonly<FormValues>, kind: SessionKind): StandingsColumn[] {
  return standingsColumns.filter(
    (column) => isOn(options, column) && (column !== 'gap' || isRace(kind)),
  );
}

/** The columns of a line of the list (`list.ts`): the place, the lane's
 * colour, the name and `columns`, the laps wider if a line has a metre
 * lap. */
export function listColumns(columns: readonly StandingsColumn[], metreDigits = 0): ListColumn[] {
  return [
    PLACE_EM,
    LANE_EM,
    'name',
    ...columns.map((column) =>
      column === 'laps' && metreDigits > 0 ? metreLapsEm(metreDigits) : WIDTHS[column],
    ),
  ];
}

/** The columns that give way in a narrow field, first to last: the last
 * lap, then in a race the best lap (the gap and the laps tell the race),
 * else the laps (the best lap ranks practice and qualifying). */
function givingWay(kind: SessionKind): StandingsColumn[] {
  return isRace(kind) ? ['last', 'best'] : ['last', 'laps'];
}

/** The least width of the name in `em`: in two rows a line, what the
 * numbers below it leave (`spanningName`). */
export function standingsName(
  columns: readonly StandingsColumn[],
  metreDigits: number,
  rows: number,
): number {
  if (rows === 1 || columns.length === 0) return NAME_EM;
  return spanningName(listColumns(columns, metreDigits));
}

/** How large the text of the list is with `columns` and `rows` rows a
 * line, in CSS pixels. */
function standingsText(
  columns: readonly StandingsColumn[],
  rows: number,
  lines: number,
  metreDigits: number,
  area: ViewArea,
  unit: number,
): number {
  return listText(listColumns(columns, metreDigits), lines, area, unit, {
    name: standingsName(columns, metreDigits, rows),
    rows,
  });
}

/** Which of the columns `shown` a list of `lines` lines with `rows` rows a
 * line shows in a field of `area` (CSS pixels) with `unit` CSS pixels a
 * design pixel: all where its text is large enough, else without those
 * that give way first (`givingWay`), as few left out as keep the text
 * nearly as large as it gets (`fittingChoice`). `metreDigits`: a line has a
 * metre lap. */
export function fittingColumns(
  shown: readonly StandingsColumn[],
  kind: SessionKind,
  lines: number,
  metreDigits: number,
  area: ViewArea,
  unit: number,
  rows = 1,
): StandingsColumn[] {
  const choices = [[...shown]];
  for (const column of givingWay(kind)) {
    const last = choices[choices.length - 1];
    if (last.includes(column)) choices.push(last.filter((each) => each !== column));
  }
  return fittingChoice(
    choices,
    (columns) => standingsText(columns, rows, lines, metreDigits, area, unit),
    unit,
  );
}

/** How the list shows in its field: the columns that fit (`fittingColumns`)
 * and one row a line, or two, the name above the numbers, where that makes
 * the text clearly larger (`fittingRows`); one row without columns. */
export function fittingStandings(
  shown: readonly StandingsColumn[],
  kind: SessionKind,
  lines: number,
  metreDigits: number,
  area: ViewArea,
  unit: number,
): { columns: StandingsColumn[]; rows: number } {
  if (shown.length === 0) return { columns: [], rows: 1 };
  const { choice: columns, rows } = fittingRows((rows) => {
    const columns = fittingColumns(shown, kind, lines, metreDigits, area, unit, rows);
    return { choice: columns, text: standingsText(columns, rows, lines, metreDigits, area, unit) };
  }, unit);
  return { columns, rows };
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
