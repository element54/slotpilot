import { describe, expect, it } from 'vitest';
import type { Lane, Snapshot } from '../protocol';
import { formatSpeed, lapSpeed, lapSpeeds, showsSpeed, speedFrom } from './speed';

const lane = { length_cm: 1235, scale: 32 };

describe('lap speed', () => {
  it('is the lane length over the lap time, in km/h', () => {
    // 12.35 m in 5 s: 2.47 m/s.
    expect(lapSpeed(lane, 5_000, 'real')).toEqual({ kmh: expect.closeTo(8.892, 6), scaled: false });
  });

  it('is scaled up by the lane scale', () => {
    expect(lapSpeed(lane, 5_000, 'scale')).toEqual({
      kmh: expect.closeTo(284.544, 6),
      scaled: true,
    });
  });

  it('stays the model speed on a lane without a scale', () => {
    expect(lapSpeed({ length_cm: 1235, scale: null }, 5_000, 'scale')?.scaled).toBe(false);
  });

  it('is unknown without a length or a lap, or when off', () => {
    expect(lapSpeed({ length_cm: null, scale: 32 }, 5_000, 'scale')).toBeNull();
    expect(lapSpeed(undefined, 5_000, 'scale')).toBeNull();
    expect(lapSpeed(lane, null, 'scale')).toBeNull();
    expect(lapSpeed(lane, 0, 'real')).toBeNull();
    expect(lapSpeed(lane, 5_000, 'off')).toBeNull();
  });
});

describe('speed text', () => {
  it('is whole scaled up and has one decimal for the model', () => {
    expect(formatSpeed({ kmh: 284.544, scaled: true })).toBe('285');
    expect(formatSpeed({ kmh: 8.892, scaled: false })).toBe('8.9');
    expect(formatSpeed(null)).toBe('–');
  });
});

describe('speed setting', () => {
  it('defaults to scaled up', () => {
    expect(speedFrom('off')).toBe('off');
    expect(speedFrom('real')).toBe('real');
    expect(speedFrom('fast')).toBe('scale');
    expect(speedFrom(null)).toBe('scale');
  });
});

type Shown = Pick<Snapshot, 'kind' | 'qualifying' | 'track'>;

const trackLane = (length_cm: number | null, scale: number | null) =>
  ({ length_cm, scale }) as Lane;

function snapshot(
  lanes: Lane[],
  kind: Shown['kind'] = 'race',
  qualifyingLane: number | null = null,
) {
  return {
    kind,
    qualifying: { lane: qualifyingLane },
    track: { lanes },
  } as Shown;
}

describe('lap speeds of a lane', () => {
  const laps = { last_lap_ms: 5_000, best_lap_ms: 4_000 };

  it('are those of its last and best lap', () => {
    const shown = snapshot([trackLane(1000, 32)]);
    const speeds = lapSpeeds(shown, 0, laps, 'real');
    expect(speeds?.last?.kmh).toBeCloseTo(7.2);
    expect(speeds?.best?.kmh).toBeCloseTo(9);
    expect(lapSpeeds(shown, 0, undefined, 'real')).toEqual({ last: null, best: null });
  });

  it('are none without a length or when off', () => {
    expect(lapSpeeds(snapshot([trackLane(null, 32)]), 0, laps, 'scale')).toBeNull();
    expect(lapSpeeds(snapshot([trackLane(1000, 32)]), 0, laps, 'off')).toBeNull();
  });

  it('take the qualifying lane in qualifying one at a time, with the own car', () => {
    const lanes = [trackLane(null, 32), trackLane(1000, 24)];
    const speeds = lapSpeeds(snapshot(lanes, 'qualifying', 1), 0, laps, 'scale');
    expect(speeds?.last).toEqual({ kmh: expect.closeTo(7.2 * 32, 6), scaled: true });
    expect(lapSpeeds(snapshot(lanes, 'race', 1), 0, laps, 'scale')).toBeNull();
  });

  it('show in a view only if a shown lane has a length', () => {
    const shown = snapshot([trackLane(null, null), trackLane(900, null)]);
    expect(showsSpeed(shown, [0, 1], 'real')).toBe(true);
    expect(showsSpeed(shown, [0], 'scale')).toBe(false);
    expect(showsSpeed(shown, [1], 'off')).toBe(false);
  });
});
