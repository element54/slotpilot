import { describe, expect, it } from 'vitest';
import type { Snapshot } from '../protocol';
import { clockText, raceClock } from './clock';

function snapshot(change: Partial<Snapshot>): Snapshot {
  return {
    kind: 'race',
    state: 'running',
    track: {
      id: 't',
      name: 'Track',
      logo: null,
      lanes: [],
      power_relays: true,
      chaos_buttons: true,
    },
    race_profile: { id: 'r', name: 'Race' },
    mode: { kind: 'laps', laps: 40 },
    fuel: false,
    fuel_reminders: [],
    elapsed_ms: 0,
    race_clock_running: true,
    standings: [],
    practice: { ranking: 'best_lap', time_limit_ms: null, standings: [] },
    qualifying: { length: { kind: 'time', duration_ms: 120_000 }, lane: null, run: [] },
    meeting: null,
    start_lights: null,
    track_power: true,
    power_cut: [],
    penalties: [],
    chaos_switches: [],
    sensor_bounce: [],
    corrections: [],
    podium: null,
    heat_podium: null,
    ...change,
  };
}

const standing = (lane: number, laps: number) => ({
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
});

describe('raceClock', () => {
  it('counts down a time race', () => {
    const clock = raceClock(
      snapshot({ mode: { kind: 'time', duration_ms: 600_000 }, elapsed_ms: 150_000 }),
    );
    expect(clock).toEqual({ counts: 'remaining', ms: 450_000, progress: 0.25, laps: null });
  });

  it('counts up a knock-out race, which lasts until one is left', () => {
    const clock = raceClock(
      snapshot({
        mode: { kind: 'time', duration_ms: 600_000 },
        elapsed_ms: 150_000,
        knockout: {
          every: { kind: 'time', duration_ms: 120_000 },
          section: 2,
          remaining: 3,
          laps_left: null,
          in_ms: 90_000,
        },
      }),
    );
    expect(clock).toEqual({ counts: 'elapsed', ms: 150_000, progress: null, laps: null });
  });

  it('counts a mini race as a race', () => {
    const mini = raceClock(snapshot({ kind: 'mini', mode: { kind: 'time', duration_ms: 60_000 } }));
    expect(mini.counts).toBe('remaining');
  });

  it('never shows less than nothing left', () => {
    const clock = raceClock(
      snapshot({ mode: { kind: 'time', duration_ms: 60_000 }, elapsed_ms: 61_000 }),
    );
    expect(clock.ms).toBe(0);
    expect(clock.progress).toBe(1);
  });

  it('counts up a lap race, with the progress of the leader', () => {
    const clock = raceClock(
      snapshot({ elapsed_ms: 141_400, standings: [standing(1, 10), standing(0, 9)] }),
    );
    expect(clock).toEqual({
      counts: 'elapsed',
      ms: 141_400,
      progress: 0.25,
      laps: { lap: 10, total: 40 },
    });
  });

  it('counts up a race whose length is not known, without a lap to reach', () => {
    const clock = raceClock(snapshot({ mode: { kind: 'laps', laps: 0 }, elapsed_ms: 5_000 }));
    expect(clock).toEqual({ counts: 'elapsed', ms: 5_000, progress: null, laps: null });
  });

  it('counts down practice with a time limit, and up without', () => {
    const limited = raceClock(
      snapshot({
        kind: 'practice',
        practice: { ranking: 'laps', time_limit_ms: 300_000, standings: [] },
        elapsed_ms: 60_000,
      }),
    );
    expect(limited).toEqual({ counts: 'remaining', ms: 240_000, progress: 0.2, laps: null });
    const open = raceClock(snapshot({ kind: 'practice', elapsed_ms: 60_000 }));
    expect(open).toEqual({ counts: 'elapsed', ms: 60_000, progress: null, laps: null });
  });

  it('counts down a qualifying run by time, and up by laps', () => {
    const timed = raceClock(snapshot({ kind: 'qualifying', elapsed_ms: 30_000 }));
    expect(timed).toEqual({ counts: 'remaining', ms: 90_000, progress: 0.25, laps: null });
    const byLaps = raceClock(
      snapshot({
        kind: 'qualifying',
        qualifying: { length: { kind: 'laps', laps: 5 }, lane: null, run: [] },
        elapsed_ms: 30_000,
      }),
    );
    expect(byLaps).toEqual({ counts: 'elapsed', ms: 30_000, progress: null, laps: null });
  });
});

describe('clockText', () => {
  it('rounds time left up to whole seconds', () => {
    expect(clockText({ counts: 'remaining', ms: 61_200, progress: 0.5, laps: null })).toBe('01:02');
  });

  it('shows time so far with tenths', () => {
    expect(clockText({ counts: 'elapsed', ms: 61_290, progress: null, laps: null })).toBe(
      '01:01.2',
    );
  });
});
