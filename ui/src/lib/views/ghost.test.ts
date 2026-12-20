import { describe, expect, it } from 'vitest';
import type { GhostLaps } from '../api';
import type { Lane, Snapshot, Standing } from '../protocol';
import {
  chooseReference,
  fallbackOrder,
  ghostFrom,
  ghostReferences,
  ghostRuns,
  ghostState,
  hasGhost,
  referenceLaps,
  referenceSplits,
  type ReferenceLap,
} from './ghost';

function standing(lane: number, rest: Partial<Standing> = {}): Standing {
  return {
    lane,
    laps: 0,
    last_lap_ms: null,
    best_lap_ms: null,
    finished: false,
    gap: null,
    fuel: null,
    penalty_ms: 0,
    recent_laps_ms: [],
    timed_laps: 0,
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

const named = (id: number, name: string) => ({
  id,
  name,
  first_name: name,
  last_name: null,
  short_name: name.slice(0, 3).toUpperCase(),
  spoken_name: null,
  photo: null,
  melody: null,
});

function snapshot(
  standings: Standing[],
  drivers: (string | null)[],
): Pick<Snapshot, 'track' | 'standings'> {
  return {
    standings,
    track: {
      id: 'home',
      name: 'Home',
      lanes: drivers.map(
        (name, index) =>
          ({ driver: name === null ? null : named(index + 1, name) }) as unknown as Lane,
      ),
    } as Snapshot['track'],
  };
}

const lap = (timeMs: number, sectorsMs: (number | null)[] = [], holder: string | null = null) => ({
  timeMs,
  sectorsMs,
  holder,
});

describe('the setting', () => {
  it('is off unless it names a reference', () => {
    expect(ghostFrom('run')).toBe('run');
    expect(ghostFrom('track')).toBe('track');
    expect(ghostFrom('record')).toBe('record');
    expect(ghostFrom('off')).toBe('off');
    expect(ghostFrom(null)).toBe('off');
    expect(ghostFrom('ghost')).toBe('off');
    expect(ghostFrom(true)).toBe('off');
  });

  it('shows in the driver views in practice and qualifying only', () => {
    expect(
      [
        'slotpilot-cockpit',
        'slotpilot-columns',
        'slotpilot-phone',
        'slotpilot-tv',
        'slotpilot-tower',
      ].map((d) => hasGhost(d as never)),
    ).toEqual([true, true, true, false, false]);
    expect(['practice', 'qualifying', 'race'].map((k) => ghostRuns(k as never))).toEqual([
      true,
      true,
      false,
    ]);
  });
});

describe('the reference', () => {
  it('falls back from the track to the run to the track record, in turn', () => {
    expect(fallbackOrder('track')).toEqual(['track', 'run', 'record']);
    expect(fallbackOrder('run')).toEqual(['run', 'record', 'track']);
    expect(fallbackOrder('record')).toEqual(['record', 'track', 'run']);
  });

  it('is the one chosen if it exists, else the next', () => {
    const laps = { run: lap(4_200), track: null, record: lap(3_900, [], 'Bert') };
    expect(chooseReference('run', laps)).toEqual({ ...lap(4_200), source: 'run' });
    expect(chooseReference('track', laps)).toEqual({ ...lap(4_200), source: 'run' });
    expect(chooseReference('record', laps)).toEqual({
      ...lap(3_900, [], 'Bert'),
      source: 'record',
    });
    expect(chooseReference('run', { run: null, track: null, record: null })).toBeNull();
  });

  const saved: GhostLaps = {
    record: {
      time_ms: 3_900,
      sectors_ms: [1_800, 2_100],
      driver: { id: 9, name: 'Cleo', short_name: 'CLE' },
      result: 1,
      lap: 3,
    },
    drivers: [
      {
        time_ms: 4_100,
        sectors_ms: [2_000, 2_100],
        driver: { id: 1, name: 'Anna', short_name: 'ANN' },
        result: 1,
        lap: 2,
      },
    ],
  };

  it('takes the run, the saved laps and the faster of both', () => {
    const anna = standing(0, { best_lap_ms: 4_300, best_sectors_ms: [2_100, 2_200] });
    const bert = standing(1, { best_lap_ms: 4_400 });
    const laps = referenceLaps(snapshot([anna, bert], ['Anna', 'Bert']), anna, saved);
    expect(laps.run).toEqual(lap(4_300, [2_100, 2_200], 'Anna'));
    expect(laps.track).toEqual(lap(4_100, [2_000, 2_100], 'Anna'));
    expect(laps.record).toEqual(lap(3_900, [1_800, 2_100], 'Cleo'));
    // Bert has no saved lap on the track: his best of the run is his best there.
    expect(referenceLaps(snapshot([anna, bert], ['Anna', 'Bert']), bert, saved).track).toEqual(
      lap(4_400, [], 'Bert'),
    );
    // A lap of the run beats the saved ones.
    const fast = standing(0, { best_lap_ms: 3_800, best_sectors_ms: [1_700, 2_100] });
    const now = referenceLaps(snapshot([fast, bert], ['Anna', 'Bert']), fast, saved);
    expect(now.track).toEqual(lap(3_800, [1_700, 2_100], 'Anna'));
    expect(now.record).toEqual(lap(3_800, [1_700, 2_100], 'Anna'));
    // Before the first lap on a new track there is nothing.
    const none = referenceLaps(snapshot([standing(0)], ['Anna']), standing(0), null);
    expect(none).toEqual({ run: null, track: null, record: null });
    // A lane without a driver has no best on the track.
    expect(referenceLaps(snapshot([bert], [null, null]), bert, saved).track).toBeNull();
  });

  it('compares the last lap only with a reference of the kind shown', () => {
    // The first lap timed in the run: the bar says "best in the run", but
    // before that lap there was none, and the track's or the record's
    // would stand in for it.
    const first = standing(0, {
      last_lap_ms: 4_000,
      best_lap_ms: 4_000,
      previous_best_lap_ms: null,
    });
    const once = ghostReferences('run', snapshot([first], ['Anna']), first, saved);
    expect(once.reference?.source).toBe('run');
    expect(once.before).toBeNull();
    // From the second lap on, the run's best before it.
    const second = { ...first, previous_best_lap_ms: 4_300 };
    const twice = ghostReferences('run', snapshot([second], ['Anna']), second, saved);
    expect(twice.before).toEqual({ ...lap(4_300, [], 'Anna'), source: 'run' });
    // The track's best before the lap, as shown.
    const track = ghostReferences('track', snapshot([first], ['Anna']), first, saved);
    expect(track.reference?.source).toBe('track');
    expect(track.before?.source).toBe('track');
  });

  it('is the best before the last lap for the gap of that lap', () => {
    const anna = standing(0, {
      last_lap_ms: 4_000,
      best_lap_ms: 4_000,
      previous_best_lap_ms: 4_300,
      best_sectors_ms: [1_900, 2_100],
    });
    const before = referenceLaps(snapshot([anna], ['Anna']), anna, saved, true);
    expect(before.run).toEqual(lap(4_300, [], 'Anna'));
    expect(before.track).toEqual(lap(4_100, [2_000, 2_100], 'Anna'));
    // A slower last lap leaves the best as it is.
    const slower = { ...anna, last_lap_ms: 4_500 };
    expect(referenceLaps(snapshot([slower], ['Anna']), slower, saved, true).run?.timeMs).toBe(
      4_000,
    );
  });
});

describe('the ghost', () => {
  const reference: ReferenceLap = lap(4_000, [1_000, 1_500, 1_500]);

  it('splits the reference lap at the timing points', () => {
    expect(referenceSplits([1_000, 1_500, 1_500], 2)).toEqual([1_000, 2_500]);
    expect(referenceSplits([null, 1_500, 1_500], 2)).toEqual([null, null]);
    expect(referenceSplits([1_000, null, 1_500], 2)).toEqual([1_000, null]);
    expect(referenceSplits([], 2)).toEqual([null, null]);
    expect(referenceSplits([4_000], 0)).toEqual([]);
  });

  it('fills over the reference lap from the pass at start/finish', () => {
    const own = standing(0, {
      lap_clock: { running_ms: 1_000, splits_ms: [null, null], last_whole: false },
    });
    const state = ghostState(own, reference, null);
    expect(state.progress).toBe(0.25);
    expect(state.marks).toEqual([0.25, 0.625]);
    expect(state.driverAt).toBe(0);
    expect(state.gap).toBeNull();
    // Between snapshots it runs on; it stands full at the end of its lap.
    expect(ghostState(own, reference, null, 1_000).progress).toBe(0.5);
    expect(ghostState(own, reference, null, 9_000).progress).toBe(1);
  });

  it('gives the gap at the latest timing point passed', () => {
    const ahead = standing(0, {
      lap_clock: { running_ms: 1_200, splits_ms: [950, null], last_whole: false },
    });
    expect(ghostState(ahead, reference, null).gap).toEqual({ ms: -50, at: 'point', point: 1 });
    expect(ghostState(ahead, reference, null).driverAt).toBe(0.25);
    const behind = standing(0, {
      lap_clock: { running_ms: 2_900, splits_ms: [950, 2_700], last_whole: false },
    });
    expect(ghostState(behind, reference, null).gap).toEqual({ ms: 200, at: 'point', point: 2 });
    expect(ghostState(behind, reference, null).driverAt).toBe(0.625);
    // A missed point keeps the gap of the one before.
    const missed = standing(0, {
      lap_clock: { running_ms: 2_900, splits_ms: [950, null], last_whole: false },
    });
    expect(ghostState(missed, reference, null).gap?.point).toBe(1);
  });

  it('counts the driver late once the ghost has finished its lap', () => {
    const late = standing(0, {
      lap_clock: { running_ms: 4_300, splits_ms: [1_100, 2_600], last_whole: true },
    });
    expect(ghostState(late, reference, null).gap).toEqual({ ms: 300, at: 'late', point: null });
    // In whole ms, also between snapshots.
    expect(ghostState(late, reference, null, 0.4).gap?.ms).toBe(300);
    // A point further behind than that still counts.
    const further = standing(0, {
      lap_clock: { running_ms: 4_100, splits_ms: [1_100, 2_900], last_whole: true },
    });
    expect(ghostState(further, reference, null).gap).toEqual({ ms: 400, at: 'point', point: 2 });
  });

  it('gives the last lap against the reference before it at start/finish', () => {
    const own = standing(0, {
      last_lap_ms: 3_950,
      lap_clock: { running_ms: 100, splits_ms: [null, null], last_whole: true },
    });
    expect(ghostState(own, reference, lap(4_000)).gap).toEqual({
      ms: -50,
      at: 'line',
      point: null,
    });
    // Not a lap over a pause or from the start.
    const broken = { ...own, lap_clock: { ...own.lap_clock!, last_whole: false } };
    expect(ghostState(broken, reference, lap(4_000)).gap).toBeNull();
  });

  it('stands empty while no lap is timed, as after a pause', () => {
    const paused = standing(0, {
      last_lap_ms: 4_100,
      lap_clock: { running_ms: null, splits_ms: [], last_whole: true },
    });
    const state = ghostState(paused, reference, lap(4_000), 500);
    expect(state.progress).toBeNull();
    expect(state.driverAt).toBeNull();
    expect(state.marks).toEqual([]);
    expect(state.gap).toEqual({ ms: 100, at: 'line', point: null });
    expect(ghostState(standing(0), reference, null).progress).toBeNull();
  });

  it('runs without timing points, comparing at start/finish only', () => {
    const own = standing(0, {
      last_lap_ms: 4_200,
      lap_clock: { running_ms: 2_000, splits_ms: [], last_whole: true },
    });
    const state = ghostState(own, lap(4_000), lap(4_000));
    expect(state.progress).toBe(0.5);
    expect(state.marks).toEqual([]);
    expect(state.gap).toEqual({ ms: 200, at: 'line', point: null });
  });
});
