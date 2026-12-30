import { describe, expect, it } from 'vitest';
import {
  darkLamps,
  formatGreenIn,
  isCountingDown,
  lampsShown,
  laneCountdown,
  laneCountdownTones,
  laneStart,
  lightsLabel,
  lightsTone,
  lightsSize,
  startUnderWay,
  StartTones,
  type LaneCountdownSource,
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

describe('startUnderWay', () => {
  it('is from the countdown until the green is off', () => {
    expect(startUnderWay(red(3))).toBe(true);
    // Still dark, before the first red.
    expect(startUnderWay({ ...red(0), counting: true })).toBe(true);
    expect(startUnderWay(green)).toBe(true);
  });

  it('is not in a pause, with dark lights or without any', () => {
    expect(startUnderWay(yellow)).toBe(false);
    expect(startUnderWay({ ...red(0), counting: false })).toBe(false);
    expect(startUnderWay(null)).toBe(false);
    expect(startUnderWay(undefined)).toBe(false);
  });
});

describe('lampsShown', () => {
  it('lights the red pods of five-light start lights one by one, then all green', () => {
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
    // Five-light start lights after a start called off: nothing lit, no
    // countdown.
    expect(lampsShown(lights({ false_starts: [1] }))).toBeNull();
    expect(lampsShown(lights({ mode: 'traffic_light', false_starts: [0] }))).toBeNull();
    expect(lampsShown(lights({ mode: 'le_mans', false_starts: [0] }))).toBeNull();
  });
});

describe('darkLamps', () => {
  it('has the lamps of each start mode, none lit', () => {
    expect(darkLamps('f1')).toEqual({ kind: 'f1', pods: ['off', 'off', 'off', 'off', 'off'] });
    expect(darkLamps('traffic_light')).toEqual({
      kind: 'traffic_light',
      red: 'off',
      yellow: 'off',
      green: 'off',
    });
    for (const mode of ['drag_sportsman', 'drag_pro'] as const) {
      expect(darkLamps(mode)).toEqual({
        kind: 'drag_tree',
        ambers: ['off', 'off', 'off'],
        green: 'off',
        red: 'off',
      });
    }
    for (const mode of ['le_mans', 'race_control'] as const) {
      expect(darkLamps(mode)).toEqual({ kind: 'single', lamp: 'off' });
    }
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
    greenIn: (number | undefined)[] = [],
  ): Source => ({
    start_lights: shown,
    state: 'running',
    elapsed_ms,
    standings: standings.map((standing, lane) => ({ lane, ...standing })),
    track: { lanes: greenIn.map((green_in_ms) => ({ green_in_ms })) },
  });

  it('marks the lanes of a false start red', () => {
    const shown = source(lights({ counting: true, step: 2, red: 2, false_starts: [0, 2] }));
    expect(laneStart(shown, 0)).toEqual({ falseStart: true, greenInMs: null, reaction: null });
    expect(laneStart(shown, 2)).toEqual({ falseStart: true, greenInMs: null, reaction: null });
    expect(laneStart(shown, 1)).toBeNull();
    // Of the driver who drove on it, in a qualifying one at a time.
    const other = lights({ counting: true, step: 2, false_starts: [0], false_start_rows: [1] });
    expect(laneStart(source(other), 0)).toBeNull();
    expect(laneStart(source(other), 1)?.falseStart).toBe(true);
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
    expect(at(412)).toEqual({
      falseStart: false,
      greenInMs: null,
      reaction: { ms: 412, best: false },
    });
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
      { falseStart: true, greenInMs: null, reaction: { ms: 200, best: false } },
    );
  });

  it('tells before a start who is ready, unless the lane shows more', () => {
    const ready = { lanes: [0, 1], ready: [1], required: false };
    const asked = { ...(source(null) as NonNullable<Source>), state: 'setup' as const, ready };
    expect(laneStart(asked, 0)).toEqual({
      falseStart: false,
      greenInMs: null,
      reaction: null,
      ready: 'waiting',
    });
    expect(laneStart(asked, 1)?.ready).toBe('ready');
    expect(laneStart(asked, 2)).toBeNull();
    const shown = lights({ counting: true, step: 2, red: 2, false_starts: [0] });
    expect(laneStart({ ...asked, start_lights: shown }, 0)?.ready).toBeUndefined();
  });

  it('tells who is ready only before the first start, not between heats', () => {
    // Between heats the views still show the heat driven last, while the
    // lanes asked are those of the next: only race control lists them.
    const ready = { lanes: [0, 1], ready: [1], required: false };
    const between = { ...(source(null) as NonNullable<Source>), state: 'between_runs' as const };
    expect(laneStart({ ...between, ready }, 0)).toBeNull();
    expect(laneStart({ ...between, ready }, 1)).toBeNull();
  });

  it('counts down to the own green of a lane in a pursuit race', () => {
    const waiting = source(green, 1_000, [], [undefined, 3_200, undefined]);
    expect(laneStart(waiting, 1)).toEqual({ falseStart: false, greenInMs: 3_200, reaction: null });
    // Lanes that started with the first green, and lanes beyond the track.
    expect(laneStart(waiting, 0)).toBeNull();
    expect(laneStart(waiting, 2)).toBeNull();
    expect(laneStart(waiting, 5)).toBeNull();
    // Held during a pause, with the yellow of the pause.
    expect(laneStart(source(yellow, 1_000, [], [undefined, 3_200]), 1)?.greenInMs).toBe(3_200);
  });

  it('shows a false start before the countdown of the same lane', () => {
    const shown = lights({ green: true, false_starts: [1] });
    expect(laneStart(source(shown, 1_000, [], [undefined, 2_000]), 1)).toEqual({
      falseStart: true,
      greenInMs: 2_000,
      reaction: null,
    });
  });
});

describe('laneCountdown', () => {
  const lanes = (greenIn: (number | undefined)[]) => ({
    track: { lanes: greenIn.map((green_in_ms) => ({ green_in_ms })) },
  });

  it("marks only a lane's countdown to its own green, as the race views do", () => {
    const waiting = lanes([undefined, 3_200]);
    expect(laneCountdown(waiting, 1)).toEqual({
      falseStart: false,
      greenInMs: 3_200,
      reaction: null,
    });
    expect(laneCountdown(waiting, 0)).toBeNull();
    expect(laneCountdown(waiting, 4)).toBeNull();
    expect(laneCountdown(null, 1)).toBeNull();
  });
});

describe('formatGreenIn', () => {
  it('writes the time left to a green in tenths, rounded up', () => {
    expect(formatGreenIn(3_200)).toBe('3.2');
    expect(formatGreenIn(3_201)).toBe('3.3');
    expect(formatGreenIn(1)).toBe('0.1');
    expect(formatGreenIn(25_000)).toBe('25.0');
    expect(formatGreenIn(59_950)).toBe('1:00.0');
    expect(formatGreenIn(65_300)).toBe('1:05.3');
  });
});

describe('laneCountdownTones', () => {
  const at = (
    greenIn: (number | undefined)[],
    state: LaneCountdownSource['state'] = 'running',
  ): LaneCountdownSource => ({
    state,
    track: { lanes: greenIn.map((green_in_ms) => ({ green_in_ms })) },
  });
  const all = [0, 1, 2];

  it('beeps once a second in the last 3 s of a lane', () => {
    expect(laneCountdownTones(at([undefined, 4_100]), at([undefined, 4_000]), all)).toEqual([]);
    // At 3 s left, 2 s and 1 s.
    expect(laneCountdownTones(at([undefined, 3_100]), at([undefined, 3_000]), all)).toEqual([
      'step',
    ]);
    expect(laneCountdownTones(at([undefined, 3_000]), at([undefined, 2_900]), all)).toEqual([]);
    expect(laneCountdownTones(at([undefined, 3_050]), at([undefined, 2_950]), all)).toEqual([
      'step',
    ]);
    expect(laneCountdownTones(at([undefined, 2_950]), at([undefined, 2_850]), all)).toEqual([]);
    expect(laneCountdownTones(at([undefined, 2_050]), at([undefined, 1_950]), all)).toEqual([
      'step',
    ]);
    expect(laneCountdownTones(at([undefined, 1_050]), at([undefined, 950]), all)).toEqual(['step']);
    expect(laneCountdownTones(at([undefined, 950]), at([undefined, 850]), all)).toEqual([]);
  });

  it('sounds the start of a lane at its own green', () => {
    expect(laneCountdownTones(at([undefined, 50]), at([]), all)).toEqual(['go']);
    // Not when the run ends or is thrown away before it.
    expect(laneCountdownTones(at([undefined, 50]), at([], 'over'), all)).toEqual([]);
    expect(laneCountdownTones(at([undefined, 50]), at([], 'setup'), all)).toEqual([]);
    // Not for a countdown far from its end, gone with a run thrown away.
    expect(laneCountdownTones(at([undefined, 20_000]), at([]), all)).toEqual([]);
  });

  it('holds still during a pause and goes on after it', () => {
    expect(
      laneCountdownTones(at([undefined, 2_500]), at([undefined, 2_500], 'paused'), all),
    ).toEqual([]);
    expect(
      laneCountdownTones(at([undefined, 2_500], 'paused'), at([undefined, 2_500], 'paused'), all),
    ).toEqual([]);
    expect(
      laneCountdownTones(at([undefined, 2_500], 'paused'), at([undefined, 2_400]), all),
    ).toEqual([]);
    expect(
      laneCountdownTones(at([undefined, 2_050], 'paused'), at([undefined, 1_950]), all),
    ).toEqual(['step']);
  });

  it('beeps a lane that starts its countdown within its last 3 s', () => {
    // The first green, with a lane 2.5 s behind.
    expect(laneCountdownTones(at([]), at([undefined, 2_500]), all)).toEqual(['step']);
    expect(laneCountdownTones(at([]), at([undefined, 3_500]), all)).toEqual([]);
  });

  it('beeps once for a missed snapshot, never for a countdown going up', () => {
    expect(laneCountdownTones(at([undefined, 2_950]), at([undefined, 1_000]), all)).toEqual([
      'step',
    ]);
    expect(laneCountdownTones(at([undefined, 500]), at([undefined, 2_500]), all)).toEqual([]);
  });

  it('beeps for each lane shown, only for those', () => {
    const before = at([3_050, 2_050, 8_000]);
    const now = at([2_950, 1_950, 7_900]);
    expect(laneCountdownTones(before, now, all)).toEqual(['step', 'step']);
    expect(laneCountdownTones(before, now, [1, 2])).toEqual(['step']);
    expect(laneCountdownTones(before, now, [2])).toEqual([]);
    expect(laneCountdownTones(at([50, 1_050]), at([undefined, 950]), all)).toEqual(['go', 'step']);
  });

  it('stays silent without a snapshot before', () => {
    expect(laneCountdownTones(null, at([undefined, 2_500]), all)).toEqual([]);
  });
});

describe('StartTones', () => {
  const at = (
    start_lights: StartLights | null,
    greenIn: (number | undefined)[] = [],
    state: LaneCountdownSource['state'] = 'running',
  ) => ({
    state,
    start_lights,
    track: { lanes: greenIn.map((green_in_ms) => ({ green_in_ms })) },
  });
  const all = [0, 1];

  it('plays nothing for the first snapshot, then the changes since the one before', () => {
    const tones = new StartTones();
    expect(tones.next(at(red(2)), all)).toEqual(new Set());
    expect(tones.next(at(red(3)), all)).toEqual(new Set(['step']));
    expect(tones.next(at(green), all)).toEqual(new Set(['go']));
    expect(tones.next(at(green), all)).toEqual(new Set());
  });

  it('plays a tone alike of the lights and a lane once', () => {
    const tones = new StartTones();
    tones.next(at(red(1), [undefined, 3_100]), all);
    expect(tones.next(at(red(2), [undefined, 2_900]), all)).toEqual(new Set(['step']));
  });

  it('plays nothing late after a lost connection: the next snapshot counts as the first', () => {
    const tones = new StartTones();
    tones.next(at(red(3), [undefined, 3_100]), all);
    // The connection is lost during the countdown and back after green.
    tones.forget();
    expect(tones.next(at(green, [undefined, 500]), all)).toEqual(new Set());
    expect(tones.next(at(green, [undefined, 400]), all)).toEqual(new Set());
  });
});
