import { describe, expect, it } from 'vitest';
import { numbersShare, numberWidth } from './resultColumns';

describe('the numbers of the result screens', () => {
  const laps = { texts: ['4', '3'], least: 60 };

  it('keep their size where they fit', () => {
    expect(numbersShare([laps, { texts: ['7.215', '+1 Runde'], least: 120 }], 22, 230)).toBe(1);
  });

  it('shrink alike until the longest values fit', () => {
    const columns = [
      { texts: ['123 + 47', '123 + 35'], least: 60 },
      { texts: ['62:03.456', '+12 Teilstriche'], least: 120 },
    ];
    const share = numbersShare(columns, 22, 230);
    expect(share).toBeLessThan(1);
    const width = numberWidth('123 + 47', 22 * share) + numberWidth('+12 Teilstriche', 22 * share);
    expect(width).toBeLessThanOrEqual(230);
    expect(width).toBeGreaterThan(220);
  });

  it('count a column with its least width', () => {
    expect(numbersShare([laps, { texts: ['+12 Runden'], least: 0 }], 20, 144)).toBe(0.8);
  });

  it('never get smaller than half', () => {
    expect(numbersShare([{ texts: ['x'.repeat(200)], least: 0 }], 20, 100)).toBe(0.5);
  });
});
