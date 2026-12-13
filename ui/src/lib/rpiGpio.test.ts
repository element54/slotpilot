import { describe, expect, it } from 'vitest';
import { gpioJobs, isGpioPin } from './rpiGpio';

describe("the Raspberry Pi's pins", () => {
  it('are GPIO 2 to 27', () => {
    const pins = Array.from({ length: 40 }, (_, pin) => pin).filter(isGpioPin);
    expect(pins).toHaveLength(26);
    expect([pins[0], pins.at(-1)]).toEqual([2, 27]);
    expect(isGpioPin(NaN)).toBe(false);
  });

  it('are named with the second jobs they may have', () => {
    expect(gpioJobs([4, 17, 27])).toEqual([]);
    expect(gpioJobs([15, 8, 3, 4, 2])).toEqual([
      { job: 'i2c', pins: [2, 3] },
      { job: 'spi', pins: [8] },
      { job: 'serial', pins: [15] },
    ]);
  });
});
