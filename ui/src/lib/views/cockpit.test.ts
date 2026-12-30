import { describe, expect, it } from 'vitest';
import type { Fuel, Standing } from '../protocol';
import {
  carAhead,
  cockpitFieldHeight,
  cockpitGrid,
  formatDelta,
  fuelHint,
  lapDelta,
  lapTarget,
  recentLaps,
  trackState,
} from './cockpit';

function standing(lane: number, laps: number, rest: Partial<Standing> = {}): Standing {
  return {
    lane,
    laps,
    last_lap_ms: null,
    best_lap_ms: null,
    finished: false,
    gap: null,
    fuel: null,
    penalty_ms: 0,
    recent_laps_ms: [],
    timed_laps: laps,
    previous_best_lap_ms: null,
    laps_deducted: 0,
    disqualified: false,
    stop_and_go: null,
    pit_stops: 0,
    pit_stops_open: null,
    next_change: null,
    ...rest,
  };
}

describe('recentLaps', () => {
  const mine = standing(1, 22, {
    recent_laps_ms: [6_233, 5_961, 6_102, 7_810, 6_015, 6_047],
    best_lap_ms: 5_961,
    last_lap_ms: 6_047,
  });

  it('numbers the laps, the last being the lap count', () => {
    expect(recentLaps(mine, null).map((lap) => lap.lap)).toEqual([17, 18, 19, 20, 21, 22]);
  });

  it('numbers the laps by those timed, whatever penalties and corrections did to the count', () => {
    const numbers = (laps: number) => recentLaps({ ...mine, laps }, null).map((lap) => lap.lap);
    // A lap penalty takes one off the count, laps added by hand add two.
    expect(numbers(21)).toEqual([17, 18, 19, 20, 21, 22]);
    expect(numbers(24)).toEqual([17, 18, 19, 20, 21, 22]);
  });

  it('marks the personal best and laps far slower than it', () => {
    expect(recentLaps(mine, 5_874).map((lap) => lap.mark)).toEqual([
      null,
      'personal',
      null,
      'slow',
      null,
      null,
    ]);
  });

  it('marks the fastest lap of all lanes as such', () => {
    expect(recentLaps(mine, 5_961)[1].mark).toBe('fastest');
  });

  it('is empty before the first lap', () => {
    expect(recentLaps(standing(0, 0), null)).toEqual([]);
  });

  it('marks a lap whose time does not count, by its number', () => {
    const marks = recentLaps({ ...mine, laps_off_pace: [1, 18] }, 5_961).map((lap) => lap.mark);
    expect(marks).toEqual([null, 'off-pace', null, 'slow', null, null]);
  });
});

describe('lapDelta', () => {
  it('compares the last lap with the best before it', () => {
    expect(lapDelta(standing(0, 5, { last_lap_ms: 6_047, previous_best_lap_ms: 5_961 }))).toBe(86);
    expect(lapDelta(standing(0, 5, { last_lap_ms: 5_900, previous_best_lap_ms: 5_961 }))).toBe(-61);
  });

  it('has nothing to compare before the second lap', () => {
    expect(lapDelta(standing(0, 1, { last_lap_ms: 6_000 }))).toBeNull();
    expect(lapDelta(standing(0, 0))).toBeNull();
  });
});

describe('formatDelta', () => {
  it('writes a sign in front of the time', () => {
    expect(formatDelta(86)).toBe('+0.086');
    expect(formatDelta(-1_061)).toBe('−1.061');
    expect(formatDelta(0)).toBe('±0.000');
  });
});

describe('carAhead', () => {
  const standings = [
    standing(0, 23),
    standing(1, 22, { gap: { kind: 'laps', laps: 1 } }),
    standing(2, 22, { gap: { kind: 'laps', laps: 1 } }),
  ];

  it('names the car one place ahead and the gap to it', () => {
    expect(carAhead(standings, 1)).toEqual({ lane: 0, gap: { kind: 'laps', laps: 1 } });
  });

  it('has no car ahead for the leader or an unknown lane', () => {
    expect(carAhead(standings, 0)).toBeNull();
    expect(carAhead(standings, 5)).toBeNull();
  });
});

