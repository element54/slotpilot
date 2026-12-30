// Logic of the series page and of what shows series elsewhere (results,
// setup, the winner screen, certificates, statistics): round names, the
// table's cells, points typed as a list. The service works the tables out.

import type {
  Api,
  EveningTemplateSection,
  ResultKind,
  RoundSlot,
  Series,
  SeriesCell,
  SeriesInput,
  SeriesRound,
} from './api';
import type { EntrantInput } from './protocol';
import { plannedDates, type DateRow } from './raceDay';
import type { MessageKey, Params } from './i18n';

type Translate = (key: MessageKey, params?: Params) => string;

/** How the statistics name the track of results imported from another
 * installation: this prefix and its UUID, or its name there without one. */
export const FOREIGN_TRACK = 'foreign:';

export function isForeignTrack(id: string): boolean {
  return id.startsWith(FOREIGN_TRACK);
}

/** A series as its form holds it. */
interface SeriesForm {
  input: SeriesInput;
  entrants: EntrantInput[];
  plan: EveningTemplateSection[];
  /** Days to plan with a new one. */
  dates: DateRow[];
}

type SeriesApi = Pick<
  Api,
  | 'createSeries'
  | 'updateSeries'
  | 'deleteSeries'
  | 'setSeriesEntrants'
  | 'setSeriesPlan'
  | 'planEvenings'
>;

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** Saves the form of a series, `before` the one changed (`null`: a new
 * one), and answers its id. The service takes its parts one by one: a new
 * series of which one is refused goes again, so that the form can be
 * corrected and saved once more. */
export async function saveSeries(
  api: SeriesApi,
  before: Series | null,
  { input, entrants, plan, dates }: SeriesForm,
): Promise<number> {
  if (before === null) {
    const { id } = await api.createSeries(input);
    try {
      if (entrants.length > 0) await api.setSeriesEntrants(id, entrants);
      if (plan.length > 0) await api.setSeriesPlan(id, plan);
      if (dates.length > 0) await api.planEvenings(id, plannedDates(dates));
    } catch (problem) {
      await api.deleteSeries(id).catch(() => {});
      throw problem;
    }
    return id;
  }
  const { id } = before;
  // Drivers do not fit a series of teams, nor the other way round.
  const turned = input.kind !== before.kind && before.entrants.length > 0;
  if (turned) await api.setSeriesEntrants(id, []);
  try {
    await api.updateSeries(id, input);
  } catch (problem) {
    if (turned) await api.setSeriesEntrants(id, before.entrants).catch(() => {});
    throw problem;
  }
  if (turned || !same(entrants, before.entrants)) await api.setSeriesEntrants(id, entrants);
  if (!same(plan, before.plan)) await api.setSeriesPlan(id, plan);
  return id;
}

/** A round's name, else its number in the series (`index` from 0). */
export function roundLabel(round: SeriesRound, index: number, t: Translate): string {
  return round.name.trim() !== '' ? round.name : t('series.round_number', { number: index + 1 });
}

/** A cell of the table: its points, `–` for a round missed, `DSQ`, or
 * nothing for a round not driven yet. */
export function cellText(cell: SeriesCell): string {
  if (cell.points === null) return '';
  if (cell.missed) return '–';
  if (cell.disqualified) return 'DSQ';
  return String(cell.points);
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
