import { formatClock, formatRaceClock } from '../format';
import type { Snapshot } from '../protocol';

/** The clock a race view shows. */
export interface RaceClock {
  /** Whether `ms` is the time left or the time driven so far. */
  counts: 'remaining' | 'elapsed';
  ms: number;
  /** How much of the session is done, 0 to 1; `null` if open-ended. */
  progress: number | null;
  /** The leader's lap and the laps to drive, in a lap race. */
  laps: { lap: number; total: number } | null;
}

const clamp = (value: number) => Math.min(1, Math.max(0, value));

function countdown(elapsed: number, limit: number): RaceClock {
  return {
    counts: 'remaining',
    ms: Math.max(0, limit - elapsed),
    progress: limit > 0 ? clamp(elapsed / limit) : 1,
    laps: null,
  };
}

/** The clock of the session in `snapshot`: time left if it has a time
 * limit, else the time so far. `elapsed` is the race clock; a component
 * gives the one running on between snapshots (`runningClock`). */
export function raceClock(snapshot: Snapshot, elapsed = snapshot.elapsed_ms): RaceClock {
  const open: RaceClock = { counts: 'elapsed', ms: elapsed, progress: null, laps: null };
  switch (snapshot.kind) {
    case 'race':
    case 'mini': {
      // A knock-out race lasts until one is left.
      if (snapshot.knockout) return open;
      const mode = snapshot.mode;
      if (mode.kind === 'time') return countdown(elapsed, mode.duration_ms);
      // The replay of a result that does not say how long the race was.
      if (mode.laps === 0) return open;
      const lap = Math.max(0, ...snapshot.standings.map((standing) => standing.laps));
      return {
        ...open,
        progress: clamp(lap / mode.laps),
        laps: { lap, total: mode.laps },
      };
    }
    case 'practice': {
      const limit = snapshot.practice.time_limit_ms;
      return limit === null ? open : countdown(elapsed, limit);
    }
    case 'qualifying': {
      const length = snapshot.qualifying.length;
      return length.kind === 'time' ? countdown(elapsed, length.duration_ms) : open;
    }
  }
}

/** The clock as a race view writes it: time left in whole seconds, rounded
 * up so that it reaches `00:00` only at the end; time so far with tenths. */
export function clockText(clock: RaceClock): string {
  return clock.counts === 'remaining' ? formatClock(clock.ms, 'up') : formatRaceClock(clock.ms);
}
