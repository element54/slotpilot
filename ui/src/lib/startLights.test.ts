import { describe, expect, it } from 'vitest';
import {
  isCountingDown,
  lampsShown,
  laneStart,
  lightsLabel,
  lightsTone,
  lightsSize,
} from './startLights';
import type { StartLights } from './protocol';

const lights = (shown: Partial<StartLights>): StartLights => ({
  mode: 'f1',
  counting: false,
  step: 0,
  red: 0,
  green: false,
  yellow: false,
  ambers: 0,
  false_starts: [],
  ...shown,
});
const red = (count: number): StartLights => lights({ counting: true, step: count, red: count });
const green = lights({ green: true });
const yellow = lights({ yellow: true });

describe('start lights', () => {
  it('count down while the service says so, also while all are dark', () => {
    expect(isCountingDown(null)).toBe(false);
    expect(isCountingDown(red(1))).toBe(true);
    expect(isCountingDown(lights({ mode: 'le_mans', counting: true }))).toBe(true);
    expect(isCountingDown(green)).toBe(false);
    expect(isCountingDown(yellow)).toBe(false);
    // A drag tree's red after a false start called off is no countdown.
    expect(isCountingDown(lights({ mode: 'drag_pro', red: 1, false_starts: [0] }))).toBe(false);
  });

  it('beep for every step of the countdown', () => {
    expect(lightsTone(null, red(1))).toBe('step');
    expect(lightsTone(red(1), red(2))).toBe('step');
    expect(lightsTone(red(5), red(5))).toBeNull();
    // Two lights at once after a missed update: one beep.
    expect(lightsTone(red(2), red(4))).toBe('step');
    const amber = (step: number) =>
      lights({ mode: 'drag_sportsman', counting: true, step, ambers: 1 << (step - 1) });
    expect(lightsTone(lights({ mode: 'drag_sportsman', counting: true }), amber(1))).toBe('step');
    expect(lightsTone(amber(1), amber(2))).toBe('step');
  });

  it('beep the three steps of a traffic light and sound its green', () => {
    const traffic = (step: number) =>
      lights({ mode: 'traffic_light', counting: true, step, red: 1, ambers: step > 1 ? 1 : 0 });
    expect(lightsTone(null, traffic(1))).toBe('step');
    expect(lightsTone(traffic(1), traffic(2))).toBe('step');
    expect(lightsTone(traffic(2), traffic(3))).toBe('step');
    expect(lightsTone(traffic(3), lights({ mode: 'traffic_light', green: true }))).toBe('go');
  });

  it('beep once for the ambers of a drag tree Pro, not for its dark wait', () => {
    const hold = lights({ mode: 'drag_pro', counting: true });
    expect(lightsTone(null, hold)).toBeNull();
    const ambers = lights({ mode: 'drag_pro', counting: true, step: 1, ambers: 0b111 });
    expect(lightsTone(hold, ambers)).toBe('step');
    expect(lightsTone(ambers, lights({ mode: 'drag_pro', green: true }))).toBe('go');
  });

  it('sound the start when the countdown ends in green', () => {
    expect(lightsTone(red(5), green)).toBe('go');
    expect(lightsTone(red(5), null)).toBeNull();
    expect(lightsTone(green, green)).toBeNull();
    // A view that joins after the start does not sound it.
    expect(lightsTone(null, green)).toBeNull();
  });

  it('sound a loud signal of its own for a Le Mans start', () => {
    const ready = lights({ mode: 'le_mans', counting: true });
    expect(lightsTone(null, ready)).toBeNull();
    expect(lightsTone(ready, lights({ mode: 'le_mans', green: true }))).toBe('le_mans');
  });

  it('sound the start by race control, which has no countdown', () => {
    const go = lights({ mode: 'race_control', green: true });
    expect(lightsTone(null, go)).toBe('go');
    // Resumed from a pause.
    expect(lightsTone(lights({ mode: 'race_control', yellow: true }), go)).toBe('go');
    expect(lightsTone(go, go)).toBeNull();
  });

  it('stay silent for a pause', () => {
    expect(lightsTone(null, yellow)).toBeNull();
    expect(lightsTone(red(3), yellow)).toBeNull();
  });
});

describe('lightsSize', () => {
  it('shows the countdown and green big on the whole screen', () => {
    expect(lightsSize(red(3))).toBe('large');
    expect(lightsSize(green)).toBe('large');
  });

  it('keeps yellow during a pause small, so the standings stay readable', () => {
    expect(lightsSize(yellow)).toBe('compact');
  });
});

