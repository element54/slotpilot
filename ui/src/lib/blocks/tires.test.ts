import { describe, expect, it } from 'vitest';
import type { Tires } from '../protocol';
import { fittingTireRows, tireRows } from './tires';
import { snapshot, standing } from './testing';

const tires = (percent: number) =>
  ({ percent, rain: false, worn: false, changing_ms: null }) as Tires;

describe('the block tires', () => {
  it('lists the tires of the lanes shown in the order of the race', () => {
    const race = snapshot({
      standings: [standing(1, 4, { tires: tires(60) }), standing(0, 3, { tires: tires(90) })],
    });
    expect(tireRows(race, [0, 1])).toEqual([
      { lane: 1, tires: tires(60) },
      { lane: 0, tires: tires(90) },
    ]);
    expect(tireRows(race, [0])).toEqual([{ lane: 0, tires: tires(90) }]);
  });

  it('has no lines without tire wear', () => {
    expect(tireRows(snapshot({ standings: [standing(0, 3)] }), [0])).toEqual([]);
  });
});

describe('the tires in two rows a line', () => {
  it('puts the tires below the name in a tall, narrow field, for larger text', () => {
    // Beside the starter layout's lane cards on full HD, with the weather.
    expect(fittingTireRows(3, true, { width: 435, height: 830 }, 1.2)).toBe(2);
  });

  it('keeps one row a line where the field is wide or low', () => {
    expect(fittingTireRows(3, true, { width: 1400, height: 300 }, 1)).toBe(1);
    expect(fittingTireRows(8, false, { width: 435, height: 400 }, 1.2)).toBe(1);
    expect(fittingTireRows(3, true, { width: 0, height: 0 }, 1)).toBe(1);
  });
});
