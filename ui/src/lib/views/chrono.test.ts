import { describe, expect, it } from 'vitest';
import type { Snapshot, Standing } from '../protocol';
import {
  RunningLaps,
  dialLabels,
  dialSeconds,
  formatRunning,
  lapHandAngle,
  secondsAngle,
} from './chrono';

function standing(lane: number, laps: number, recent: number[] = []): Standing {
  return {
    lane,
    laps,
    last_lap_ms: recent.at(-1) ?? null,
    best_lap_ms: recent.length > 0 ? Math.min(...recent) : null,
    finished: false,
    gap: null,
    fuel: null,
    penalty_ms: 0,
    recent_laps_ms: recent,
    previous_best_lap_ms: null,
    laps_deducted: 0,
    disqualified: false,
    stop_and_go: null,
    pit_stops: 0,
    pit_stops_open: null,
    next_change: null,
  };
}

function snapshot(state: Snapshot['state'], elapsed_ms: number, standings: Standing[]): Snapshot {
  return { state, elapsed_ms, standings } as unknown as Snapshot;
}

describe('dialSeconds', () => {
  it('turns once in a round time well above the fastest lap', () => {
    expect(dialSeconds(5_874)).toBe(10);
    expect(dialSeconds(3_000)).toBe(5);
    expect(dialSeconds(13_000)).toBe(20);
    expect(dialSeconds(null)).toBe(10);
    expect(dialSeconds(500_000)).toBe(600);
  });
});

describe('dialLabels', () => {
  it('writes ten steps round the dial', () => {
    expect(dialLabels(10)).toEqual(['0', '1', '2', '3', '4', '5', '6', '7', '8', '9']);
    expect(dialLabels(5)[1]).toBe('0.5');
    expect(dialLabels(20)[9]).toBe('18');
  });
});

describe('secondsAngle', () => {
  it('goes round once per turn of the dial', () => {
    expect(secondsAngle(2_500, 10)).toBe(90);
    expect(secondsAngle(12_500, 10)).toBe(90);
    expect(secondsAngle(null, 10)).toBe(0);
  });
});

describe('lapHandAngle', () => {
  it('goes round once for the laps to drive, else once every 50 laps', () => {
    expect(lapHandAngle(10, 40)).toBe(90);
    expect(lapHandAngle(50, 40)).toBe(360);
    expect(lapHandAngle(60, null)).toBe(72);
  });
});

describe('formatRunning', () => {
  it('shows hundredths', () => {
    expect(formatRunning(4_371)).toBe('4.37');
    expect(formatRunning(64_000)).toBe('1:04.00');
    expect(formatRunning(null)).toBe('–');
  });
});

