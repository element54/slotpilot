import { describe, expect, it } from 'vitest';
import type { Tires } from './protocol';
import {
  tireState,
  tireTypeKey,
  tireWeather,
  tiresWear,
  typeShown,
  weatherBanner,
  wrongTires,
} from './tires';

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

describe('tiresWear', () => {
  it('is true for tire wear, false for tires that only have a type', () => {
    expect(tiresWear(rules)).toBe(true);
    expect(tiresWear({ ...rules, wear: false })).toBe(false);
    expect(tiresWear(undefined)).toBe(true);
  });
});

describe('wrongTires', () => {
  it('finds slicks in the rain and rain tires on a dry track', () => {
    expect(wrongTires(tires(), { rain: false, coming: null })).toBe(false);
    expect(wrongTires(tires(), { rain: true, coming: null })).toBe(true);
    expect(wrongTires(tires({ rain: true }), { rain: false, coming: null })).toBe(true);
    expect(wrongTires(tires({ rain: true }), { rain: true, coming: null })).toBe(false);
    // Rain coming does not make them wrong yet.
    expect(wrongTires(tires(), { rain: false, coming: { rain: true, in_ms: 3_000 } })).toBe(false);
  });

  it('finds nothing wrong without weather', () => {
    expect(wrongTires(tires({ rain: true }), undefined)).toBe(false);
    expect(wrongTires(tires({ rain: true }), null)).toBe(false);
  });
});

describe('tireWeather', () => {
  it('is the weather the tires are judged by while the run runs or is paused', () => {
    const wet = { rain: true, coming: null };
    expect(tireWeather({ state: 'running', weather: wet })).toBe(wet);
    expect(tireWeather({ state: 'paused', weather: wet })).toBe(wet);
    // Once it is over the weather is dry again: the tires are not wrong.
    expect(tireWeather({ state: 'over', weather: wet })).toBeUndefined();
    expect(tireWeather({ state: 'between_runs', weather: wet })).toBeUndefined();
    expect(tireWeather({ state: 'setup', weather: wet })).toBeUndefined();
    expect(tireWeather({ state: 'running', weather: undefined })).toBeUndefined();
  });
});

describe('typeShown', () => {
  it('shows the type while the run has rain, dry or wet', () => {
    expect(typeShown(tires(), { rain: false, coming: null })).toBe(true);
    expect(typeShown(tires(), undefined)).toBe(false);
    expect(typeShown(null, { rain: true, coming: null })).toBe(false);
    expect(typeShown(undefined, { rain: true, coming: null })).toBe(false);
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
