import { describe, expect, it } from 'vitest';
import { isCountingDown, lightsTone, lightsSize } from './startLights';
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
    expect(lightsTone(null, red(1))).toBe('red');
    expect(lightsTone(red(1), red(2))).toBe('red');
    expect(lightsTone(red(5), red(5))).toBeNull();
    // Two lights at once after a missed update: one beep.
    expect(lightsTone(red(2), red(4))).toBe('red');
    const amber = (step: number) =>
      lights({ mode: 'drag_sportsman', counting: true, step, ambers: 1 << (step - 1) });
    expect(lightsTone(lights({ mode: 'drag_sportsman', counting: true }), amber(1))).toBe('red');
    expect(lightsTone(amber(1), amber(2))).toBe('red');
  });

  it('sound the start when the countdown ends in green', () => {
    expect(lightsTone(red(5), green)).toBe('go');
    expect(lightsTone(red(5), null)).toBeNull();
    expect(lightsTone(green, green)).toBeNull();
    // A view that joins after the start does not sound it.
    expect(lightsTone(null, green)).toBeNull();
    // The green of a Le Mans start after the dark wait.
    const ready = lights({ mode: 'le_mans', counting: true });
    expect(lightsTone(ready, lights({ mode: 'le_mans', green: true }))).toBe('go');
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
