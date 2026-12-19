import { describe, expect, it } from 'vitest';
import type { Fuel } from '../protocol';
import { fuelRows } from './fuel';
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
