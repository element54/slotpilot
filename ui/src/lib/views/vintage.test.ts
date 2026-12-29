import { describe, expect, it } from 'vitest';
import type { Snapshot, Standing } from '../protocol';
import {
  clockFace,
  deltaLabels,
  deltaRange,
  deltaToAverage,
  meterAngle,
  tankAngle,
} from './vintage';

function standing(recent: number[]): Standing {
  return { recent_laps_ms: recent, last_lap_ms: recent.at(-1) ?? null } as unknown as Standing;
}

describe('deltaToAverage', () => {
  it('compares the last lap with the average of the laps before it', () => {
    expect(deltaToAverage(standing([6_000, 6_200, 5_900]))).toBeCloseTo(-0.2);
  });

  it('needs two laps', () => {
    expect(deltaToAverage(standing([6_000]))).toBeNull();
    expect(deltaToAverage(standing([]))).toBeNull();
  });

  it('leaves out laps whose times do not count', () => {
    const laps = { ...standing([1_000, 6_000, 6_200]), timed_laps: 5, laps_off_pace: [3] };
    expect(deltaToAverage(laps)).toBeCloseTo(0.2);
  });
});

describe('deltaRange', () => {
  it('reaches a round step above a twentieth of the best lap', () => {
    expect(deltaRange(5_874)).toBe(0.5);
    expect(deltaRange(4_000)).toBe(0.25);
    expect(deltaRange(30_000)).toBe(2);
    expect(deltaRange(null)).toBe(0.5);
  });
});

describe('deltaLabels', () => {
  it('runs from faster to slower with a sign', () => {
    expect(deltaLabels(0.5)).toEqual(['−0.5', '−0.25', '0', '+0.25', '+0.5']);
  });
});

describe('meterAngle', () => {
  it('turns from −60° to 60°, held at the ends', () => {
    expect(meterAngle(-0.25, 0.5)).toBe(-30);
    expect(meterAngle(2, 0.5)).toBe(60);
    expect(meterAngle(null, 0.5)).toBe(0);
  });
});

describe('tankAngle', () => {
  it('turns from empty at −60° to full at 60°', () => {
    expect(tankAngle(0)).toBe(-60);
    expect(tankAngle(50)).toBe(0);
    expect(tankAngle(100)).toBe(60);
  });
});

describe('clockFace', () => {
  const base = {
    state: 'running',
    standings: [{ laps: 12 }],
    practice: { time_limit_ms: null },
    qualifying: { length: { kind: 'laps', laps: 5 } },
  };

  it('shows the minutes of a time race and how much is done', () => {
    const snapshot = {
      ...base,
      kind: 'race',
      mode: { kind: 'time', duration_ms: 600_000 },
      elapsed_ms: 228_000,
    } as unknown as Snapshot;
    const face = clockFace(snapshot);
    expect(face.labels).toEqual(['0', '1', '2', '3', '4', '5', '6', '7', '8', '9']);
    expect(face.angle).toBeCloseTo(136.8);
    expect(clockFace(snapshot, 229_000)).toEqual({
      ...face,
      angle: expect.closeTo(137.4),
    });
    expect(face.done).toBe(true);
  });

  it('shows the leader’s laps of a lap race', () => {
    const snapshot = {
      ...base,
      kind: 'race',
      mode: { kind: 'laps', laps: 50 },
      elapsed_ms: 1,
    } as unknown as Snapshot;
    const face = clockFace(snapshot);
    expect(face.labels[1]).toBe('5');
    expect(face.angle).toBeCloseTo(86.4);
  });

  it('runs as a second hand without an end', () => {
    const snapshot = {
      ...base,
      kind: 'practice',
      mode: { kind: 'laps', laps: 50 },
      elapsed_ms: 75_000,
    } as unknown as Snapshot;
    const face = clockFace(snapshot);
    expect(face.labels[1]).toBe('6');
    expect(face.angle).toBe(90);
    expect(face.done).toBe(false);
    // Between two snapshots it moves on with the race clock.
    expect(clockFace(snapshot, 76_000).angle).toBeCloseTo(96);
  });
});
