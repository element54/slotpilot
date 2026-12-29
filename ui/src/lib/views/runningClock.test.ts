import { describe, expect, it } from 'vitest';
import { snapshot } from '../blocks/testing';
import { formatRaceClock } from '../format';
import type { Snapshot } from '../protocol';
import { clockText, raceClock } from './clock';
import { ClockDisplay, clockReading, RunningClock, type ClockEnv } from './runningClock';
import type { ViewReplay } from './viewApi';

const FRAME_MS = 1_000 / 60;

/** A race with the race clock running at `elapsed_ms`, with `change` made. */
const running = (elapsed_ms: number, change: Partial<Snapshot> = {}) =>
  snapshot({ elapsed_ms, race_clock_running: true, ...change });

/** A snapshot and when it reaches the browser. */
interface Arrival {
  at: number;
  snapshot: Snapshot;
  replay?: ViewReplay;
}

/** What the clock shows at each frame up to `until`, fed with `arrivals`. */
function play(arrivals: Arrival[], until: number): { at: number; ms: number }[] {
  const clock = new RunningClock();
  const shown: { at: number; ms: number }[] = [];
  let next = 0;
  for (let at = arrivals[0].at; at <= until; at += FRAME_MS) {
    while (next < arrivals.length && arrivals[next].at <= at) {
      const { snapshot, replay } = arrivals[next];
      clock.take(clockReading(snapshot, replay ?? null), arrivals[next].at);
      next += 1;
    }
    shown.push({ at, ms: clock.at(at) });
  }
  return shown;
}

const tenth = (ms: number) => Math.floor(ms / 100);

/** The tenths shown one after the other, each as often as it came anew. */
const tenths = (shown: { ms: number }[]) =>
  shown.map(({ ms }) => tenth(ms)).filter((each, index, all) => each !== all[index - 1]);

/** Whether every tenth came once and in order. */
function expectEveryTenth(shown: { ms: number }[]) {
  const seen = tenths(shown);
  expect(seen).toEqual(seen.map((_, index) => seen[0] + index));
}

/** Pseudo-random numbers from 0 to 1, the same in every run. */
function numbers(seed: number) {
  let state = seed;
  return () => {
    state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
    return state / 2_147_483_648;
  };
}

/** Snapshots taken every 100 ms from the race clock `from` on, each held
 * up by what `delay` says but never overtaking one before it. */
function sent(count: number, delay: (index: number) => number, from = 1_000): Arrival[] {
  let last = 0;
  return Array.from({ length: count }, (_, index) => {
    last = Math.max(last, index * 100 + delay(index));
    return { at: last, snapshot: running(from + index * 100) };
  });
}

