import { describe, expect, it } from 'vitest';
import type { Fuel } from '../protocol';
import { fittingFuel, fittingPits, fuelColumns, fuelRows } from './fuel';
import { lane, snapshot, standing } from './testing';

const tank = (percent: number, change: Partial<Fuel> = {}): Fuel => ({
  empty: false,
  laps_left: 12,
  low: false,
  low_level: 20,
  percent,
  refuelling: false,
  ...change,
});

const race = snapshot({
  track: {
    ...snapshot().track,
    lanes: [lane('#e11d48'), lane('#2563eb', { refuel: 'zone' })],
  },
  standings: [
    standing(1, 9, { fuel: tank(15, { low: true, laps_left: 3 }), pit_stops: 1 }),
    standing(0, 8, { fuel: tank(80), pit_stops_open: 1 }),
  ],
});

describe('the block fuel', () => {
  it('lists the tanks of the lanes shown in the order of the race', () => {
    const rows = fuelRows(race, [0, 1], {});
    expect(rows.map((row) => [row.lane, row.fuel?.percent])).toEqual([
      [1, 15],
      [0, 80],
    ]);
    expect(fuelRows(race, [0], {}).map((row) => row.lane)).toEqual([0]);
  });

  it("says what the cockpit says, where the lane's car refuels", () => {
    const [low, full] = fuelRows(race, [0, 1], {});
    expect(low.hint).toEqual({ key: 'cockpit.fuel_low_zone', params: { count: 3 } });
    expect(full.hint).toEqual({ key: 'cockpit.fuel_laps', params: { count: 12 } });
  });

  it('tells the pit stops made and still required', () => {
    const [low, full] = fuelRows(race, [0, 1], {});
    expect(low.pits).toEqual({ made: 1, open: null });
    expect(full.pits).toEqual({ made: 0, open: 1 });
  });

  it('leaves out what is switched off', () => {
    const [row] = fuelRows(race, [1], { hint: false, pits: false });
    expect(row.hint).toBeNull();
    expect(row.pits).toBeNull();
  });

  it('has no lines without fuel, and none in qualifying', () => {
    expect(fuelRows(snapshot({ standings: [standing(0, 3)] }), [0], {})).toEqual([]);
    expect(fuelRows({ ...race, kind: 'qualifying' }, [0, 1], {})).toEqual([]);
  });
});

describe('the pit stops of the block fuel in its field', () => {
  it('has the lane, the name, the tank and the pit stops if switched on', () => {
    expect(fuelColumns(true)).toEqual([0.35, 'name', 12, 9]);
    expect(fuelColumns(false)).toEqual([0.35, 'name', 12]);
  });

  it('leaves out the pit stops in a narrow field, for a larger tank', () => {
    // Beside the starter layout's lane cards on full HD, with the hints.
    expect(fittingPits(true, 3, 3, { width: 435, height: 830 }, 1.2)).toBe(false);
  });

  it('keeps the pit stops where the field is wide, and never shows them switched off', () => {
    expect(fittingPits(true, 3, 3, { width: 1400, height: 500 }, 1)).toBe(true);
    expect(fittingPits(false, 3, 0, { width: 1400, height: 500 }, 1)).toBe(false);
    expect(fittingPits(true, 3, 0, { width: 0, height: 0 }, 1)).toBe(true);
  });
});

describe('the tanks in two rows a line', () => {
  it('puts the tank below the name in a tall, narrow field, for larger text', () => {
    // Beside the starter layout's lane cards on full HD, with the hints.
    expect(fittingFuel(true, 3, 3, { width: 435, height: 830 }, 1.2)).toEqual({
      pits: false,
      rows: 2,
    });
    expect(fittingFuel(false, 3, 0, { width: 435, height: 830 }, 1.2).rows).toBe(2);
  });

  it('keeps one row a line where the field is wide or low', () => {
    expect(fittingFuel(true, 3, 3, { width: 1400, height: 500 }, 1)).toEqual({
      pits: true,
      rows: 1,
    });
    expect(fittingFuel(true, 3, 3, { width: 0, height: 0 }, 1)).toEqual({ pits: true, rows: 1 });
  });
});