describe('lapTarget', () => {
  it('is none in a knock-out race, which lasts until one is left', () => {
    const knockout = {
      every: { kind: 'laps', laps: 5 },
      section: 1,
      remaining: 4,
      laps_left: 5,
      in_ms: null,
    } as const;
    expect(
      lapTarget('race', { kind: 'laps', laps: 40 }, { kind: 'laps', laps: 3 }, knockout),
    ).toBeNull();
  });

  it('is the lap count of a lap race', () => {
    expect(lapTarget('race', { kind: 'laps', laps: 40 }, { kind: 'laps', laps: 3 })).toBe(40);
    expect(
      lapTarget('race', { kind: 'time', duration_ms: 60_000 }, { kind: 'laps', laps: 3 }),
    ).toBeNull();
  });

  it('is the lap count of a mini race too', () => {
    expect(lapTarget('mini', { kind: 'laps', laps: 8 }, { kind: 'laps', laps: 3 })).toBe(8);
  });

  it('is the qualifying length in laps', () => {
    expect(lapTarget('qualifying', { kind: 'laps', laps: 40 }, { kind: 'laps', laps: 3 })).toBe(3);
    expect(
      lapTarget('qualifying', { kind: 'laps', laps: 40 }, { kind: 'time', duration_ms: 60_000 }),
    ).toBeNull();
  });

  it('is open in practice', () => {
    expect(lapTarget('practice', { kind: 'laps', laps: 40 }, { kind: 'laps', laps: 3 })).toBeNull();
  });
});

describe('fuelHint', () => {
  const fuel = (rest: Partial<Fuel>): Fuel => ({
    percent: 50,
    refuelling: false,
    low: false,
    empty: false,
    laps_left: 5,
    low_level: 20,
    ...rest,
  });

  it('says how far the fuel goes', () => {
    expect(fuelHint(fuel({}))).toEqual({ key: 'cockpit.fuel_laps', params: { count: 5 } });
  });

  it('asks to refuel when low or empty', () => {
    expect(fuelHint(fuel({ low: true, laps_left: 2 }))).toEqual({
      key: 'cockpit.fuel_low',
      params: { count: 2 },
    });
    expect(fuelHint(fuel({ empty: true, percent: 0, laps_left: 0 }))).toEqual({
      key: 'cockpit.fuel_empty',
      params: {},
    });
  });

  it('asks to refuel where the lane refuels, and not at all on a lane that does not', () => {
    const low = fuel({ low: true, laps_left: 2 });
    const empty = fuel({ empty: true, percent: 0, laps_left: 0 });
    expect(fuelHint(low, 'start_finish').key).toBe('cockpit.fuel_low');
    expect(fuelHint(low, 'sensor')).toEqual({
      key: 'cockpit.fuel_low_sensor',
      params: { count: 2 },
    });
    expect(fuelHint(low, 'zone').key).toBe('cockpit.fuel_low_zone');
    expect(fuelHint(low, 'none')).toEqual({ key: 'cockpit.fuel_laps', params: { count: 2 } });
    expect(fuelHint(empty, 'sensor').key).toBe('cockpit.fuel_empty_sensor');
    expect(fuelHint(empty, 'zone').key).toBe('cockpit.fuel_empty_zone');
    expect(fuelHint(empty, 'none').key).toBe('cockpit.fuel_empty_none');
  });

  it('says when fuel flows', () => {
    expect(fuelHint(fuel({ low: true, refuelling: true }))).toEqual({
      key: 'cockpit.fuel_refuelling',
      params: {},
    });
  });
});