describe('lampsShown', () => {
  it('lights the red pods of Formula 1 lights one by one, then all green', () => {
    expect(lampsShown(red(2))).toEqual({
      kind: 'f1',
      pods: ['red', 'red', 'off', 'off', 'off'],
    });
    expect(lampsShown(green)).toEqual({ kind: 'f1', pods: Array(5).fill('green') });
    expect(lampsShown(yellow)).toEqual({ kind: 'f1', pods: Array(5).fill('pause') });
  });

  it('shows a traffic light red, then red and yellow, then green', () => {
    const traffic = (shown: Partial<StartLights>) =>
      lampsShown(lights({ mode: 'traffic_light', ...shown }));
    expect(traffic({ counting: true, step: 1, red: 1 })).toEqual({
      kind: 'traffic_light',
      red: 'red',
      yellow: 'off',
      green: 'off',
    });
    for (const step of [2, 3]) {
      expect(traffic({ counting: true, step, red: 1, ambers: 1 })).toEqual({
        kind: 'traffic_light',
        red: 'red',
        yellow: 'yellow',
        green: 'off',
      });
    }
    expect(traffic({ green: true })).toEqual({
      kind: 'traffic_light',
      red: 'off',
      yellow: 'off',
      green: 'green',
    });
    expect(traffic({ yellow: true })).toEqual({
      kind: 'traffic_light',
      red: 'off',
      yellow: 'pause',
      green: 'off',
    });
  });

  it('shows a drag tree dark while it holds, then its ambers', () => {
    const tree = (shown: Partial<StartLights>) =>
      lampsShown(lights({ mode: 'drag_sportsman', ...shown }));
    expect(tree({ counting: true })).toEqual({
      kind: 'drag_tree',
      ambers: ['off', 'off', 'off'],
      green: 'off',
      red: 'off',
    });
    // Sportsman: one amber at a time.
    expect(tree({ counting: true, step: 2, ambers: 0b010 })).toEqual({
      kind: 'drag_tree',
      ambers: ['off', 'yellow', 'off'],
      green: 'off',
      red: 'off',
    });
    // Pro: all three.
    expect(
      lampsShown(lights({ mode: 'drag_pro', counting: true, step: 1, ambers: 0b111 })),
    ).toEqual({
      kind: 'drag_tree',
      ambers: ['yellow', 'yellow', 'yellow'],
      green: 'off',
      red: 'off',
    });
    expect(tree({ green: true })).toMatchObject({ green: 'green', red: 'off' });
  });

  it('shows the red of a drag tree for a false start, also once the start is called off', () => {
    expect(
      lampsShown(
        lights({
          mode: 'drag_pro',
          counting: true,
          step: 1,
          ambers: 0b111,
          red: 1,
          false_starts: [2],
        }),
      ),
    ).toMatchObject({ kind: 'drag_tree', red: 'red' });
    expect(lampsShown(lights({ mode: 'drag_pro', red: 1, false_starts: [2] }))).toEqual({
      kind: 'drag_tree',
      ambers: ['off', 'off', 'off'],
      green: 'off',
      red: 'red',
    });
  });

  it('shows the pause on the light of the mode: all three ambers of a drag tree', () => {
    expect(lampsShown(lights({ mode: 'drag_pro', yellow: true }))).toEqual({
      kind: 'drag_tree',
      ambers: ['pause', 'pause', 'pause'],
      green: 'off',
      red: 'off',
    });
    expect(lampsShown(lights({ mode: 'race_control', yellow: true }))).toEqual({
      kind: 'single',
      lamp: 'pause',
    });
  });

  it('shows one green lamp for a start by race control', () => {
    expect(lampsShown(lights({ mode: 'race_control', green: true }))).toEqual({
      kind: 'single',
      lamp: 'green',
    });
  });

  it('says "Ready" while the drivers of a Le Mans start get ready, then shows green', () => {
    expect(lampsShown(lights({ mode: 'le_mans', counting: true }))).toEqual({ kind: 'ready' });
    expect(lampsShown(lights({ mode: 'le_mans', green: true }))).toEqual({
      kind: 'single',
      lamp: 'green',
    });
  });

  it('shows nothing when only the lanes of a false start show red', () => {
    // Formula 1 lights after a start called off: nothing lit, no countdown.
    expect(lampsShown(lights({ false_starts: [1] }))).toBeNull();
    expect(lampsShown(lights({ mode: 'traffic_light', false_starts: [0] }))).toBeNull();
    expect(lampsShown(lights({ mode: 'le_mans', false_starts: [0] }))).toBeNull();
  });
});

