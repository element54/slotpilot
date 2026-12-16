import { describe, expect, it } from 'vitest';
import type { Series, SeriesCell, SeriesRound } from './api';
import {
  FOREIGN_TRACK,
  cellText,
  isForeignTrack,
  nextOpenRound,
  pointsFromText,
  pointsText,
  roundLabel,
  roundsByMonth,
  seriesGroups,
  seriesPodium,
  slotOf,
  winnerRows,
} from './series';

const t = (key: string, params?: Record<string, string | number>) =>
  params ? `${key}:${JSON.stringify(params)}` : key;

const round = (id: number, more: Partial<SeriesRound> = {}): SeriesRound => ({
  id,
  name: '',
  date: null,
  track: null,
  race: null,
  qualifying: null,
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

  it('give the next round without a race', () => {
    const s = series(1, { rounds: [round(1, { race: 5 }), round(2), round(3)] });
    expect(nextOpenRound(s)?.id).toBe(2);
    expect(nextOpenRound(series(2, { rounds: [round(1, { race: 1 })] }))).toBeNull();
  });

  it('are grouped by month for the calendar, undated last', () => {
    const rounds = [
      round(1, { date: '2026-03-05' }),
      round(2, { date: '2026-03-20' }),
      round(3, { date: '2026-04-01' }),
      round(4),
    ];
    expect(roundsByMonth(rounds).map((month) => [month.month, month.rounds.length])).toEqual([
      ['2026-03', 2],
      ['2026-04', 1],
      ['', 1],
    ]);
  });
});

describe('the table', () => {
  it('writes a cell as points, missed, disqualified or open', () => {
    expect(cellText(cell({ points: 25 }))).toBe('25');
    expect(cellText(cell({ points: 0, missed: true }))).toBe('–');
    expect(cellText(cell({ points: 0, disqualified: true }))).toBe('DSQ');
    expect(cellText(cell({ points: null }))).toBe('');
  });

  it('takes places 1 to 3 for the certificates', () => {
    const rows = [1, 2, 2, 4].map((place, index) => ({
      place,
      total: 10 - index,
      competitor: { id: index + 1, name: `D${index}`, short_name: 'D' },
      cells: [],
    }));
    expect(seriesPodium({ rows }).map((row) => row.competitor.id)).toEqual([1, 2, 3]);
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
