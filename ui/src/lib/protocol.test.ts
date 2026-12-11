import { describe, expect, expectTypeOf, it } from 'vitest';
import type { components } from './api-types';
import { isRace, parseServerMessage, type ClientMessage } from './protocol';

describe('ClientMessage', () => {
  type Command = components['schemas']['Command'];

  it('is a command the specification describes', () => {
    expectTypeOf<ClientMessage>().toExtend<Command>();
  });

  it('has every kind of command the specification describes', () => {
    expectTypeOf<ClientMessage['type']>().toEqualTypeOf<Command['type']>();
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
        driver: { id: 7, name: 'Anna', short_name: 'ANN', spoken_name: null, photo: null },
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
  });
});

describe('isRace', () => {
  it('counts races and mini races', () => {
    expect(isRace('race')).toBe(true);
    expect(isRace('mini')).toBe(true);
    expect(isRace('practice')).toBe(false);
    expect(isRace('qualifying')).toBe(false);
  });
});