describe('RunningClock', () => {
  it('shows every tenth once and in order with snapshots that come unevenly', () => {
    for (const seed of [1, 2, 3, 4, 5]) {
      const random = numbers(seed);
      const shown = play(
        sent(200, () => random() * 180),
        20_000,
      );
      expectEveryTenth(shown);
      expect(tenths(shown).length).toBeGreaterThan(195);
    }
  });

  it('shows every tenth once and in order with snapshots that come in bunches', () => {
    // Held up until every fourth: four at once, then none for 400 ms.
    const shown = play(
      sent(100, (index) => (3 - (index % 4)) * 100),
      10_000,
    );
    expectEveryTenth(shown);
  });

  it('shows every tenth once of a race clock that moves in coarse steps', () => {
    const arrivals = Array.from({ length: 100 }, (_, index) => ({
      at: index * 100,
      snapshot: running(Math.floor((index * 100) / 250) * 250),
    }));
    expectEveryTenth(play(arrivals, 9_900));
  });

  it('never goes backwards and stays close to the race clock over a held up snapshot', () => {
    const shown = play(
      sent(100, (index) => (index >= 40 && index < 48 ? (48 - index) * 100 : 0)),
      9_900,
    );
    expectEveryTenth(shown);
    for (const { at, ms } of shown) expect(Math.abs(ms - (1_000 + at))).toBeLessThan(20);
  });

  it('slows down, never turning back, when every snapshot begins to come late', () => {
    const shown = play(
      sent(200, (index) => (index < 50 ? 0 : 700)),
      19_000,
    );
    expectEveryTenth(shown);
    const last = shown[shown.length - 1];
    expect(Math.abs(last.ms - (300 + last.at))).toBeLessThan(5);
  });

  it('eases a small error away without a jump', () => {
    // The first snapshot was held up by 200 ms, the others were not.
    const shown = play(
      sent(60, (index) => (index === 0 ? 200 : 0)).map((each, index) => ({
        ...each,
        at: index === 0 ? 200 : each.at + 200,
        snapshot: running(index === 0 ? 1_000 : 1_200 + index * 100),
      })),
      6_000,
    );
    expectEveryTenth(shown);
    const last = shown[shown.length - 1];
    expect(Math.abs(last.ms - (1_000 + last.at))).toBeLessThan(5);
  });

  it('jumps to a race clock far ahead', () => {
    const clock = new RunningClock();
    clock.take(clockReading(running(1_000), null), 0);
    clock.take(clockReading(running(5_100), null), 100);
    expect(clock.at(100)).toBe(5_100);
  });

  it('jumps on a new run and on a new heat', () => {
    const heat = (current_heat: number) =>
      ({ current_heat, heats: [] }) as unknown as Snapshot['meeting'];
    const clock = new RunningClock();
    clock.take(clockReading(running(60_000, { meeting: heat(0) }), null), 0);
    clock.take(clockReading(running(20, { meeting: heat(0) }), null), 100);
    expect(clock.at(100)).toBe(20);
    // Even if the clocks of the two are close.
    clock.take(clockReading(running(10, { meeting: heat(1) }), null), 200);
    expect(clock.at(200)).toBe(10);
  });

  it('jumps back and ahead with a replay', () => {
    const replay = { paused: false, speed: 1 };
    const clock = new RunningClock();
    clock.take(clockReading(running(60_000), replay), 0);
    clock.take(clockReading(running(20_000), replay), 100);
    expect(clock.at(100)).toBe(20_000);
    clock.take(clockReading(running(90_000), replay), 200);
    expect(clock.at(200)).toBe(90_000);
    expect(clock.at(250)).toBe(90_050);
  });

  it('runs at the speed of a replay and stands while it is paused', () => {
    const clock = new RunningClock();
    const speed = (value: number, paused = false) => ({ paused, speed: value });
    clock.take(clockReading(running(10_000), speed(4)), 0);
    expect(clock.at(50)).toBe(10_200);
    clock.take(clockReading(running(10_400), speed(4)), 100);
    expect(clock.at(150)).toBe(10_600);
    clock.take(clockReading(running(10_800), speed(1)), 200);
    expect(clock.at(300)).toBe(10_900);
    clock.take(clockReading(running(10_950), speed(1, true)), 350);
    expect(clock.at(900)).toBe(10_950);
    expect(clock.moves(900)).toBe(false);
  });

  it('stands in a pause that stops the race clock, at the time of the service', () => {
    const clock = new RunningClock();
    clock.take(clockReading(running(10_000), null), 0);
    expect(clock.at(180)).toBe(10_180);
    const paused = snapshot({ state: 'paused', elapsed_ms: 10_150, race_clock_running: false });
    clock.take(clockReading(paused, null), 200);
    expect(clock.at(200)).toBe(10_150);
    expect(clock.at(700)).toBe(10_150);
    expect(clock.moves(200)).toBe(false);
    // And goes on from there.
    clock.take(clockReading(running(10_160), null), 5_000);
    expect(clock.at(5_050)).toBe(10_210);
  });

  it('runs on in a pause that does not stop it, without a jump', () => {
    const arrivals = sent(40, (index) => (index % 3) * 40).map((each, index) => ({
      ...each,
      snapshot: { ...each.snapshot, state: index < 20 ? 'running' : 'paused' } as Snapshot,
    }));
    const shown = play(arrivals, 3_900);
    expectEveryTenth(shown);
    expect(shown[shown.length - 1].ms).toBeGreaterThan(4_800);
  });

  it('stands before the start and once the run is over', () => {
    for (const state of ['setup', 'between_runs', 'metre_laps', 'over'] as const) {
      const clock = new RunningClock();
      const at = snapshot({ state, elapsed_ms: 60_000, race_clock_running: false });
      clock.take(clockReading(at, null), 0);
      expect(clock.at(900)).toBe(60_000);
    }
  });

  it('runs on for a second at most without a new snapshot', () => {
    const clock = new RunningClock();
    clock.take(clockReading(running(10_000), null), 0);
    expect(clock.at(990)).toBe(10_990);
    expect(clock.moves(990)).toBe(true);
    expect(clock.at(1_500)).toBe(11_000);
    expect(clock.at(60_000)).toBe(11_000);
    expect(clock.moves(1_000)).toBe(false);
    // The connection is back: at once where the race clock is.
    clock.take(clockReading(running(70_100), null), 60_100);
    expect(clock.at(60_100)).toBe(70_100);
  });

  it('stands too when snapshots come whose race clock does not move', () => {
    const clock = new RunningClock();
    for (let at = 0; at <= 1_500; at += 100) clock.take(clockReading(running(10_000), null), at);
    expect(clock.at(1_500)).toBe(11_000);
  });

  it('does not reach a time limit before the service does', () => {
    const limited = (elapsed_ms: number) =>
      running(elapsed_ms, { mode: { kind: 'time', duration_ms: 60_000 } });
    const clock = new RunningClock();
    const text = (now: number, given: Snapshot) => clockText(raceClock(given, clock.at(now)));
    const before = limited(59_950);
    clock.take(clockReading(before, null), 0);
    expect(text(40, before)).toBe('00:01');
    expect(text(900, before)).toBe('00:01');
    expect(formatRaceClock(clock.at(900))).toBe('00:59.9');
    const up = limited(60_020);
    clock.take(clockReading(up, null), 910);
    expect(text(910, up)).toBe('00:00');
  });
});

