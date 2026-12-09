import { describe, expect, it } from 'vitest';
import { fuelState } from './fuel';

const tank = {
  percent: 60,
  refuelling: false,
  low: false,
  empty: false,
  laps_left: 6,
  low_level: 20,
};

describe('fuelState', () => {
  it('shows a normal tank without a note', () => {
    expect(fuelState(tank)).toEqual({ level: 'ok', note: null });
  });

  it('marks a low and an empty tank', () => {
    expect(fuelState({ ...tank, percent: 15, low: true }).level).toBe('low');
    expect(fuelState({ ...tank, percent: 0, empty: true })).toEqual({
      level: 'empty',
      note: 'fuel.empty',
    });
  });

  it('says when fuel flows, even into an empty tank', () => {
    expect(fuelState({ ...tank, percent: 0, empty: true, refuelling: true }).note).toBe(
      'fuel.refuelling',
    );
  });
});