describe('cockpitGrid', () => {
  // The field of the cockpit on a Full HD screen, an upright one and a
  // phone: the window less its margin, with the gap between the panels.
  const wide = [1877, 1037, 22] as const;
  const upright = [1037, 1877, 22] as const;
  const phone = [374, 828, 8] as const;

  it('fills a wide screen with one lane in the wide shape', () => {
    expect(cockpitGrid(1, ...wide)).toEqual({ columns: 1, rows: 1, tall: false });
  });

  it('puts two and three lanes side by side on a wide screen, upright', () => {
    expect(cockpitGrid(2, ...wide)).toEqual({ columns: 2, rows: 1, tall: true });
    expect(cockpitGrid(3, ...wide)).toEqual({ columns: 3, rows: 1, tall: true });
  });

  it('keeps four lanes two by two in the wide shape', () => {
    expect(cockpitGrid(4, ...wide)).toEqual({ columns: 2, rows: 2, tall: false });
  });

  it('puts more lanes in two rows of upright panels on a wide screen', () => {
    expect(cockpitGrid(5, ...wide)).toEqual({ columns: 3, rows: 2, tall: true });
    expect(cockpitGrid(6, ...wide)).toEqual({ columns: 3, rows: 2, tall: true });
    expect(cockpitGrid(7, ...wide)).toEqual({ columns: 4, rows: 2, tall: true });
    expect(cockpitGrid(8, ...wide)).toEqual({ columns: 4, rows: 2, tall: true });
  });

  it('stacks the lanes on an upright screen, one lane upright alone', () => {
    expect(cockpitGrid(1, ...upright)).toEqual({ columns: 1, rows: 1, tall: true });
    expect(cockpitGrid(3, ...upright)).toEqual({ columns: 1, rows: 3, tall: false });
    expect(cockpitGrid(1, ...phone)).toEqual({ columns: 1, rows: 1, tall: true });
    expect(cockpitGrid(3, ...phone)).toEqual({ columns: 1, rows: 3, tall: false });
  });

  it('never leaves a whole column empty', () => {
    for (const field of [wide, upright, phone]) {
      for (let lanes = 1; lanes <= 16; lanes++) {
        const grid = cockpitGrid(lanes, ...field);
        expect(grid.columns * grid.rows).toBeGreaterThanOrEqual(lanes);
        expect((grid.columns - 1) * grid.rows).toBeLessThan(lanes);
        expect((grid.rows - 1) * grid.columns).toBeLessThan(lanes);
      }
    }
  });

  it('takes the shape of a 16:9 screen before the field is measured', () => {
    expect(cockpitGrid(3)).toEqual({ columns: 3, rows: 1, tall: true });
    expect(cockpitGrid(4, 0, 0)).toEqual({ columns: 2, rows: 2, tall: false });
  });
});

describe('cockpitFieldHeight', () => {
  const gap = 22;

  it('is the measured height while nothing takes room from the panels', () => {
    expect(cockpitFieldHeight(1037, gap, { weather: 0, over: 0 })).toBe(1037);
  });

  it('counts the weather with its gap and what lies over the view as the panels’', () => {
    expect(cockpitFieldHeight(900, gap, { weather: 40, over: 0 })).toBe(962);
    expect(cockpitFieldHeight(900, gap, { weather: 0, over: 73 })).toBe(973);
    expect(cockpitFieldHeight(900, gap, { weather: 40, over: 73 })).toBe(1035);
  });

  it('keeps the panels of a run in place in a pause, for any number of lanes', () => {
    for (const [width, height] of [
      [1877, 1037],
      [1251, 691],
      [1037, 1877],
    ]) {
      for (let lanes = 1; lanes <= 16; lanes++) {
        const running = cockpitGrid(lanes, width, height, gap);
        for (const over of [40, 73, 150, 220]) {
          const paused = cockpitFieldHeight(height - over, gap, { weather: 0, over });
          expect(cockpitGrid(lanes, width, paused, gap)).toEqual(running);
        }
      }
    }
    // Without it four lanes would change places on a Full HD screen.
    expect(cockpitGrid(4, 1877, 1037 - 73, gap)).not.toEqual(cockpitGrid(4, 1877, 1037, gap));
  });
});

describe('trackState', () => {
  const at = (state: 'running' | 'paused', power_relays: boolean, track_power: boolean) =>
    trackState({ state, track_power, track: { power_relays } });

  it('shows the track power where the controller switches it, the state below', () => {
    expect(at('paused', true, true)).toEqual({
      powered: true,
      key: 'power.on',
      detail: 'status.paused',
    });
    expect(at('running', true, false)).toEqual({
      powered: false,
      key: 'power.off',
      detail: 'status.running',
    });
  });

  it('shows only the state, powered while running, without power relays', () => {
    expect(at('running', false, false)).toEqual({
      powered: true,
      key: 'status.running',
      detail: null,
    });
    expect(at('paused', false, true)).toEqual({
      powered: false,
      key: 'status.paused',
      detail: null,
    });
  });
});