/** A display of the clock on a clock and frames of the test's own. */
function display() {
  let now = 0;
  let waiting: (() => void) | null = null;
  const env: ClockEnv = {
    now: () => now,
    requestFrame: (then) => {
      waiting = then;
      return 1;
    },
    cancelFrame: () => (waiting = null),
  };
  const shown: number[] = [];
  const clock = new ClockDisplay((ms) => shown.push(ms), env);
  return {
    clock,
    shown,
    waits: () => waiting !== null,
    /** Draws the frames of the next `ms`. */
    frames(ms: number) {
      for (const end = now + ms; now < end;) {
        now += FRAME_MS;
        const then = waiting;
        waiting = null;
        then?.();
      }
    },
  };
}

describe('ClockDisplay', () => {
  it('tells only of a new tenth, not of every frame', () => {
    const { clock, shown, frames } = display();
    clock.take(clockReading(running(1_000), null));
    frames(500);
    expect(shown.map(tenth)).toEqual([10, 11, 12, 13, 14, 15]);
  });

  it('asks for no frames while the clock stands', () => {
    const { clock, shown, waits, frames } = display();
    clock.take(clockReading(snapshot({ elapsed_ms: 5_000, race_clock_running: false }), null));
    expect(waits()).toBe(false);
    expect(shown).toEqual([5_000]);
    clock.take(clockReading(running(5_010), null));
    expect(waits()).toBe(true);
    // Nor a second after the last snapshot.
    frames(1_100);
    expect(waits()).toBe(false);
    expect(shown[shown.length - 1]).toBe(6_010);
    clock.take(clockReading(running(6_110), null));
    expect(waits()).toBe(true);
    clock.take(null);
    expect(waits()).toBe(false);
  });

  it('asks for no more frames once stopped', () => {
    const { clock, waits } = display();
    clock.take(clockReading(running(1_000), null));
    clock.stop();
    expect(waits()).toBe(false);
  });
});
