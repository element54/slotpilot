import { describe, expect, it } from 'vitest';
import type { Tires } from './protocol';
import { tireState, tireTypeKey, weatherBanner } from './tires';

const tires = (fields: Partial<Tires> = {}): Tires => ({
  percent: 80,
  rain: false,
  worn: false,
  changing_ms: null,
  changes: 0,
  ...fields,
});
const rules = { wear: true, reminders: [30, 20, 10], worn_level: 20, change_ms: 5_000 };

describe('tireState', () => {
  it('colours the bar as a tank: low from the highest reminder, empty once worn', () => {
    expect(tireState(tires(), rules)).toEqual({ level: 'ok', note: null });
    expect(tireState(tires({ percent: 30 }), rules).level).toBe('low');
    expect(tireState(tires({ percent: 18, worn: true }), rules)).toEqual({
      level: 'empty',
      note: 'tires.worn',
    });
    expect(tireState(tires({ percent: 18, worn: true, changing_ms: 1_200 }), rules).note).toBe(
      'tires.changing',
    );
    expect(tireState(tires({ percent: 5 }), null).level).toBe('ok');
  });

  it('names the type', () => {
    expect(tireTypeKey(tires())).toBe('tires.slick');
    expect(tireTypeKey(tires({ rain: true }))).toBe('tires.rain');
  });
});

describe('weatherBanner', () => {
  it('shows the rain and a change coming, nothing while dry and quiet', () => {
    expect(weatherBanner(undefined)).toBeNull();
    expect(weatherBanner({ rain: false, coming: null })).toBeNull();
    expect(weatherBanner({ rain: true, coming: null })).toEqual({
      rain: true,
      key: 'weather.rain',
    });
    expect(weatherBanner({ rain: false, coming: { rain: true, in_ms: 29_100 } })).toEqual({
      rain: false,
      key: 'weather.rain_in',
      params: { seconds: 30 },
    });
    expect(weatherBanner({ rain: true, coming: { rain: false, in_ms: 5_000 } })?.key).toBe(
      'weather.dry_in',
    );
  });
});
