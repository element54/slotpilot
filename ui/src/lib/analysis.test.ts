import { describe, expect, it } from 'vitest';
import type { ResultEntry, ResultEvent } from './api';
import { translate } from './i18n';
import type { Snapshot } from './protocol';
import {
  analysisUrl,
  analysisEntries,
  entryOn,
  chartPath,
  eventLabel,
  eventLane,
  eventText,
  lapStats,
  lineDashes,
  lapTicks,
  pauseLaps,
  refreshKey,
  shownEvents,
  timeScale,
} from './analysis';

function entry(lane: number | null, lap_times_s: number[]): ResultEntry {
  return {
    position: 1,
    lane,
    driver: null,
    car: null,
    laps: lap_times_s.length,
    time_s: null,
    best_lap_s: lap_times_s.length > 0 ? Math.min(...lap_times_s) : null,
    penalty_s: 0,
    finished: false,
    heats: null,
    lap_times_s,
  };
}

function event(kind: ResultEvent['kind'], lap: number, lane: number | null = null): ResultEvent {
  return { kind, at_s: lap * 6, lap, lane, time_s: null, duration_s: null, position: null };
}

describe('analysisEntries', () => {
  it('keeps the chosen lanes, in lane order, as indices counted from 0', () => {
    const entries = [entry(2, [6]), entry(1, [5]), entry(3, [7])];
    expect(analysisEntries(entries, null).map((e) => e.lane)).toEqual([0, 1, 2]);
    expect(analysisEntries(entries, [2, 0]).map((e) => e.lane)).toEqual([0, 2]);
  });

  it('leaves out entries without a lane', () => {
    expect(analysisEntries([entry(null, [])], null)).toEqual([]);
  });
});

describe('entryOn', () => {
  it('is who drove on the lane, in the run of a qualifying of several', () => {
    const drive = (run: number, lane: number) => ({ run, lane, laps: 1, timed_laps: 1 });
    const anna = { ...entry(1, [5]), runs: [drive(1, 1), drive(2, 2)] };
    const bert = { ...entry(1, [6]), runs: [drive(1, 2), drive(2, 1)] };
    expect(entryOn([anna, bert], 0, 1)).toBe(anna);
    expect(entryOn([anna, bert], 0, 2)).toBe(bert);
    expect(entryOn([anna, bert], 1, 2)).toBe(anna);
    expect(entryOn([anna, bert], 1, 3)).toBeUndefined();
    const alone = entry(2, [5]);
    expect(entryOn([alone], 1)).toBe(alone);
    expect(entryOn([alone], 1, 1)).toBe(alone);
  });
});

describe('lineDashes', () => {
  it('tells apart the lines of a lane, and all of them while the dashes last', () => {
    expect(new Set(lineDashes([0, 1, 2, 3, 4, 5]))).toHaveProperty('size', 6);
    // Three drivers each on two of three lanes, two on the third.
    const lanes = [0, 0, 0, 1, 1, 1, 2, 2];
    const looks = [...lanes, ...lanes].sort().map((lane, index, all) => {
      return `${lane} ${lineDashes(all)[index]}`;
    });
    expect(new Set(looks)).toHaveProperty('size', 16);
    // Everyone drove their best lap on the same lane.
    expect(new Set(lineDashes(Array(8).fill(0)))).toHaveProperty('size', 8);
  });
});

describe('lapStats', () => {
  it('has the best lap, average and count', () => {
    const stats = lapStats([6, 6.2, 5.8]);
    expect(stats.best).toBe(5.8);
    expect(stats.average).toBeCloseTo(6);
    expect(stats.laps).toBe(3);
  });

  it('leaves laps far slower than usual out of the average', () => {
    // A pause or a stop to refuel.
    const stats = lapStats([6, 6.2, 5.8, 14]);
    expect(stats.average).toBeCloseTo(6);
    expect(stats.laps).toBe(4);
    expect(stats.best).toBe(5.8);
  });

  it('has nothing without laps', () => {
    expect(lapStats([])).toEqual({ best: null, average: null, laps: 0 });
    // Laps off pace count as laps only.
    expect(lapStats([1, 6, 6.2, 2], [1, 4])).toEqual({ best: 6, average: 6.1, laps: 4 });
    expect(lapStats([1], [1])).toEqual({ best: null, average: null, laps: 1 });
  });
});

