import { describe, expect, it } from 'vitest';
import type { Snapshot, Standing } from '../protocol';
import {
  RunningLaps,
  dialLabels,
  dialSeconds,
  formatRunning,
  lapHandAngle,
  secondsAngle,
  watchesTick,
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
    timed_laps: laps,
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

  it('goes on with the lap under way when a lap penalty or a correction changes the count', () => {
    const laps = new RunningLaps();
    const timed = (count: number) => ({ ...standing(0, 3, [3_000, 3_000, 3_000]), laps: count });
    laps.observe(snapshot('running', 10_000, [timed(3)]), 0);
    expect(laps.running(0, 0)).toBe(1_000);
    // A lap penalty: one lap fewer counted, none driven.
    laps.observe(snapshot('running', 10_500, [timed(2)]), 500);
    expect(laps.running(0, 500)).toBe(1_500);
    // Two laps added by hand.
    laps.observe(snapshot('running', 11_000, [timed(4)]), 1_000);
    expect(laps.running(0, 1_000)).toBe(2_000);
  });

  it('works out the lap under way by the laps timed, not those counted', () => {
    const laps = new RunningLaps();
    const penalised = { ...standing(0, 2, [4_000, 4_500]), laps: 1 };
    laps.observe(snapshot('running', 10_000, [penalised]), 0);
    expect(laps.running(0, 200)).toBe(1_700);
    const corrected = { ...standing(1, 2, [4_000, 4_500]), laps: 4 };
    laps.observe(snapshot('running', 10_000, [corrected]), 0);
    expect(laps.running(1, 200)).toBe(1_700);
  });

  it('knows nothing of a lap under way whose start it did not see', () => {
    const laps = new RunningLaps();
    const recent = [4_000, 4_000, 4_000, 4_000, 4_000, 4_000];
    laps.observe(snapshot('running', 60_000, [standing(0, 9, recent)]), 0);
    expect(laps.running(0, 100)).toBeNull();
  });

  it('takes the lap under way from its timing where the snapshot has it', () => {
    const recent = [4_000, 4_000, 4_000, 4_000, 4_000, 4_000];
    const clock = (running_ms: number | null) => ({
      ...standing(0, 9, recent),
      lap_clock: { last_whole: true, running_ms, splits_ms: [] },
    });
    // Opened in the middle of a practice: at once, not from the next pass.
    const laps = new RunningLaps();
    laps.observe(snapshot('running', 60_000, [clock(1_250)]), 0);
    expect(laps.running(0, 100)).toBe(1_350);
    // Opened during a pause, the lap standing.
    const paused = new RunningLaps();
    paused.observe(snapshot('paused', 60_000, [clock(null)]), 0);
    expect(paused.running(0, 100)).toBeNull();
    // Timed again from the next pass after the pause.
    paused.observe(snapshot('running', 60_000, [clock(null)]), 200);
    expect(paused.running(0, 300)).toBeNull();
    paused.observe(snapshot('running', 60_100, [{ ...clock(0), timed_laps: 10 }]), 300);
    expect(paused.running(0, 400)).toBe(100);
  });

  it('takes the lap under way of a race from its timing as soon as the snapshot has it', () => {
    const recent = [4_000, 4_000, 4_000, 4_000, 4_000, 4_000];
    const race = (state: Snapshot['state'], running_ms: number | null) => ({
      ...snapshot(state, 60_000, [
        {
          ...standing(0, 9, recent),
          lap_clock: { last_whole: true, running_ms, splits_ms: [] },
        },
      ]),
      kind: 'race' as const,
    });
    // Opened in the middle of a race.
    const laps = new RunningLaps();
    laps.observe(race('running', 2_500), 0);
    expect(laps.running(0, 100)).toBe(2_600);
    // Opened during a pause: the lap kept through it, the pause in it.
    const paused = new RunningLaps();
    paused.observe(race('paused', null), 0);
    expect(paused.running(0, 100)).toBeNull();
    paused.observe(race('running', 5_400), 1_000);
    expect(paused.running(0, 1_100)).toBe(5_500);
  });

  it('takes the lap under way of a race at the resume as its race profile keeps or drops it', () => {
    const race = (state: Snapshot['state'], running_ms: number | null) => ({
      ...snapshot(state, 10_000, [
        { ...standing(0, 1, [4_000]), lap_clock: { last_whole: false, running_ms, splits_ms: [] } },
      ]),
      kind: 'race' as const,
    });
    // Kept: it ran on through the pause, as its lap time will count it.
    const kept = new RunningLaps();
    kept.observe(race('running', 1_000), 0);
    kept.observe(race('paused', null), 1_000);
    expect(kept.running(0, 3_000)).toBe(2_000);
    kept.observe(race('running', 6_000), 5_000);
    expect(kept.running(0, 5_100)).toBe(6_100);
    // Dropped: none until the next pass starts timing again, which adds
    // no lap.
    const dropped = new RunningLaps();
    dropped.observe(race('running', 1_000), 0);
    dropped.observe(race('paused', null), 1_000);
    dropped.observe(race('running', null), 5_000);
    expect(dropped.running(0, 5_100)).toBeNull();
    dropped.observe(race('running', 0), 5_500);
    expect(dropped.running(0, 5_600)).toBe(100);
  });

  it('goes on in practice at the resume from where the lap stood', () => {
    const practice = (state: Snapshot['state'], running_ms: number | null) => ({
      ...snapshot(state, 10_000, [
        { ...standing(0, 1, [4_000]), lap_clock: { last_whole: false, running_ms, splits_ms: [] } },
      ]),
      kind: 'practice' as const,
    });
    const laps = new RunningLaps();
    laps.observe(practice('running', 1_000), 0);
    laps.observe(practice('paused', null), 1_000);
    laps.observe(practice('running', null), 5_000);
    expect(laps.running(0, 5_100)).toBe(2_100);
  });

  it('does not time a lap from the end of a gap in which it began', () => {
    const laps = new RunningLaps();
    laps.observe(snapshot('running', 10_000, [standing(0, 1, [4_000])]), 0);
    laps.observe(snapshot('running', 20_000, [standing(0, 2, [4_000, 8_000])]), 10_000);
    expect(laps.running(0, 10_500)).toBe(8_500);
    const recent = [4_000, 4_000, 4_000, 4_000, 4_000, 4_000];
    laps.observe(snapshot('running', 60_000, [standing(0, 9, recent)]), 50_000);
    expect(laps.running(0, 50_100)).toBeNull();
    // The next lap it sees from its start.
    laps.observe(snapshot('running', 60_500, [standing(0, 10, recent)]), 50_500);
    expect(laps.running(0, 51_000)).toBe(500);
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

  it('has no lap under way once the driver has finished, is disqualified or knocked out or the run is over', () => {
    const driving = standing(0, 2, [4_000, 4_500]);
    const rest = { last: true, ms: 4_500 };
    const ends: [Snapshot['state'], Partial<Standing>][] = [
      ['running', { finished: true }],
      ['paused', { finished: true }],
      ['running', { disqualified: true }],
      ['running', { knocked_out: { lap: 2, at_ms: 10_500 } }],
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

  it('times only the drivers of the qualifying run', () => {
    const qualifying = (elapsed: number, standings: Standing[], run: number[]) => ({
      ...snapshot('running', elapsed, standings),
      kind: 'qualifying' as const,
      qualifying: { lane: 0, length: { kind: 'time', duration_ms: 10_000 } as const, run },
    });
    const laps = new RunningLaps();
    const done = standing(0, 2, [4_000, 7_500]);
    const rows = [{ ...done, finished: true }, standing(1, 0), standing(2, 0)];
    laps.observe(qualifying(1_000, rows, [1]), 0);
    expect(laps.reading(rows[0], 500)).toEqual({ last: true, ms: 7_500 });
    expect(laps.running(1, 500)).toBe(1_500);
    expect(laps.reading(rows[2], 500)).toEqual({ last: false, ms: null });
    // A run race control ended leaves its driver unfinished.
    laps.observe(qualifying(1_000, [done, rows[1], rows[2]], [2]), 1_000);
    expect(laps.reading(done, 1_500)).toEqual({ last: true, ms: 7_500 });
    expect(laps.running(2, 1_500)).toBe(1_500);
  });

  it('times the lap the time runs out in until the driver has finished', () => {
    const laps = new RunningLaps();
    const at = (elapsed: number, row: Standing) => ({
      ...snapshot('running', elapsed, [row]),
      kind: 'qualifying' as const,
      qualifying: { lane: null, length: { kind: 'time', duration_ms: 10_000 } as const, run: [0] },
    });
    laps.observe(at(10_500, standing(0, 1, [6_000])), 0);
    expect(laps.running(0, 0)).toBe(4_500);
    const row = { ...standing(0, 2, [6_000, 5_000]), finished: true };
    laps.observe(at(11_000, row), 500);
    expect(laps.reading(row, 3_000)).toEqual({ last: true, ms: 5_000 });
  });
});

describe('watchesTick', () => {
  it('ticks only while the run is under way, when a lap can be timed', () => {
    expect(watchesTick('running')).toBe(true);
    for (const state of ['setup', 'paused', 'between_runs', 'over'] as const) {
      expect(watchesTick(state), state).toBe(false);
    }
  });

  it('needs no tick at rest: a watch then stands still', () => {
    const laps = new RunningLaps();
    laps.observe(snapshot('running', 10_000, [standing(0, 2)]), 0);
    laps.observe(snapshot('paused', 10_500, [standing(0, 2)]), 500);
    expect(laps.running(0, 60_000)).toBe(laps.running(0, 1_000));
  });
});
