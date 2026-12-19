import { describe, expect, it } from 'vitest';
import type { Replay, Snapshot } from './protocol';
import { translate } from './i18n';
import {
  replayControl,
  replayLink,
  replayJumped,
  replayLinkKey,
  replayLinkPosition,
  replayLinkQuery,
  replayMayStart,
  replayMoved,
  replaySocketQuery,
  replaySounds,
  replayTime,
  replayTitle,
  sliderAt,
  sliderRelease,
} from './replay';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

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
    const counting = {
      red: 3,
      counting: true,
      green: false,
      yellow: null,
    } as unknown as Snapshot['start_lights'];
    expect(replayMayStart({ state: 'setup', start_lights: counting })).toBe(false);
  });

  it('tell a jump from playing on', () => {
    expect(replayJumped(1_000, 1_100, 1)).toBe(false);
    expect(replayJumped(1_000, 1_800, 8)).toBe(false);
    expect(replayJumped(1_000, 900, 1)).toBe(true);
    expect(replayJumped(1_000, 30_000, 8)).toBe(true);
  });

  it("keep where a display's own one stands in its link, to go on there after a reload", () => {
    expect(replayLinkQuery(replay())).toEqual(['replay_at=61500', 'replay_speed=4']);
    expect(replayLinkQuery(replay({ speed: 1, paused: true }))).toEqual([
      'replay_at=61500',
      'replay_paused=on',
    ]);
    expect(replayLinkQuery(replay({ at_ms: 0, speed: 1 }))).toEqual([]);
    expect(replayLinkQuery(replay({ scope: 'all' }))).toEqual([]);
    expect(replayLinkQuery(null)).toEqual([]);
    const params = new URLSearchParams('replay=7&replay_at=61500&replay_speed=4&lanes=1');
    const position = replayLinkPosition(params, 7);
    expect(position).toEqual({ result: 7, scope: 'own', at_ms: 61_500, speed: 4, paused: false });
    expect(replaySocketQuery(7, position)).toBe('replay=7&at_ms=61500&speed=4&paused=false');
    expect(replayLinkPosition(new URLSearchParams('replay=7'), 7)).toBeNull();
    expect(replayLinkPosition(new URLSearchParams('replay_at=x'), 7)).toBeNull();
    const odd = new URLSearchParams('replay_at=5&replay_speed=3&replay_paused=on');
    expect(replayLinkPosition(odd, 7)).toMatchObject({ speed: 1, paused: true });
  });

  it('write the link anew every few seconds and at once on a change', () => {
    const key = (change: Partial<Replay>, moves = 0) => replayLinkKey(replay(change), moves);
    expect(key({ at_ms: 61_500 })).toBe(key({ at_ms: 64_900 }));
    expect(key({ at_ms: 61_500 })).not.toBe(key({ at_ms: 65_000 }));
    expect(key({})).not.toBe(key({ paused: true }));
    expect(key({})).not.toBe(key({ speed: 8 }));
    expect(key({})).not.toBe(key({}, 1));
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

  it('jumps to where the slider was let go, also where it began', () => {
    expect(sliderRelease(42.6, 100)).toEqual(replayControl({ atMs: 43 }));
    expect(sliderRelease(250, 100)).toEqual(replayControl({ atMs: 100 }));
    // Not moved, or let go already.
    expect(sliderRelease(null, 100)).toBeNull();
  });

  it('are titled by the kind of run and the track, after the name of the run', () => {
    const snapshot = {
      kind: 'race',
      meeting: null,
      track: { name: 'Home' },
    } as unknown as Snapshot;
    expect(replayTitle(replay({ snapshot, name: null }), t)).toBe('Race · Home');
    expect(replayTitle(replay({ snapshot, name: 'Club race' }), t)).toBe('Club race · Race · Home');
  });
});