describe('RunningLaps', () => {
  it('times the lap under way from the last pass it saw', () => {
    const laps = new RunningLaps();
    laps.observe(snapshot('running', 10_000, [standing(0, 1, [4_000])]), 1_000);
    laps.observe(snapshot('running', 10_500, [standing(0, 2, [4_000, 6_000])]), 1_500);
    expect(laps.running(0, 3_000)).toBe(1_500);
  });

  it('works out the lap under way when every lap so far is known', () => {
    const laps = new RunningLaps();
    laps.observe(snapshot('running', 10_000, [standing(0, 2, [4_000, 4_500])]), 0);
    expect(laps.running(0, 200)).toBe(1_700);
    // The first lap began at the start.
    laps.observe(snapshot('running', 3_000, [standing(1, 0)]), 0);
    expect(laps.running(1, 0)).toBe(3_000);
  });

  it('knows nothing of a lap under way whose start it did not see', () => {
    const laps = new RunningLaps();
    const recent = [4_000, 4_000, 4_000, 4_000, 4_000, 4_000];
    laps.observe(snapshot('running', 60_000, [standing(0, 9, recent)]), 0);
    expect(laps.running(0, 100)).toBeNull();
  });

  it('stands still during a pause', () => {
    const laps = new RunningLaps();
    laps.observe(snapshot('running', 3_000, [standing(0, 0)]), 0);
    laps.observe(snapshot('paused', 4_000, [standing(0, 0)]), 1_000);
    expect(laps.running(0, 5_000)).toBe(4_000);
    laps.observe(snapshot('running', 4_000, [standing(0, 0)]), 6_000);
    expect(laps.running(0, 6_500)).toBe(4_500);
  });

  it('starts again with a new run', () => {
    const laps = new RunningLaps();
    laps.observe(snapshot('running', 30_000, [standing(0, 5, [1, 1, 1, 1, 1, 1])]), 0);
    laps.observe(snapshot('setup', 0, [standing(0, 0)]), 100);
    expect(laps.running(0, 200)).toBeNull();
    laps.observe(snapshot('running', 0, [standing(0, 0)]), 300);
    expect(laps.running(0, 400)).toBe(100);
  });

  it('starts again with the next heat, also for a lane without a lap', () => {
    const heat = (state: Snapshot['state'], elapsed: number, shown: number, current: number) => ({
      ...snapshot(state, elapsed, [standing(0, 0)]),
      meeting: { shown_heat: shown, current_heat: current } as Snapshot['meeting'],
    });
    const laps = new RunningLaps();
    laps.observe(heat('running', 5_000, 0, 0), 0);
    // The heat is over: no lap is under way any more.
    laps.observe(heat('between_runs', 0, 0, 1), 1_000);
    expect(laps.running(0, 2_000)).toBeNull();
    // The start lights count down to the next one.
    laps.observe(heat('between_runs', 0, 1, 1), 3_000);
    expect(laps.running(0, 4_000)).toBeNull();
    laps.observe(heat('running', 0, 1, 1), 5_000);
    expect(laps.running(0, 5_500)).toBe(500);
    // Without start lights the heats follow at once.
    laps.observe(heat('running', 0, 2, 2), 9_000);
    expect(laps.running(0, 9_100)).toBe(100);
  });

  it('has no lap under way once the driver has finished, is disqualified or the run is over', () => {
    const driving = standing(0, 2, [4_000, 4_500]);
    const rest = { last: true, ms: 4_500 };
    const ends: [Snapshot['state'], Partial<Standing>][] = [
      ['running', { finished: true }],
      ['paused', { finished: true }],
      ['running', { disqualified: true }],
      ['over', {}],
      ['between_runs', {}],
    ];
    for (const [state, change] of ends) {
      const laps = new RunningLaps();
      laps.observe(snapshot('running', 10_000, [driving]), 0);
      expect(laps.reading(driving, 100)).toEqual({ last: false, ms: 1_600 });
      const row = { ...driving, ...change };
      laps.observe(snapshot(state, 11_000, [row]), 1_000);
      expect(laps.running(0, 5_000)).toBeNull();
      expect(laps.reading(row, 5_000)).toEqual(rest);
      // Also in a display opened only now.
      const late = new RunningLaps();
      late.observe(snapshot(state, 11_000, [row]), 1_000);
      expect(late.reading(row, 5_000)).toEqual(rest);
    }
  });

  it('shows no time for a driver stopped in the first lap', () => {
    const laps = new RunningLaps();
    const row = { ...standing(0, 0), disqualified: true };
    laps.observe(snapshot('running', 3_000, [row]), 0);
    expect(laps.reading(row, 1_000)).toEqual({ last: false, ms: null });
  });

  it('goes on when a disqualification is taken back', () => {
    const laps = new RunningLaps();
    const row = standing(0, 1, [4_000]);
    laps.observe(snapshot('running', 5_000, [{ ...row, disqualified: true }]), 0);
    laps.observe(snapshot('running', 6_000, [row]), 1_000);
    expect(laps.running(0, 1_500)).toBe(2_500);
  });

  describe('in qualifying, whose standings do not say who has finished', () => {
    const qualifying = (
      elapsed: number,
      standings: Standing[],
      length: Snapshot['qualifying']['length'],
      run = [0, 1],
      lane: number | null = null,
    ) => ({
      ...snapshot('running', elapsed, standings),
      kind: 'qualifying' as const,
      qualifying: { lane, length, run },
    });

    it('stops after the last of the laps to drive', () => {
      const length = { kind: 'laps', laps: 2 } as const;
      const laps = new RunningLaps();
      const rows = [standing(0, 2, [4_000, 4_500]), standing(1, 1, [5_000])];
      laps.observe(qualifying(9_000, rows, length), 0);
      expect(laps.reading(rows[0], 500)).toEqual({ last: true, ms: 4_500 });
      expect(laps.running(1, 500)).toBe(4_500);
    });

    it('stops with the lap completed after the time is up', () => {
      const length = { kind: 'time', duration_ms: 10_000 } as const;
      const laps = new RunningLaps();
      laps.observe(qualifying(9_000, [standing(0, 1, [6_000])], length), 0);
      laps.observe(qualifying(10_500, [standing(0, 1, [6_000])], length), 1_500);
      expect(laps.running(0, 1_500)).toBe(4_500);
      const row = standing(0, 2, [6_000, 5_000]);
      laps.observe(qualifying(11_000, [row], length), 2_000);
      laps.observe(qualifying(11_500, [row], length), 2_500);
      expect(laps.reading(row, 3_000)).toEqual({ last: true, ms: 5_000 });
    });

    it('has no lap under way for drivers not in the run', () => {
      const length = { kind: 'time', duration_ms: 10_000 } as const;
      const laps = new RunningLaps();
      const rows = [standing(0, 2, [4_000, 4_500]), standing(1, 0)];
      laps.observe(qualifying(1_000, rows, length, [1], 0), 0);
      expect(laps.running(0, 500)).toBeNull();
      expect(laps.running(1, 500)).toBe(1_500);
    });
  });
});
