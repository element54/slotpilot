import { describe, expect, it } from 'vitest';
import { cardNeeds, listNeeds } from './winnerCard';

/** What the two have on a 1600 × 900 screen: with the header alone, and
 * with the line about the race day below them. */
const ROOM = 756;
const ROOM_ON_A_DAY = 658;

describe('the height the winner screen needs beside its header', () => {
  const card = { lane: true, picture: false, record: false, series: 0 };

  it('is there for the card of the winner without a series', () => {
    expect(cardNeeds(card)).toBeLessThan(ROOM_ON_A_DAY);
    expect(cardNeeds({ ...card, record: true })).toBeLessThan(ROOM);
  });

  it('grows with the series, whose table has two columns, the record and a picture', () => {
    const series = (rows: number) =>
      cardNeeds({ ...card, lane: false, record: true, series: rows });
    expect(series(5)).toBeGreaterThan(ROOM_ON_A_DAY);
    expect(series(5)).toBe(series(6));
    expect(series(5)).toBeGreaterThan(series(4));
    expect(series(4)).toBe(series(3));
    expect(cardNeeds({ ...card, picture: true })).toBeGreaterThan(cardNeeds(card));
  });

  it('grows with the list up to eight lines, which then get smaller', () => {
    expect(listNeeds(7)).toBeLessThan(ROOM_ON_A_DAY);
    expect(listNeeds(8)).toBeGreaterThan(ROOM_ON_A_DAY);
    expect(listNeeds(8)).toBeLessThan(ROOM);
    expect(listNeeds(12)).toBe(listNeeds(8));
  });
});
