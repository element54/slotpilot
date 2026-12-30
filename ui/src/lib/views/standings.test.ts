import { describe, expect, it } from 'vitest';
import type { QualifyingPlan, Snapshot, Standing } from '../protocol';
import { driverRef } from '../testDrivers';
import { translate, type MessageKey, type Params } from '../i18n';
import {
  fastestLap,
  fastestOfRun,
  gapBetween,
  offMeanText,
  raceGapText,
  shownLanes,
  spreadText,
  viewRows,
} from './standings';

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

// Four lanes, leader first: lane 0, lane 2 (same lap, 700 ms behind),
// lane 1 (one lap down), lane 3 (one lap down, 400 ms behind lane 1).
const standings: Standing[] = [
  standing(0, 10, { last_lap_ms: 6_112, best_lap_ms: 5_874 }),
  standing(2, 10, { last_lap_ms: 5_998, best_lap_ms: 5_998, gap: { kind: 'time', ms: 700 } }),
  standing(1, 9, { last_lap_ms: 6_470, best_lap_ms: 5_961, gap: { kind: 'laps', laps: 1 } }),
  standing(3, 9, { last_lap_ms: 6_305, best_lap_ms: 6_088, gap: { kind: 'laps', laps: 1 } }),
];

describe('shownLanes', () => {
  it('shows all lanes of the track without a choice', () => {
    expect(shownLanes(null, 3)).toEqual([0, 1, 2]);
  });

  it('leaves out chosen lanes the track does not have', () => {
    expect(shownLanes([0, 2, 5], 4)).toEqual([0, 2]);
    expect(shownLanes([6, 7], 2)).toEqual([]);
  });
});

describe('gapBetween', () => {
  it('counts laps when the one behind has fewer', () => {
    expect(gapBetween(standings[0], standings[2])).toEqual({ kind: 'laps', laps: 1 });
  });

  it('takes the time to the leader on the same lap', () => {
    expect(gapBetween(standings[0], standings[1])).toEqual({ kind: 'time', ms: 700 });
  });

  it('takes the difference of the times when both are behind the leader', () => {
    const ahead = standing(1, 10, { gap: { kind: 'time', ms: 300 } });
    const behind = standing(3, 10, { gap: { kind: 'time', ms: 1_000 } });
    expect(gapBetween(ahead, behind)).toEqual({ kind: 'time', ms: 700 });
  });

  it('is unknown on the same lap when both are laps behind the leader', () => {
    expect(gapBetween(standings[2], standings[3])).toBeNull();
  });

  it('is empty before the first lap', () => {
    expect(gapBetween(standing(0, 0), standing(1, 0))).toBeNull();
  });
});

describe('fastestLap', () => {
  it('finds the best lap of all lanes', () => {
    expect(fastestLap(standings)).toEqual({ lane: 0, ms: 5_874 });
  });

  it('is empty before any lap time', () => {
    expect(fastestLap([standing(0, 0), standing(1, 0)])).toBeNull();
  });
});

describe('fastestOfRun', () => {
  const t = (key: MessageKey, params?: Params) => translate('en', key, params);
  it('is that of all groups in a qualifying by turns, whoever is on the track', () => {
    const entrants = [{ driver: driverRef(4, 'Dora'), car: null, team: null, drivers: [] }];
    const best = { driver: 4, best_lap_ms: 3_900, lane: 1, disqualified: false };
    const snapshot = {
      standings: [],
      track: { lanes: [] },
      qualifying: { plan: { entrants, standings: [best] } },
    } as unknown as Snapshot;
    expect(fastestOfRun(snapshot, t)).toEqual({ name: 'Dora', lane: 1, ms: 3_900 });
    const none = { entrants, standings: [{ ...best, best_lap_ms: null }] };
    const before = { ...snapshot, qualifying: { plan: none } } as unknown as Snapshot;
    expect(fastestOfRun(before, t)).toBeNull();
  });
});

