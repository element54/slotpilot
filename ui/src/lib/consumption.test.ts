import { describe, expect, it } from 'vitest';
import { consumptionText } from './consumption';
import type { Consumption } from './protocol';

const consumption = (fields: Partial<Consumption> = {}): Consumption => ({
  last_lap_permille: 31,
  thirst: 'thirsty',
  laps_left: 7,
  ...fields,
});

describe('consumptionText', () => {
  it('gives the last lap in percent with one decimal and its thirst', () => {
    expect(consumptionText(consumption(), 'fuel')).toEqual({
      lap: { key: 'consumption.last_lap', params: { whole: 3, tenth: 1 } },
      thirst: 'thirsty',
      thirstKey: 'consumption.thirst.thirsty',
      range: { key: 'consumption.fuel_laps', params: { count: 7 } },
    });
    const text = consumptionText(
      consumption({ last_lap_permille: 120, thirst: 'economical' }),
      'tires',
    );
    expect(text.lap.params).toEqual({ whole: 12, tenth: 0 });
    expect(text.thirstKey).toBe('consumption.thirst.economical');
    expect(text.range).toEqual({ key: 'consumption.tire_laps', params: { count: 7 } });
  });
});
