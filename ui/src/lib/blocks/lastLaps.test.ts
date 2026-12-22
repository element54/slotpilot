import { describe, expect, it } from 'vitest';
import { fittingLapRows, fittingLaps, lastLapRows } from './lastLaps';
import { snapshot, standing } from './testing';

const race = snapshot({
  standings: [
    standing(1, 4, { recent_laps_ms: [5_000, 4_800, 6_000, 4_900], best_lap_ms: 4_800 }),
    standing(0, 3, { recent_laps_ms: [5_100, 5_000, 4_700], best_lap_ms: 4_700 }),
  ],
});

describe('the block last-laps', () => {
  it('lists the lanes shown in the order of the race, newest lap first', () => {
    const { rows, columns } = lastLapRows(race, [0, 1], {});
    expect(rows.map((row) => row.lane)).toEqual([1, 0]);
    expect(rows[0].laps.map((lap) => [lap.lap, lap.ms])).toEqual([
      [4, 4_900],
      [3, 6_000],
      [2, 4_800],
      [1, 5_000],
    ]);
    expect(columns).toBe(4);
    expect(lastLapRows(race, [0], {}).rows.map((row) => row.lane)).toEqual([0]);
  });

  it("marks the fastest lap, the driver's own best and a slow lap as the cockpit does", () => {
    const [first, second] = lastLapRows(race, [0, 1], {}).rows;
    expect(first.laps.map((lap) => lap.mark)).toEqual([null, 'slow', 'personal', null]);
    expect(second.laps.map((lap) => lap.mark)).toEqual(['fastest', null, null]);
  });

  it('leaves the marks out when switched off', () => {
    const { rows } = lastLapRows(race, [0, 1], { marks: false });
    expect(rows.flatMap((row) => row.laps.map((lap) => lap.mark))).toEqual(Array(7).fill(null));
  });

  it('keeps room for a lap before the first', () => {
    expect(lastLapRows(snapshot({ standings: [standing(0, 0)] }), [0], {}).columns).toBe(1);
  });
});

describe('the laps the block last-laps fits in its field', () => {
  it('shows as many as keep the text large, at least one', () => {
    // Wide: every lap; narrow: fewer, rather than tiny ones.
    expect(fittingLaps(6, 4, { width: 1500, height: 300 }, 1)).toBe(6);
    expect(fittingLaps(6, 4, { width: 400, height: 260 }, 1)).toBe(2);
    expect(fittingLaps(6, 4, { width: 120, height: 400 }, 1)).toBe(2);
    expect(fittingLaps(1, 4, { width: 1500, height: 300 }, 1)).toBe(1);
  });

  it('counts in the design pixels of the layout', () => {
    expect(fittingLaps(6, 4, { width: 800, height: 520 }, 2)).toBe(
      fittingLaps(6, 4, { width: 400, height: 260 }, 1),
    );
  });
});

describe('the last laps in two rows a line', () => {
  it('puts the laps below the name in a tall, narrow field, for larger text', () => {
    // Beside the starter layout's lane cards on full HD.
    expect(fittingLapRows(6, 3, { width: 435, height: 830 }, 1.2)).toEqual({ laps: 2, rows: 2 });
  });

  it('keeps one row a line where the field is wide or low', () => {
    expect(fittingLapRows(6, 4, { width: 1500, height: 300 }, 1)).toEqual({ laps: 6, rows: 1 });
    expect(fittingLapRows(6, 3, { width: 900, height: 320 }, 1.2)).toEqual({ laps: 5, rows: 1 });
    // Until the field is measured.
    expect(fittingLapRows(6, 3, { width: 0, height: 0 }, 1).rows).toBe(1);
  });
});
