import { describe, expect, it } from 'vitest';
import { translate } from './i18n';
import type { Snapshot } from './protocol';
import { driverRef } from './testDrivers';
import { gapLabel, qualifyingNow, sessionLabel, sessionTitle } from './session';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const base: Snapshot = {
  kind: 'race',
  state: 'setup',
  track: { id: 't', name: 'Track', logo: null, lanes: [], power_relays: true, chaos_buttons: true },
  race_profile: { id: 'r', name: 'Race' },
  mode: { kind: 'laps', laps: 40 },
  fuel: false,
  fuel_reminders: [],
  elapsed_ms: 0,
  race_clock_running: false,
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
};

describe('sessionLabel', () => {
  it('names the race with its length', () => {
    expect(sessionLabel(base, t)).toBe('Lap race · 40 laps');
    expect(sessionLabel({ ...base, mode: { kind: 'time', duration_ms: 600_000 } }, t)).toBe(
      'Time race · 10 min',
    );
  });

  it('names a knock-out race with its sections', () => {
    const knockout = {
      every: { kind: 'laps', laps: 5 },
      section: 1,
      remaining: 4,
      laps_left: 5,
      in_ms: null,
    } as const;
    expect(sessionLabel({ ...base, knockout }, t)).toBe('Knock-out race · knock-out every 5 laps');
    const every = { kind: 'time', duration_ms: 120_000 } as const;
    expect(sessionLabel({ ...base, knockout: { ...knockout, every } }, t)).toBe(
      'Knock-out race · knock-out every 2 min',
    );
  });

  it('names a mini race with its length', () => {
    expect(sessionLabel({ ...base, kind: 'mini', mode: { kind: 'laps', laps: 1 } }, t)).toBe(
      'Mini race · 1 lap',
    );
    expect(
      sessionLabel({ ...base, kind: 'mini', mode: { kind: 'time', duration_ms: 180_000 } }, t),
    ).toBe('Mini race · 3 min');
  });

  it('names only the kind in the replay of a run whose length is not known', () => {
    const length = { kind: 'laps', laps: 0 } as const;
    expect(sessionLabel({ ...base, mode: length }, t)).toBe('Race');
    const qualifying = { ...base.qualifying, length };
    expect(sessionLabel({ ...base, kind: 'qualifying', qualifying }, t)).toBe('Qualifying');
  });

  it('names practice and qualifying', () => {
    expect(sessionLabel({ ...base, kind: 'practice' }, t)).toBe('Practice · open');
    expect(sessionLabel({ ...base, kind: 'qualifying' }, t)).toBe('Qualifying · 2 min');
    const oneAtATime = { ...base.qualifying, lane: 0 };
    expect(sessionLabel({ ...base, kind: 'qualifying', qualifying: oneAtATime }, t)).toBe(
      'Qualifying · 2 min · one at a time on lane 1',
    );
  });
});

describe('qualifyingNow', () => {
  const name = (row: number) => ['Anna', 'Bert'][row];

  it('names the standings rows of the run', () => {
    expect(qualifyingNow({ qualifying: { ...base.qualifying, run: [1] } }, name)).toEqual(['Bert']);
  });

  it('names who drives next by the plan while the lanes show the run before', () => {
    const plan = {
      entrants: [
        { driver: driverRef(7, 'Cleo'), car: null, team: null, drivers: [] },
        { driver: driverRef(8, 'Dora'), car: null, team: null, drivers: [] },
      ],
      runs: [
        { seats: [{ lane: 0, driver: 7 }], driven: true },
        { seats: [{ lane: 0, driver: 8 }], driven: false },
      ],
      current_run: 1,
      shown_run: 0,
      standings: [],
    };
    expect(qualifyingNow({ qualifying: { ...base.qualifying, plan } }, name)).toEqual(['Dora']);
  });
});

describe('gapLabel', () => {
  it('shows laps or a time behind', () => {
    expect(gapLabel({ kind: 'laps', laps: 2 }, t)).toBe('+2 laps');
    expect(gapLabel({ kind: 'time', ms: 700 }, t)).toBe('+0.700');
    expect(gapLabel(null, t)).toBe('');
  });
});

describe('sessionTitle', () => {
  it('is the session alone outside a race in heats', () => {
    expect(sessionTitle(base, t)).toBe('Lap race · 40 laps');
  });

  it('names the group or driver of a qualifying by turns', () => {
    const plan = {
      entrants: [{ driver: driverRef(7, 'Cleo'), car: null, team: null, drivers: [] }],
      runs: [{ seats: [{ lane: 0, driver: 7 }], driven: false }],
      current_run: 0,
      shown_run: 0,
      standings: [],
    };
    const running = { ...base, kind: 'qualifying', state: 'running' } as const;
    const groups = { ...running, qualifying: { ...base.qualifying, plan } };
    expect(sessionTitle(groups, t)).toBe('Qualifying · 2 min · Group 1 of 1');
    const alone = { ...running, qualifying: { ...base.qualifying, plan, lane: 0 } };
    expect(sessionTitle(alone, t)).toBe('Qualifying · 2 min · Cleo');
  });

  it('adds the heat on show', () => {
    const meeting: Snapshot['meeting'] = {
      format: { format: 'rotation', rotation: 'sequential' },
      order: 'manual',
      qualifying_result: false,
      entrants: [],
      heats: [
        { round: 'heats', seats: [], driven: true },
        { round: 'heats', seats: [], driven: false },
      ],
      current_heat: 1,
      shown_heat: 1,
      standings: [],
      rounds: [],
    };
    expect(sessionTitle({ ...base, state: 'running', meeting }, t)).toBe(
      'Lap race · 40 laps · Heat 2 of 2',
    );
  });
});