describe('viewRows', () => {
  it('keeps the order and the overall positions of the chosen lanes', () => {
    const rows = viewRows(standings, [1, 3], 'race');
    expect(rows.map((row) => [row.lane, row.position])).toEqual([
      [1, 3],
      [3, 4],
    ]);
  });

  it('goes by everyone so far in a qualifying by turns', () => {
    const total = (driver: number, best_lap_ms: number | null) => ({
      driver,
      best_lap_ms,
      disqualified: false,
    });
    const plan = (seats: { lane: number; driver: number }[]) =>
      ({
        runs: [{ seats: seats.slice(0, 1) }, { seats }],
        current_run: 1,
        shown_run: 1,
        standings: [total(7, 3_000), total(8, 4_000), total(9, null)],
      }) as unknown as QualifyingPlan;
    const alone = [standing(1, 2, { best_lap_ms: 4_000 })];
    const own = viewRows(alone, null, 'qualifying', plan([{ lane: 1, driver: 8 }]));
    expect(own.map((row) => [row.position, row.fastest])).toEqual([[2, false]]);
    const group = [standing(1, 2, { best_lap_ms: 4_000 }), standing(0, 0)];
    const seats = [
      { lane: 1, driver: 8 },
      { lane: 0, driver: 9 },
    ];
    const both = viewRows(group, null, 'qualifying', plan(seats));
    expect(both.map((row) => [row.position, row.fastest])).toEqual([
      [1, false],
      [2, false],
    ]);
  });

  it('carries who is in danger and who is out of a knock-out race', () => {
    const rows = viewRows(
      [
        standing(0, 4),
        standing(1, 3, { in_danger: true }),
        standing(2, 1, { knocked_out: { lap: 1, at_ms: 9_000 } }),
      ],
      null,
      'race',
    );
    expect(rows.map((row) => [row.knocked_out, row.in_danger])).toEqual([
      [null, false],
      [null, true],
      [{ lap: 1, at_ms: 9_000 }, false],
    ]);
  });

  it('carries the metre lap once entered', () => {
    const rows = viewRows([standing(0, 4, { metre_lap: 47 }), standing(1, 4)], null, 'race');
    expect(rows.map((row) => row.metre_lap)).toEqual([47, null]);
  });

  it('shows every lane without a choice', () => {
    expect(viewRows(standings, null, 'race').map((row) => row.lane)).toEqual([0, 2, 1, 3]);
  });

  it('takes the gap to the leader and the interval to the row above', () => {
    const rows = viewRows(standings, [0, 1, 2], 'race');
    expect(rows.map((row) => [row.gap, row.interval])).toEqual([
      [null, null],
      [
        { kind: 'time', ms: 700 },
        { kind: 'time', ms: 700 },
      ],
      [
        { kind: 'laps', laps: 1 },
        { kind: 'laps', laps: 1 },
      ],
    ]);
    // Lane 0 is not shown: the interval of lane 1 is to lane 3.
    const subset = viewRows(standings, [1, 3], 'race');
    expect(subset[0].interval).toBeNull();
    expect(subset[1].gap).toEqual({ kind: 'laps', laps: 1 });
  });

  it('ranks a mini race as a race', () => {
    expect(viewRows(standings, null, 'mini')).toEqual(viewRows(standings, null, 'race'));
  });

  it('marks the fastest lap of all lanes, also when its lane is not shown', () => {
    expect(viewRows(standings, null, 'race').map((row) => row.fastest)).toEqual([
      true,
      false,
      false,
      false,
    ]);
    expect(viewRows(standings, [1, 2], 'race').some((row) => row.fastest)).toBe(false);
  });

  it('marks a last lap that is the personal best', () => {
    expect(viewRows(standings, null, 'race').map((row) => row.newBest)).toEqual([
      false,
      true,
      false,
      false,
    ]);
  });

  it('has no gaps in practice and qualifying', () => {
    const rows = viewRows(standings, null, 'practice');
    expect(rows.every((row) => row.gap === null && row.interval === null)).toBe(true);
  });

  it('marks who has finished in any kind of run, but nobody disqualified', () => {
    const done = [
      standing(1, 10, { finished: true }),
      standing(0, 9),
      standing(2, 10, { finished: true, disqualified: true }),
    ];
    for (const kind of ['practice', 'qualifying', 'race', 'mini'] as const) {
      expect(viewRows(done, null, kind).map((row) => row.finished)).toEqual([true, false, false]);
    }
  });

  it('carries the tank in races and practice, the penalty in a race', () => {
    const fuel = {
      percent: 40,
      refuelling: false,
      low: false,
      empty: false,
      laps_left: 4,
      low_level: 20,
    };
    const withFuel = [standing(0, 3, { fuel, penalty_ms: 2_000 })];
    expect(viewRows(withFuel, null, 'race')[0]).toMatchObject({ fuel, penalty_ms: 2_000 });
    expect(viewRows(withFuel, null, 'practice')[0]).toMatchObject({ fuel, penalty_ms: 0 });
    expect(viewRows(withFuel, null, 'qualifying')[0]).toMatchObject({ fuel: null });
    const owing = [
      standing(0, 4, {
        stop_and_go: { laps_left: 1, stand_ms: null },
        laps_deducted: 1,
        pit_stops: 1,
        pit_stops_open: 1,
      }),
    ];
    expect(viewRows(owing, null, 'race')[0]).toMatchObject({
      stop_and_go: { laps_left: 1 },
      laps_deducted: 1,
      pit_stops: 1,
      pit_stops_open: 1,
    });
    expect(viewRows(owing, null, 'qualifying')[0]).toMatchObject({
      stop_and_go: null,
      pit_stops: 1,
      pit_stops_open: null,
      next_change: null,
      laps_deducted: 1,
    });
  });
});

