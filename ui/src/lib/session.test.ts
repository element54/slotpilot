import { describe, expect, it } from 'vitest';
import { translate } from './i18n';
import type { Snapshot } from './protocol';
import { gapLabel, sessionLabel, sessionTitle } from './session';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const base: Snapshot = {
  type: 'snapshot',
  kind: 'race',
  state: 'setup',
  track: { id: 't', name: 'Track', lanes: [], power_relays: true, chaos_buttons: true },
  race_profile: { id: 'r', name: 'Race' },
  mini: { length: { kind: 'laps', laps: 10 }, fuel_per_lap: null, start_lights: true },
  mode: { kind: 'laps', laps: 40 },
  fuel: false,
  elapsed_ms: 0,
  standings: [],
  profiles: { tracks: [], races: [] },
  practice: { ranking: 'best_lap', time_limit_ms: null },
  qualifying: { length: { kind: 'time', duration_ms: 120_000 }, lane: null, run: [] },
  meeting: null,
  recovery: null,
  start_lights: null,
  track_power: true,
  controller: null,
  speech: null,
  penalties: [],
  penalty_rules: {
    catalog: [],
    stop_and_go: { stand_ms: 5000, within_laps: 3, replacement_ms: 20000 },
  },
  chaos_switches: [],
  corrections: [],
  podium: null,
};

describe('sessionLabel', () => {
  it('names the race with its length', () => {
    expect(sessionLabel(base, t)).toBe('Lap race · 40 laps');
    expect(sessionLabel({ ...base, mode: { kind: 'time', duration_ms: 600_000 } }, t)).toBe(
      'Time race · 10 min',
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

  it('names practice and qualifying', () => {
    expect(sessionLabel({ ...base, kind: 'practice' }, t)).toBe('Practice · open');
    expect(sessionLabel({ ...base, kind: 'qualifying' }, t)).toBe('Qualifying · 2 min');
    const oneAtATime = { ...base.qualifying, lane: 0 };
    expect(sessionLabel({ ...base, kind: 'qualifying', qualifying: oneAtATime }, t)).toBe(
      'Qualifying · 2 min · one at a time on lane 1',
    );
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
      standings: [],
      rounds: [],
    };
    expect(sessionTitle({ ...base, state: 'running', meeting }, t)).toBe(
      'Lap race · 40 laps · Heat 2 of 2',
    );
  });
});
