import { describe, expect, it } from 'vitest';
import type { ViewLogEntry } from '../views/viewApi';
import { tickerItems, tickerRuns, tickerSeconds } from './ticker';

const log: ViewLogEntry[] = Array.from({ length: 12 }, (_, index) => ({
  id: 12 - index,
  at_ms: (12 - index) * 1_000,
  text: `Event ${12 - index}`,
}));

describe('the block ticker', () => {
  it('shows the five newest race events by default, newest first', () => {
    expect(tickerItems(log, {}).map((entry) => entry.id)).toEqual([12, 11, 10, 9, 8]);
    expect(tickerItems([], {})).toEqual([]);
  });

  it('shows as many as wished, from one to all the log holds', () => {
    expect(tickerItems(log, { count: 2 })).toHaveLength(2);
    expect(tickerItems(log, { count: 0 })).toHaveLength(1);
    expect(tickerItems(log, { count: 40 })).toHaveLength(12);
  });

  it('runs only when wished and the events are wider than the band', () => {
    expect(tickerRuns({}, 900, 600)).toBe(true);
    expect(tickerRuns({}, 500, 600)).toBe(false);
    expect(tickerRuns({ move: false }, 900, 600)).toBe(false);
    expect(tickerRuns({}, 900, 0)).toBe(false);
  });

  it('runs at the same speed in design pixels, for at least four seconds', () => {
    expect(tickerSeconds(2_400, 1)).toBe(20);
    expect(tickerSeconds(1_200, 0.5)).toBe(20);
    expect(tickerSeconds(100, 1)).toBe(4);
  });
});
