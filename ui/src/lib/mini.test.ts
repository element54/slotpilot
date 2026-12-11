import { describe, expect, it } from 'vitest';
import { miniForm, miniRace } from './mini';

describe('miniForm', () => {
  it('shows a lap race with its laps and the default minutes', () => {
    expect(
      miniForm({ length: { kind: 'laps', laps: 12 }, fuel_per_lap: null, start_lights: true }),
    ).toEqual({
      mode: 'laps',
      laps: 12,
      minutes: 5,
      fuel: false,
      fuelPerLap: 5,
      startLights: true,
    });
  });

  it('reads fields left out as the service does: no fuel, no start lights', () => {
    expect(miniForm({ length: { kind: 'laps', laps: 3 } })).toMatchObject({
      fuel: false,
      startLights: false,
    });
  });

  it('shows a time race in minutes and its fuel', () => {
    expect(
      miniForm({ length: { kind: 'time', duration_s: 180 }, fuel_per_lap: 4, start_lights: false }),
    ).toEqual({
      mode: 'time',
      laps: 10,
      minutes: 3,
      fuel: true,
      fuelPerLap: 4,
      startLights: false,
    });
  });
});

describe('miniRace', () => {
  const form = miniForm({
    length: { kind: 'laps', laps: 10 },
    fuel_per_lap: null,
    start_lights: true,
  });

  it('turns the form into the settings', () => {
    expect(miniRace(form)).toEqual({
      length: { kind: 'laps', laps: 10 },
      fuel_per_lap: null,
      start_lights: true,
    });
    expect(miniRace({ ...form, mode: 'time', minutes: 2.5, fuel: true, fuelPerLap: 3 })).toEqual({
      length: { kind: 'time', duration_s: 150 },
      fuel_per_lap: 3,
      start_lights: true,
    });
  });

  it('refuses what makes no race', () => {
    expect(miniRace({ ...form, laps: 0 })).toBeNull();
    expect(miniRace({ ...form, laps: 2.5 })).toBeNull();
    expect(miniRace({ ...form, mode: 'time', minutes: 0 })).toBeNull();
    expect(miniRace({ ...form, fuel: true, fuelPerLap: 0 })).toBeNull();
    expect(miniRace({ ...form, fuel: true, fuelPerLap: 101 })).toBeNull();
    expect(miniRace({ ...form, laps: Number.NaN })).toBeNull();
    // Fuel switched off is not checked.
    expect(miniRace({ ...form, fuel: false, fuelPerLap: 0 })).not.toBeNull();
  });
});
