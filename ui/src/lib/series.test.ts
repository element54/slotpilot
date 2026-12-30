import { describe, expect, it } from 'vitest';
import type { Params } from './i18n';
import type { Series, SeriesCell, SeriesRound } from './api';
import {
  FOREIGN_TRACK,
  cellText,
  isForeignTrack,
  pointsFromText,
  pointsText,
  roundLabel,
  saveSeries,
  seriesGroups,
  slotOf,
  winnerRows,
} from './series';

const t = (key: string, params?: Params) => (params ? `${key}:${JSON.stringify(params)}` : key);

const round = (id: number, more: Partial<SeriesRound> = {}): SeriesRound => ({
  id,
  name: '',
  date: null,
  track: null,
  race: null,
  qualifying: null,
  evening: null,
  cancelled: false,
  ...more,
});

const series = (id: number, more: Partial<Series> = {}): Series => ({
  id,
  name: `S${id}`,
  kind: 'drivers',
  scheme: { points: [10, 8, 6] },
  drop_results: 0,
  tie_break: 'places',
  closed: false,
  rounds: [],
  entrants: [],
  plan: [],
  ...more,
});

const cell = (more: Partial<SeriesCell>): SeriesCell => ({
  points: 0,
  bonus: 0,
  place: null,
  missed: false,
  disqualified: false,
  dropped: false,
  ...more,
});

describe('rounds', () => {
  it('are named, else numbered', () => {
    expect(roundLabel(round(1, { name: 'Opening' }), 0, t)).toBe('Opening');
    expect(roundLabel(round(1), 2, t)).toBe('series.round_number:{"number":3}');
  });
});

describe('the table', () => {
  it('writes a cell as points, missed, disqualified or open', () => {
    expect(cellText(cell({ points: 25 }))).toBe('25');
    expect(cellText(cell({ points: 0, missed: true }))).toBe('–');
    expect(cellText(cell({ points: 0, disqualified: true }))).toBe('DSQ');
    expect(cellText(cell({ points: null }))).toBe('');
  });

  it('shows the winner screen the rows around the display', () => {
    const rows = Array.from({ length: 12 }, (_, index) => ({
      place: index + 1,
      id: index + 1,
      name: `D${index + 1}`,
      short_name: 'D',
      points: 100 - index,
      gained: index,
    }));
    expect(winnerRows(rows, 8).map((row) => row.id)).toEqual([1, 2, 3, 4, 5, 6, 7, 8]);
    expect(winnerRows(rows, 8, [11]).map((row) => row.id)).toEqual([1, 2, 3, 4, 5, 6, 7, 11]);
  });
});

describe('points schemes', () => {
  it('read points typed as a list', () => {
    expect(pointsFromText('25, 18 15;12')).toEqual([25, 18, 15, 12]);
    expect(pointsFromText('')).toEqual([]);
    expect(pointsFromText('10, x')).toBeNull();
    expect(pointsFromText('1.5')).toBeNull();
    expect(pointsText([25, 18])).toBe('25, 18');
  });
});

describe('series lists', () => {
  it('put the closed ones apart', () => {
    const groups = seriesGroups([series(1), series(2, { closed: true }), series(3)]);
    expect(groups.open.map((s) => s.id)).toEqual([1, 3]);
    expect(groups.closed.map((s) => s.id)).toEqual([2]);
  });
});

describe('results', () => {
  it('count as a race or a qualifying of a round, or not at all', () => {
    expect(slotOf({ kind: 'race', mini: false })).toBe('race');
    expect(slotOf({ kind: 'race', mini: true })).toBeNull();
    expect(slotOf({ kind: 'meeting', mini: false })).toBe('race');
    expect(slotOf({ kind: 'qualifying', mini: false })).toBe('qualifying');
    expect(slotOf({ kind: 'heat', mini: false })).toBeNull();
    expect(slotOf({ kind: 'practice', mini: false })).toBeNull();
  });

  it('of other installations have their track apart in the statistics', () => {
    expect(isForeignTrack(`${FOREIGN_TRACK}Club`)).toBe(true);
    expect(isForeignTrack('home')).toBe(false);
  });
});

describe('saving the form of a series', () => {
  const input = { name: 'Cup', kind: 'drivers' as const, scheme: { points: [10] } };
  const entrants = [{ driver: 1, car: null }];
  const plan = [{ kind: 'race' as const, race_profile: 'sprint' }];
  const dates = [{ date: '2027-01-08', name: '', track: '' }];

  /** An API that writes down what it is asked, refusing the calls named. */
  function fake(...refused: string[]) {
    const calls: unknown[][] = [];
    const call =
      (name: string) =>
      (...args: unknown[]) => {
        calls.push([name, ...args]);
        return refused.includes(name)
          ? Promise.reject(new Error(name))
          : Promise.resolve({ id: 7 });
      };
    const names = [
      'createSeries',
      'updateSeries',
      'deleteSeries',
      'setSeriesEntrants',
      'setSeriesPlan',
      'planEvenings',
    ];
    const api = Object.fromEntries(names.map((name) => [name, call(name)]));
    return { api: api as unknown as Parameters<typeof saveSeries>[0], calls };
  }

  it('makes a new one with its drivers, its plan and its days', async () => {
    const { api, calls } = fake();
    expect(await saveSeries(api, null, { input, entrants, plan, dates })).toBe(7);
    expect(calls).toEqual([
      ['createSeries', input],
      ['setSeriesEntrants', 7, entrants],
      ['setSeriesPlan', 7, plan],
      ['planEvenings', 7, [{ name: '', date: '2027-01-08', track: null }]],
    ]);
  });

  it('leaves no half of a new one behind', async () => {
    const { api, calls } = fake('planEvenings');
    const saving = saveSeries(api, null, { input, entrants, plan, dates });
    await expect(saving).rejects.toThrow('planEvenings');
    expect(calls.at(-1)).toEqual(['deleteSeries', 7]);
  });

  it('changes only what changed', async () => {
    const { api, calls } = fake();
    const before = series(7, { entrants, plan });
    await saveSeries(api, before, { input, entrants, plan: [], dates: [] });
    expect(calls).toEqual([
      ['updateSeries', 7, input],
      ['setSeriesPlan', 7, []],
    ]);
  });

  it('empties the drivers before it becomes one of teams', async () => {
    const teams = [{ driver: 1, car: null, team: 4, co_drivers: [2] }];
    const turned = {
      input: { ...input, kind: 'teams' as const },
      entrants: teams,
      plan,
      dates: [],
    };
    const before = series(7, { entrants, plan });
    const { api, calls } = fake();
    await saveSeries(api, before, turned);
    expect(calls.map(([name, , list]) => [name, list])).toEqual([
      ['setSeriesEntrants', []],
      ['updateSeries', turned.input],
      ['setSeriesEntrants', teams],
    ]);
    // Refused, it has them again.
    const refusing = fake('updateSeries');
    await expect(saveSeries(refusing.api, before, turned)).rejects.toThrow();
    expect(refusing.calls.at(-1)).toEqual(['setSeriesEntrants', 7, entrants]);
  });
});
