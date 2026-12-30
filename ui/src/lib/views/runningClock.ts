// The race clock as a page shows it between two snapshots. The service
// sends the race about ten times a second, and the race clock in it
// (`Snapshot.elapsed_ms`) comes unevenly: held up on the way, several at
// once, or in the coarse steps of a track's controller, so that printed as
// it comes it would show some tenths twice and others not at all. So the
// clock runs on by itself, by the browser's own clock, and follows the
// snapshots gently. Only for what is shown: every time that counts comes
// from the service as it is. The components read it through
// `runningClock` (runningClock.svelte.ts). See docs/development/views.md,
// "The race clock between snapshots".

import { currentHeat } from '../meeting';
import type { Snapshot } from '../protocol';
import { raceClock } from './clock';
import type { ViewReplay } from './viewApi';

/** How long the clock runs on without news of the race clock, in ms: after
 * it the connection was lost, or the service is stuck. */
export const RUN_ON_MS = 1_000;
/** How far off the clock may be before it jumps rather than eases, in ms
 * at the race's own speed. */
export const JUMP_MS = 500;
/** How long a snapshot tells where the race clock is, in ms: of those of
 * this time the one least held up counts. */
const HEARD_MS = 2_000;
/** How much faster or slower the clock runs while it is a little off, as a
 * share of its speed: well below 1, so it never stands or turns back. */
const CORRECTION = 0.1;

/** What a snapshot says of the race clock. */
export interface ClockReading {
  elapsedMs: number;
  /** Whether it runs now; not in a paused replay. */
  running: boolean;
  /** The time limit not reached yet, on the race clock; `null`: none. */
  limitMs: number | null;
  /** The run and heat it is of. */
  run: string;
  /** How many times as fast as the browser's clock it runs. */
  speed: number;
}

/** The race clock of `snapshot`, of the race or of the replay shown. */
export function clockReading(snapshot: Snapshot, replay: ViewReplay | null): ClockReading {
  const elapsedMs = snapshot.elapsed_ms;
  const clock = raceClock(snapshot);
  return {
    elapsedMs,
    running: snapshot.race_clock_running && replay?.paused !== true,
    limitMs: clock.counts === 'remaining' && clock.ms > 0 ? elapsedMs + clock.ms : null,
    run: [
      replay === null ? 'live' : 'replay',
      snapshot.kind,
      currentHeat(snapshot) ?? '',
      snapshot.qualifying.run.join(),
    ].join(' '),
    speed: replay?.speed ?? 1,
  };
}

/** The race clock running on between the snapshots. All times `now` are
 * those of one steady clock, as `performance.now()`. */
export class RunningClock {
  #reading: ClockReading | null = null;
  /** How far the race clock was ahead of the browser's, by each snapshot
   * of the last `HEARD_MS`. A snapshot held up on the way, or one from
   * before a coarse clock's next step, says too little; the largest is the
   * closest. */
  #heard: { at: number; ahead: number }[] = [];
  /** The largest of them. */
  #ahead = 0;
  /** When a snapshot last brought another time of the race clock. */
  #movedAt = 0;
  /** What the clock showed at `#shownAt`. */
  #shown = 0;
  #shownAt = 0;

  /** Takes over what a snapshot says that came at `now`. */
  take(reading: ClockReading, now: number): void {
    const before = this.#reading;
    if (before === null || !reading.running || !before.running || reading.run !== before.run) {
      this.#reading = reading;
      this.#heard = [];
      this.#hear(reading, now);
      this.#movedAt = now;
      this.#shown = reading.elapsedMs;
      this.#shownAt = now;
      return;
    }
    this.#advance(now);
    this.#shownAt = now;
    this.#reading = reading;
    if (reading.elapsedMs !== before.elapsedMs) this.#movedAt = now;
    // Snapshots come in order: a race clock gone back was put back, as in
    // a replay, and what was heard before no longer holds.
    const putBack = reading.elapsedMs < before.elapsedMs;
    if (putBack || reading.speed !== before.speed) this.#heard = [];
    this.#hear(reading, now);
    const right = this.#ahead + reading.speed * now;
    const off = right - this.#shown;
    // Snapshots that only begin to come later are no reason to jump back.
    if ((off > 0 || putBack) && Math.abs(off) > JUMP_MS * reading.speed) this.#shown = right;
  }

  /** What the clock shows at `now`, in whole ms. */
  at(now: number): number {
    const reading = this.#reading;
    if (reading === null) return 0;
    if (!reading.running) return reading.elapsedMs;
    this.#advance(now);
    // Only the service says that the time is up.
    const most = reading.limitMs === null ? Infinity : reading.limitMs - 1;
    return Math.floor(Math.min(this.#shown, most));
  }

  /** Whether the clock moves on after `now` without another snapshot. */
  moves(now: number): boolean {
    return this.#reading?.running === true && now < this.#movedAt + RUN_ON_MS;
  }

  #hear(reading: ClockReading, now: number): void {
    this.#heard = this.#heard.filter((each) => now - each.at < HEARD_MS);
    this.#heard.push({ at: now, ahead: reading.elapsedMs - reading.speed * now });
    this.#ahead = Math.max(...this.#heard.map((each) => each.ahead));
  }

  /** Runs on up to `now`, a little faster or slower while it is off. */
  #advance(now: number): void {
    const speed = this.#reading?.speed ?? 1;
    const until = Math.min(now, this.#movedAt + RUN_ON_MS);
    const run = speed * (until - this.#shownAt);
    if (run <= 0) return;
    const off = this.#ahead + speed * until - (this.#shown + run);
    this.#shown += run + Math.min(CORRECTION * run, Math.max(-CORRECTION * run, off));
    this.#shownAt = until;
  }
}

/** The browser's clock and frames, or a test's. */
export interface ClockEnv {
  now(): number;
  requestFrame(then: () => void): number;
  cancelFrame(id: number): void;
}

const browserEnv: ClockEnv = {
  now: () => performance.now(),
  requestFrame: (then) => requestAnimationFrame(then),
  cancelFrame: (id) => cancelAnimationFrame(id),
};

const tenth = (ms: number) => Math.floor(ms / 100);

/** Runs a `RunningClock` on the browser's frames and calls `show` with the
 * race clock whenever another tenth of it is due. It asks for frames only
 * while the clock moves, and a page in the background gets none: there the
 * clock moves with the snapshots. */
export class ClockDisplay {
  #clock = new RunningClock();
  #show: (ms: number) => void;
  #env: ClockEnv;
  #shown: number | null = null;
  #frame: number | null = null;

  constructor(show: (ms: number) => void, env: ClockEnv = browserEnv) {
    this.#show = show;
    this.#env = env;
  }

  /** Takes over what a snapshot that just came says; `null`: no race clock
   * is shown now. */
  take(reading: ClockReading | null): void {
    if (reading === null) {
      this.stop();
      return;
    }
    this.#clock.take(reading, this.#env.now());
    this.#draw();
  }

  stop(): void {
    if (this.#frame !== null) this.#env.cancelFrame(this.#frame);
    this.#frame = null;
  }

  #draw(): void {
    const now = this.#env.now();
    const ms = this.#clock.at(now);
    const moves = this.#clock.moves(now);
    // Standing, it shows the race clock to the millisecond.
    if (
      this.#shown === null ||
      tenth(ms) !== tenth(this.#shown) ||
      (!moves && ms !== this.#shown)
    ) {
      this.#shown = ms;
      this.#show(ms);
    }
    if (!moves) this.stop();
    else {
      this.#frame ??= this.#env.requestFrame(() => {
        this.#frame = null;
        this.#draw();
      });
    }
  }
}