describe('timeScale', () => {
  it('spans the laps in round steps', () => {
    expect(
      timeScale([
        [5.87, 6.62],
        [5.96, 6.95],
      ]),
    ).toEqual({ min: 5.5, max: 7, step: 0.5 });
  });

  it('cuts laps far slower than usual off at the top', () => {
    const scale = timeScale([[6, 6.1, 6.2, 6.3, 30]]);
    expect(scale.max).toBeLessThan(10);
  });

  it('has a scale before the first lap', () => {
    const scale = timeScale([]);
    expect(scale.max).toBeGreaterThan(scale.min);
  });
});

describe('lapTicks', () => {
  it('labels the first lap, round laps and the last one', () => {
    expect(lapTicks(23)).toEqual([1, 5, 10, 15, 20, 23]);
    expect(lapTicks(4)).toEqual([1, 2, 3, 4]);
    expect(lapTicks(100)).toEqual([1, 20, 40, 60, 80, 100]);
    expect(lapTicks(0)).toEqual([1]);
  });

  it('leaves out a round lap just before the last one', () => {
    expect(lapTicks(21)).toEqual([1, 5, 10, 15, 21]);
  });
});

describe('chartPath', () => {
  it('draws the laps from left to right, fast laps low', () => {
    const scale = { min: 5, max: 7, step: 1 };
    expect(chartPath([6, 5, 7], scale, 3, 100, 50)).toBe('M0 25L50 50L100 0');
  });

  it('keeps laps beyond the scale at its edge', () => {
    const scale = { min: 5, max: 7, step: 1 };
    expect(chartPath([9, 4], scale, 2, 100, 50)).toBe('M0 0L100 50');
    // A gap where a lap has no time that counts; one alone is a dot.
    expect(chartPath([null, 6, 5, null, 7], scale, 5, 100, 50)).toBe('M25 25L50 50M100 0h0');
  });
});

describe('pauseLaps', () => {
  it('finds the laps with a pause, a chaos or a lost connection', () => {
    const events = [event('pause', 3), event('personal_best', 4, 1), event('chaos', 12, 2)];
    expect(pauseLaps(events)).toEqual([
      { lap: 3, chaos: false },
      { lap: 12, chaos: true },
    ]);
  });
});

describe('shownEvents', () => {
  it('keeps the events of the shown lanes and of the whole race', () => {
    const events = [event('personal_best', 4, 1), event('personal_best', 5, 2), event('pause', 6)];
    expect(shownEvents(events, [1]).map((e) => e.lap)).toEqual([5, 6]);
    expect(shownEvents(events, null)).toHaveLength(3);
  });

  it('keeps a chaos button of any lane, since it stops every lane', () => {
    expect(shownEvents([event('chaos', 2, 1)], [1])).toHaveLength(1);
  });

  it('lists the reaction times of the start', () => {
    expect(shownEvents([{ ...event('reaction', 1, 2), time_s: 0.412 }], [1])).toHaveLength(1);
    expect(shownEvents([{ ...event('reaction', 1, 2), time_s: 0.412 }], [0])).toHaveLength(0);
  });

  it('lists the green of each lane of a pursuit race', () => {
    expect(shownEvents([event('lane_green', 1, 2)], [1])).toHaveLength(1);
  });

  it('lists track records', () => {
    expect(shownEvents([event('track_record', 2, 1)], null)).toHaveLength(1);
  });

  it('leaves out what only the event log lists, such as passes', () => {
    const events = [
      event('start', 0),
      { ...event('pass', 1, 1), pass: 'lap' as const },
      event('power_off', 2),
      event('pause', 2),
      event('countdown', 0),
    ];
    expect(shownEvents(events, null).map((e) => e.kind)).toEqual(['pause']);
  });
});