describe('raceGapText', () => {
  const t = (key: MessageKey, params?: Params) => translate('en', key, params);
  const rows = viewRows(standings, null, 'race');

  it('says who leads and how far the others are behind', () => {
    expect(raceGapText('race', rows[0], t)).toBe(t('view.leads'));
    expect(raceGapText('race', rows[1], t)).toBe('+0.700');
  });

  it('is empty outside a race and before the first lap', () => {
    expect(raceGapText('practice', rows[1], t)).toBe('');
    expect(raceGapText('race', { ...rows[1], laps: 0 }, t)).toBe('');
  });
});

describe('a consistency race', () => {
  const t = (key: MessageKey, params?: Params) => translate('en', key, params);
  const even = { spread_ms: 49, laps: 5, rated: true, last_off_mean_ms: -40 };
  const early = { spread_ms: 120, laps: 2, rated: false, last_off_mean_ms: 60 };
  const rows = viewRows(
    [
      standing(1, 6, { consistency: even }),
      standing(0, 3, { consistency: early, gap: { kind: 'laps', laps: 3 } }),
    ],
    null,
    'race',
  );

  it('shows the spread in place of the gap, in brackets while it does not count yet', () => {
    expect(rows.map((row) => row.consistency)).toEqual([even, early]);
    expect(raceGapText('race', rows[0], t)).toBe('±0.049');
    expect(raceGapText('race', rows[1], t)).toBe('(±0.120)');
    expect(spreadText({ ...even, spread_ms: null })).toBe('–');
    expect(spreadText({ ...even, spread_ms: 61_250 })).toBe('±1:01.250');
  });

  it('says how far the last lap was off the mean', () => {
    expect(offMeanText(-40)).toBe('-0.040');
    expect(offMeanText(60)).toBe('+0.060');
    expect(offMeanText(0)).toBe('±0.000');
    expect(offMeanText(null)).toBe('');
  });

  it('has no spread outside a race', () => {
    const practice = viewRows([standing(1, 6, { consistency: even })], null, 'practice');
    expect(practice[0].consistency).toBeNull();
    expect(viewRows(standings, null, 'race')[0].consistency).toBeNull();
  });
});
