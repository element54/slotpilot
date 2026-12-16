import { describe, expect, it } from 'vitest';
import type { Replay, Snapshot } from './protocol';
import {
  replayControl,
  replayLink,
  replayJumped,
  replayMayStart,
  replayMoved,
  replaySocketQuery,
  replaySounds,
  replayTime,
  sliderAt,
} from './replay';

const replay = (change: Partial<Replay> = {}): Replay =>
  ({
    result: 7,
    scope: 'own',
    at_ms: 61_500,
    length_ms: 300_000,
    speed: 4,
    paused: false,
    parts: [0],
    snapshot: {} as Replay['snapshot'],
    ...change,
  }) as Replay;

describe('replays', () => {
  it('read the result a link replays', () => {
    expect(replayLink(new URLSearchParams('replay=12&lanes=1'))).toBe(12);
    expect(replayLink(new URLSearchParams('lanes=1'))).toBeNull();
    expect(replayLink(new URLSearchParams('replay=abc'))).toBeNull();
  });

  it('go on where they stood when the connection comes back', () => {
    expect(replaySocketQuery(7, null)).toBe('replay=7');
    expect(replaySocketQuery(7, replay())).toBe('replay=7&at_ms=61500&speed=4&paused=false');
    // Not from another result, nor from the replay on every display.
    expect(replaySocketQuery(8, replay())).toBe('replay=8');
    expect(replaySocketQuery(7, replay({ scope: 'all' }))).toBe('replay=7');
  });

  it('sound only at the speed of the run', () => {
    expect(replaySounds(null)).toBe(true);
    expect(replaySounds(replay({ speed: 1 }))).toBe(true);
    expect(replaySounds(replay({ speed: 2 }))).toBe(false);
  });

  it('play on every display only while no run is under way', () => {
    expect(replayMayStart(null)).toBe(false);
    expect(replayMayStart({ state: 'setup', start_lights: null })).toBe(true);
    expect(replayMayStart({ state: 'over', start_lights: null })).toBe(true);
    expect(replayMayStart({ state: 'running', start_lights: null })).toBe(false);
    expect(replayMayStart({ state: 'between_runs', start_lights: null })).toBe(false);
    const counting = { red: 3, green: false, yellow: null } as unknown as Snapshot['start_lights'];
    expect(replayMayStart({ state: 'setup', start_lights: counting })).toBe(false);
  });

  it('tell a jump from playing on', () => {
    expect(replayJumped(1_000, 1_100, 1)).toBe(false);
    expect(replayJumped(1_000, 1_800, 8)).toBe(false);
    expect(replayJumped(1_000, 900, 1)).toBe(true);
    expect(replayJumped(1_000, 30_000, 8)).toBe(true);
  });

  it('tell when the replay shown moved otherwise than by playing on', () => {
    expect(replayMoved(null, null)).toBe(false);
    expect(replayMoved(null, replay())).toBe(true);
    expect(replayMoved(replay(), null)).toBe(true);
    expect(replayMoved(replay(), replay({ at_ms: 61_900 }))).toBe(false);
    expect(replayMoved(replay(), replay({ at_ms: 1_000 }))).toBe(true);
    expect(replayMoved(replay(), replay({ result: 8 }))).toBe(true);
    expect(replayMoved(replay(), replay({ scope: 'all' }))).toBe(true);
  });

  it('steer with what changes', () => {
    expect(replayControl({ speed: 8 })).toEqual({
      type: 'replay_control',
      speed: 8,
      paused: undefined,
      at_ms: undefined,
    });
    expect(replayControl({ atMs: 1_000, paused: true })).toMatchObject({
      at_ms: 1_000,
      paused: true,
    });
  });

  it('show times and keep the slider within the replay', () => {
    expect(replayTime(61_500)).toBe('01:01');
    expect(replayTime(3_723_000)).toBe('1:02:03');
    expect(sliderAt(-5, 100)).toBe(0);
    expect(sliderAt(250.4, 100)).toBe(100);
    expect(sliderAt(42.6, 100)).toBe(43);
  });
});
