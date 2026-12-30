import { describe, expect, it } from 'vitest';
import type { Evening, EveningOverview } from '../api';
import { dayAfter, shownParts, topRows } from './closedDay';

const overview = (kinds: string, final_race: number | null, skipped: number[] = []) =>
  ({
    final_race,
    sections: [...kinds].map((kind, index) => ({
      kind: { p: 'practice', q: 'qualifying', r: 'race' }[kind],
      status: skipped.includes(index) ? 'skipped' : 'done',
    })),
  }) as unknown as EveningOverview;

describe('the sections beside the places of a race day', () => {
  it('are those driven but the final race, whose places lead', () => {
    expect(shownParts(overview('pqr', 2), 3)).toEqual([0, 1]);
    expect(shownParts(overview('pqrr', 3, [1]), 3)).toEqual([0, 2]);
    expect(shownParts(overview('pq', null), 3)).toEqual([0, 1]);
  });

  it('leave out the practices first where room is short, then the first', () => {
    expect(shownParts(overview('pqrpqrr', 6), 4)).toEqual([1, 2, 4, 5]);
    expect(shownParts(overview('pqrpqrr', 6), 5)).toEqual([1, 2, 3, 4, 5]);
    expect(shownParts(overview('qrrrr', 4), 2)).toEqual([2, 3]);
  });
});

describe('a table on a screen nobody touches', () => {
  it('is shown whole where it fits, else its top and how many more', () => {
    expect(topRows([1, 2, 3], 3)).toEqual({ rows: [1, 2, 3], more: 0 });
    expect(topRows([1, 2, 3, 4], 3)).toEqual({ rows: [1, 2], more: 2 });
    expect(topRows([], 3)).toEqual({ rows: [], more: 0 });
  });
});

describe('the race day after one closed', () => {
  const day = (id: number, date: string | null, series: number | null = null, more: object = {}) =>
    ({
      id,
      status: 'planned',
      day: { date, round: series === null ? null : { series, number: id, closed: false } },
      ...more,
    }) as unknown as Evening;
  const today = '2026-12-30';
  const next = (days: Evening[], series: number | null) => dayAfter(days, series, today)?.id;

  it('is the next one of its series, else the next planned', () => {
    const days = [day(1, '2027-01-02'), day(2, '2027-01-08', 7), day(3, '2027-01-15', 7)];
    expect(next(days, 7)).toBe(2);
    expect(next(days, null)).toBe(1);
    expect(next(days, 8)).toBe(1);
  });

  it('is none missed, and one without a date only where no other is planned', () => {
    expect(next([day(1, '2026-12-23', 7), day(2, null, 7)], 7)).toBe(2);
    expect(next([day(1, '2026-12-23')], null)).toBeUndefined();
    expect(next([day(1, null), day(2, today)], null)).toBe(2);
    expect(next([day(1, '2027-01-08', 7, { status: 'cancelled' })], 7)).toBeUndefined();
  });
});