describe('lightsLabel', () => {
  const label = (shown: Partial<StartLights>) => lightsLabel(lights(shown));

  it('names what the light of the mode shows', () => {
    expect(label({ counting: true, step: 3, red: 3 })).toEqual({
      key: 'lights.countdown',
      params: { red: 3 },
    });
    expect(label({ mode: 'traffic_light', counting: true, step: 1, red: 1 })).toEqual({
      key: 'lights.traffic_red',
    });
    expect(label({ mode: 'traffic_light', counting: true, step: 2, red: 1, ambers: 1 })).toEqual({
      key: 'lights.traffic_red_yellow',
    });
    expect(label({ mode: 'drag_sportsman', counting: true })).toEqual({ key: 'lights.wait' });
    expect(label({ mode: 'drag_sportsman', counting: true, step: 2, ambers: 0b010 })).toEqual({
      key: 'lights.amber',
      params: { number: 2 },
    });
    expect(label({ mode: 'drag_pro', counting: true, step: 1, ambers: 0b111 })).toEqual({
      key: 'lights.ambers',
    });
    expect(label({ mode: 'le_mans', counting: true })).toEqual({ key: 'lights.ready' });
  });

  it('names the start, the pause and the red of a false start in every mode', () => {
    expect(label({ mode: 'race_control', green: true })).toEqual({ key: 'lights.go' });
    expect(label({ mode: 'drag_pro', yellow: true })).toEqual({ key: 'lights.paused' });
    expect(label({ mode: 'drag_pro', red: 1, false_starts: [0] })).toEqual({
      key: 'lights.false_start',
    });
    // A traffic light's red is no false start.
    expect(
      label({ mode: 'traffic_light', counting: true, step: 1, red: 1, false_starts: [0] }),
    ).toEqual({
      key: 'lights.traffic_red',
    });
  });
});

describe('laneStart', () => {
  type Source = Parameters<typeof laneStart>[0];
  type Reacted = Partial<NonNullable<Source>['standings'][number]>;
  const source = (
    shown: StartLights | null,
    elapsed_ms = 0,
    standings: Reacted[] = [],
  ): Source => ({
    start_lights: shown,
    elapsed_ms,
    standings: standings.map((standing, lane) => ({ lane, ...standing })),
  });

  it('marks the lanes of a false start red', () => {
    const shown = source(lights({ counting: true, step: 2, red: 2, false_starts: [0, 2] }));
    expect(laneStart(shown, 0)).toEqual({ falseStart: true, reaction: null });
    expect(laneStart(shown, 2)).toEqual({ falseStart: true, reaction: null });
    expect(laneStart(shown, 1)).toBeNull();
  });

  it('marks nothing without start lights, a false start or a reaction', () => {
    expect(laneStart(null, 0)).toBeNull();
    expect(laneStart(undefined, 0)).toBeNull();
    expect(laneStart(source(null), 0)).toBeNull();
    expect(laneStart(source(red(3)), 0)).toBeNull();
    // A driver yet to react, or of an earlier start (no time it was shown).
    expect(laneStart(source(green, 1_000, [{}, { reaction_ms: 412 }]), 0)).toBeNull();
    expect(laneStart(source(green, 1_000, [{}, { reaction_ms: 412 }]), 1)).toBeNull();
  });

  it('shows a reaction for 5 s from when the driver reacted', () => {
    const reacted = [{ reaction_ms: 412, reaction_at_ms: 412 }];
    const at = (elapsed: number) => laneStart(source(green, elapsed, reacted), 0);
    expect(at(412)).toEqual({ falseStart: false, reaction: { ms: 412, best: false } });
    expect(at(5_411)?.reaction).toEqual({ ms: 412, best: false });
    expect(at(5_412)).toBeNull();
    expect(at(20_000)).toBeNull();
    // The race clock of an earlier snapshot, before the reaction.
    expect(at(300)).toBeNull();
    // Also once the green has gone out.
    expect(laneStart(source(null, 2_000, reacted), 0)?.reaction).toEqual({ ms: 412, best: false });
  });

  it('highlights the best reaction', () => {
    const reacted = [
      { reaction_ms: 412, reaction_at_ms: 412, best_reaction: true },
      { reaction_ms: 530, reaction_at_ms: 530 },
    ];
    expect(laneStart(source(green, 1_000, reacted), 0)?.reaction).toEqual({ ms: 412, best: true });
    expect(laneStart(source(green, 1_000, reacted), 1)?.reaction).toEqual({ ms: 530, best: false });
  });

  it('shows the false start and the reaction of the same lane together', () => {
    const shown = lights({ green: true, false_starts: [0] });
    expect(laneStart(source(shown, 1_000, [{ reaction_ms: 200, reaction_at_ms: 200 }]), 0)).toEqual(
      { falseStart: true, reaction: { ms: 200, best: false } },
    );
  });
});
