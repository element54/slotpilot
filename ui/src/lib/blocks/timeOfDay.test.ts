import { describe, expect, it } from 'vitest';
import { formatDate } from '../format';
import { nextChange, timeOfDay } from './timeOfDay';

/** 19:05:42.250 local time on 1 March 2026. */
const evening = new Date(2026, 2, 1, 19, 5, 42, 250);

describe('the block time-of-day', () => {
  it('shows hours and minutes in the language of the display, without the date', () => {
    expect(timeOfDay(evening, 'de', {})).toEqual({ time: '19:05', date: null });
    expect(timeOfDay(evening, 'en', {}).time).toMatch(/^07:05\s?PM$/);
  });

  it('shows the seconds and the date when wished', () => {
    expect(timeOfDay(evening, 'de', { seconds: true, date: true })).toEqual({
      time: '19:05:42',
      date: formatDate(evening, 'de', 'long'),
    });
  });

  it('asks again when the time shown changes', () => {
    expect(nextChange(evening, {})).toBe(60_000 - 42_250);
    expect(nextChange(evening, { seconds: true })).toBe(750);
    expect(nextChange(new Date(2026, 2, 1, 19, 6, 0, 0), {})).toBe(60_000);
  });
});