describe('eventLane', () => {
  it('is the lane of a lane event counted from 0', () => {
    expect(eventLane(event('personal_best', 4, 2))).toBe(1);
    expect(eventLane(event('chaos', 4, 2))).toBeNull();
    expect(eventLane(event('pause', 4))).toBeNull();
  });
});

describe('eventText', () => {
  const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate('en', key, params);
  const name = (lane: number) => ['Jonas', 'Mia'][lane];

  it('says what happened in which lap', () => {
    expect(eventText({ ...event('personal_best', 17, 1), time_s: 5.874 }, name, t)).toBe(
      'Lap 17: personal best Jonas (5.874)',
    );
    expect(eventText({ ...event('track_record', 9, 2), time_s: 3.456 }, name, t)).toBe(
      'Lap 9: track record Mia (3.456)',
    );
    expect(eventText({ ...event('refuel', 20, 2), duration_s: 1.8 }, name, t)).toBe(
      'Lap 20: Mia refuels (+1.8 s)',
    );
    expect(eventText({ ...event('sector', 4, 1), sector: 2 }, name, t)).toBe(
      'Lap 4: Jonas passes timing point 2',
    );
  });

  it('names the reaction time of the driver', () => {
    expect(eventText({ ...event('reaction', 1, 2), time_s: 0.412 }, name, t)).toBe(
      'Lap 1: Reaction time Mia (0.412)',
    );
    expect(
      eventLabel({ ...event('reaction', 1, 1), time_s: 0.53 }, name, (key, params) =>
        translate('de', key, params),
      ),
    ).toBe('Reaktionszeit Jonas (0.530)');
  });

  it('names the driver whose lane got its own green', () => {
    expect(eventText(event('lane_green', 1, 2), name, t)).toBe('Lap 1: green for Mia');
  });

  it('names the lane of a chaos button and how long the race stood', () => {
    expect(eventText({ ...event('chaos', 12, 2), duration_s: 41.25 }, name, t)).toBe(
      'Lap 12: chaos (lane 2), stopped for 41.3 s',
    );
    expect(eventText(event('pause', 3), name, t)).toBe('Lap 3: pause');
  });

  it('names every lane of a chaos button or switch that they share', () => {
    const de = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('de', key, params);
    const chaos = { ...event('chaos', 12, 1), lanes: [1, 2] };
    expect(eventLabel(chaos, name, t)).toBe('chaos (lanes 1, 2)');
    expect(eventLabel(chaos, name, de)).toBe('Chaos (Spuren 1, 2)');
    const off = { ...event('chaos_off', 12, 1), lanes: [1, 2] };
    expect(eventLabel(off, name, t)).toBe('chaos switch (lanes 1, 2) off');
    expect(eventLabel(off, name, de)).toBe('Chaos-Schalter (Spuren 1, 2) aus');
  });
});

