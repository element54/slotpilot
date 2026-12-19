import { describe, expect, it } from 'vitest';
import type { Tires } from '../protocol';
import { tireRows } from './tires';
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
