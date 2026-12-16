// Logic of the series page and of what shows series elsewhere (results,
// setup, the winner screen, certificates, statistics): round names, the
// table's cells, points typed as a list. The service works the tables out.

import type {
  ResultKind,
  RoundSlot,
  Series,
  SeriesCell,
  SeriesRound,
  SeriesRow,
  SeriesTable,
} from './api';
import type { MessageKey, Params } from './i18n';

type Translate = (key: MessageKey, params?: Params) => string;

/** How the statistics name the track of results imported from another
 * installation: this prefix and the track's name there. */
export const FOREIGN_TRACK = 'foreign:';

export function isForeignTrack(id: string): boolean {
  return id.startsWith(FOREIGN_TRACK);
}

/** A round's name, else its number in the series (`index` from 0). */
export function roundLabel(round: SeriesRound, index: number, t: Translate): string {
  return round.name.trim() !== '' ? round.name : t('series.round_number', { number: index + 1 });
}

/** The first round without a race result, which results go to next. */
export function nextOpenRound(series: Series): SeriesRound | null {
  return series.rounds.find((round) => round.race === null) ?? null;
}

/** The rounds by month of their date (`YYYY-MM`), those without a date
 * last under `''`, for the calendar. */
export function roundsByMonth(
  rounds: SeriesRound[],
): { month: string; rounds: { round: SeriesRound; index: number }[] }[] {
  const months: { month: string; rounds: { round: SeriesRound; index: number }[] }[] = [];
  rounds.forEach((round, index) => {
    const month = round.date?.slice(0, 7) ?? '';
    let group = months.find((entry) => entry.month === month);
    if (group === undefined) {
      group = { month, rounds: [] };
      months.push(group);
    }
    group.rounds.push({ round, index });
  });
  return [...months.filter((m) => m.month !== ''), ...months.filter((m) => m.month === '')];
}

/** A cell of the table: its points, `–` for a round missed, `DSQ`, or
 * nothing for a round not driven yet. */
export function cellText(cell: SeriesCell): string {
  if (cell.points === null) return '';
  if (cell.missed) return '–';
  if (cell.disqualified) return 'DSQ';
  return String(cell.points);
}

/** The rows of places 1 to 3, for the certificates. */
export function seriesPodium(table: SeriesTable): SeriesRow[] {
  return table.rows.filter((row) => row.place <= 3);
}

/** At most `max` rows for the winner screen: the top ones, the rows of
 * `own` (the display's drivers) taking the place of the last. */
export function winnerRows<T extends { id: number }>(
  rows: T[],
  max: number,
  own: number[] = [],
): T[] {
  if (rows.length <= max) return rows;
  const missing = rows.slice(max).filter((row) => own.includes(row.id));
  const kept = rows.slice(0, Math.max(0, max - missing.length));
  return [...kept, ...missing].slice(0, max);
}

/** Points typed as a list (`25, 18, 15`, any of commas, semicolons and
 * spaces between); `null` for anything that is no whole number. */
export function pointsFromText(text: string): number[] | null {
  const parts = text.split(/[\s,;]+/).filter((part) => part !== '');
  if (parts.some((part) => !/^\d+$/.test(part))) return null;
  return parts.map(Number);
}

export function pointsText(points: number[]): string {
  return points.join(', ');
}

/** The open series and the closed ones apart. */
export function seriesGroups(list: Series[]): { open: Series[]; closed: Series[] } {
  return {
    open: list.filter((series) => !series.closed),
    closed: list.filter((series) => series.closed),
  };
}

/** Where a result goes in a round: a race (also the overall result of a
 * race in heats) or a qualifying; `null` for what counts for no series. */
export function slotOf(result: { kind: ResultKind; mini?: boolean }): RoundSlot | null {
  if (result.kind === 'race') return result.mini ? null : 'race';
  if (result.kind === 'meeting') return 'race';
  if (result.kind === 'qualifying') return 'qualifying';
  return null;
}