describe('eventLabel', () => {
  const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate('en', key, params);
  const name = (lane: number) => ['Jonas', 'Mia'][lane];

  it('says what happened without the lap', () => {
    expect(eventLabel({ ...event('pass', 4, 2), pass: 'too_soon' }, name, t)).toBe('Mia passes');
    expect(eventLabel(event('countdown', 0), name, t)).toBe('start lights count down');
    expect(eventLabel(event('power_off', 3), name, t)).toBe('track power off');
    expect(eventLabel(event('chaos_off', 3, 2), name, t)).toBe('chaos switch Mia off');
    expect(eventLabel(event('chaos_off', 3), name, t)).toBe('chaos switch off');
    expect(eventLabel(event('sensor_bounce', 6, 2), name, t)).toBe(
      'lane 2 sensor bounces: raise the minimum lap time or check the sensor',
    );
  });

  it('names the device an event is about', () => {
    const relays = { id: 'relays', name: 'Relay board' };
    expect(eventLabel({ ...event('connection_lost', 3), device: relays }, name, t)).toBe(
      'connection lost · Relay board',
    );
    expect(eventLabel({ ...event('chaos', 3, 2), device: relays }, name, t)).toBe(
      'chaos (lane 2) · Relay board',
    );
    expect(eventLabel(event('connection_restored', 3), name, t)).toBe('connection restored');
    expect(eventLabel(event('connection_interrupted', 3), name, t)).toBe('connection interrupted');
    // The run went on: no pause in the chart.
    expect(pauseLaps([event('connection_interrupted', 3)])).toEqual([]);
  });

  it('says which penalty an event is about', () => {
    const penalties = [
      {
        id: 0,
        lane: 2,
        driver: null,
        penalty: { kind: 'time' as const, time_ms: 5_000 },
        status: 'active' as const,
        lap: 3,
        at_s: 12,
        source: 'race_control' as const,
      },
    ];
    const given = { ...event('penalty', 4, 2), penalty: 0 };
    expect(eventLabel(given, name, t, penalties)).toBe('penalty for Mia: 5 seconds time penalty');
    expect(eventLabel({ ...given, kind: 'penalty_revoked' }, name, t, penalties)).toBe(
      'penalty for Mia taken back: 5 seconds time penalty',
    );
    expect(eventLabel(given, name, t)).toBe('penalty for Mia');
    expect(eventLabel({ ...given, kind: 'stop_and_go_served' }, name, t)).toBe(
      'Mia served the stop and go',
    );
  });
});

describe('eventLabel of corrections', () => {
  const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate('en', key, params);
  const name = (lane: number) => ['Jonas', 'Mia'][lane];

  it('says which correction an event is about', () => {
    const corrections = [
      {
        id: 0,
        lane: 1,
        driver: null,
        correction: { kind: 'split_lap' as const, lap: 2 },
        revoked: false,
        at_s: 9,
      },
    ];
    const made = { ...event('correction', 3, 1), correction: 0 };
    expect(eventLabel(made, name, t, [], corrections)).toBe(
      'laps of Jonas corrected: lap 2 split in two',
    );
    expect(eventLabel({ ...made, kind: 'correction_revoked' }, name, t, [], corrections)).toBe(
      'correction for Jonas taken back: lap 2 split in two',
    );
  });
});

describe('refreshKey', () => {
  const snapshot = {
    kind: 'race',
    state: 'running',
    standings: [
      { lane: 0, laps: 3, fuel: null },
      { lane: 1, laps: 2, fuel: { refuelling: false } },
    ],
    meeting: null,
    qualifying: { run: [] },
  } as unknown as Snapshot;

  it('changes with a lap, a pause, a stop to refuel and a new run', () => {
    const key = refreshKey(snapshot);
    expect(refreshKey({ ...snapshot })).toBe(key);
    const lap = {
      ...snapshot,
      standings: [{ ...snapshot.standings[0], laps: 4 }, snapshot.standings[1]],
    };
    expect(refreshKey(lap)).not.toBe(key);
    expect(refreshKey({ ...snapshot, state: 'paused' })).not.toBe(key);
    const refuel = {
      ...snapshot,
      standings: [snapshot.standings[0], { ...snapshot.standings[1], fuel: { refuelling: true } }],
    } as unknown as Snapshot;
    expect(refreshKey(refuel)).not.toBe(key);
    expect(refreshKey({ ...snapshot, state: 'setup' })).not.toBe(key);
  });

  it('stays while only the clock runs', () => {
    expect(refreshKey({ ...snapshot, elapsed_ms: 99_000 })).toBe(refreshKey(snapshot));
  });
});

describe('analysisUrl', () => {
  it('is a page of its own, apart from the race views', () => {
    expect(analysisUrl(7)).toBe('/analysis?result=7');
  });
});
