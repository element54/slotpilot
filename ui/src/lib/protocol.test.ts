import { describe, expect, expectTypeOf, it } from 'vitest';
import type { components } from './api-types';
import {
  isRace,
  usesFuel,
  parseServerMessage,
  type ClientMessage,
  type RaceCommand,
  type ServerMessage,
} from './protocol';
import { driverRef } from './testDrivers';

describe('the generated message types', () => {
  type Schemas = components['schemas'];

  it('send commands as the specification describes them', () => {
    expectTypeOf<ClientMessage>().toEqualTypeOf<Schemas['Command']>();
  });

  it('know every message of the service', () => {
    expectTypeOf<ServerMessage['type']>().toEqualTypeOf<
      'snapshot' | 'status' | 'announcements' | 'replay' | 'error' | 'probe' | 'heartbeat'
    >();
  });

  it('keep the commands race control gives by button or key', () => {
    expectTypeOf<RaceCommand>().toEqualTypeOf<
      | 'start'
      | 'pause'
      | 'resume'
      | 'end'
      | 'end_run'
      | 'discard_heat'
      | 'back_to_setup'
      | 'discard'
      | 'restart'
    >();
  });
});

const snapshot = {
  type: 'snapshot',
  state: 'running',
  track: {
    id: 'home',
    name: 'Home',
    lanes: [
      {
        name: null,
        color: '#3b82f6',
        driver: driverRef(7, 'Anna'),
        car: { id: 3, name: 'GT3' },
      },
    ],
  },
  race_profile: { id: 'laps-10', name: '10 laps' },
  mode: { kind: 'laps', laps: 10 },
  elapsed_ms: 8100,
  standings: [
    { lane: 0, laps: 2, last_lap_ms: 4100, best_lap_ms: 4000, finished: false, gap: null },
  ],
};

describe('parseServerMessage', () => {
  it('reads snapshots and errors', () => {
    expect(parseServerMessage(JSON.stringify(snapshot))).toEqual(snapshot);
    expect(parseServerMessage('{"type":"error","code":"not_allowed"}')).toEqual({
      type: 'error',
      code: 'not_allowed',
    });
  });

  it('reads the status', () => {
    const status = {
      type: 'status',
      profiles: { tracks: [{ id: 'home', name: 'Home' }], races: [] },
      recovery: null,
    };
    expect(parseServerMessage(JSON.stringify(status))).toEqual(status);
  });

  it('reads announcements', () => {
    const message = { type: 'announcements', events: [{ kind: 'race_started' }] };
    expect(parseServerMessage(JSON.stringify(message))).toEqual(message);
  });

  it('returns null for anything else', () => {
    expect(parseServerMessage('not json')).toBeNull();
    expect(parseServerMessage('42')).toBeNull();
    expect(parseServerMessage('null')).toBeNull();
    expect(parseServerMessage('{"type":"weather"}')).toBeNull();
    expect(parseServerMessage('{"type":"toString"}')).toBeNull();
  });
});

describe('isRace', () => {
  it('counts races and mini races', () => {
    expect(isRace('race')).toBe(true);
    expect(isRace('mini')).toBe(true);
    expect(isRace('practice')).toBe(false);
    expect(isRace('qualifying')).toBe(false);
  });

  it('knows which kinds use fuel', () => {
    expect((['race', 'mini', 'practice'] as const).every(usesFuel)).toBe(true);
    expect(usesFuel('qualifying')).toBe(false);
  });
});
