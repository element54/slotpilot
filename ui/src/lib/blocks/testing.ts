// A snapshot and standings for the tests of the blocks built in: a race of
// 40 laps under way on a track of the lanes given, changed as a test needs.

import type { Lane, Snapshot, Standing } from '../protocol';

/** A lane of the track, without driver or car, in `color`. */
export function lane(color = '#e11d48', change: Partial<Lane> = {}): Lane {
  return {
    color,
    car: null,
    driver: null,
    drivers: [],
    name: null,
    length_cm: null,
    ...change,
  } as Lane;
}

/** The standing of `lane` with `laps` laps. */
export function standing(
  laneIndex: number,
  laps: number,
  change: Partial<Standing> = {},
): Standing {
  return {
    lane: laneIndex,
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
    ...change,
  } as Standing;
}

/** A race of 40 laps under way, with `change` made. */
export function snapshot(change: Partial<Snapshot> = {}): Snapshot {
  return {
    kind: 'race',
    state: 'running',
    track: {
      id: 't',
      name: 'Track',
      logo: null,
      lanes: [lane('#e11d48'), lane('#2563eb')],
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
    practice: { ranking: 'best_lap', time_limit_ms: null },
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
  } as Snapshot;
}
