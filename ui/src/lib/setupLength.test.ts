import { describe, expect, it } from 'vitest';
import { lengthField, resetLength, setLength } from './setupLength';

describe('lengthField', () => {
  it('shows the profile length until race control changes it', () => {
    const field = lengthField({
      kind: 'race',
      profile: { kind: 'laps', laps: 10 },
      changed: null,
    });
    expect(field).toEqual({
      kind: 'race',
      laps: true,
      label: 'profiles.laps',
      value: 10,
      profile: 10,
      changed: false,
    });
    expect(
      lengthField({
        kind: 'race',
        profile: { kind: 'laps', laps: 10 },
        changed: { kind: 'laps', laps: 15 },
      }),
    ).toMatchObject({ value: 15, profile: 10, changed: true });
  });

  it('counts durations in minutes, named as in the race profile editor', () => {
    expect(
      lengthField({
        kind: 'race',
        profile: { kind: 'time', duration_s: 600 },
        changed: { kind: 'time', duration_s: 450 },
      }),
    ).toMatchObject({ laps: false, label: 'profiles.duration_min', value: 7.5, profile: 10 });
    expect(
      lengthField({
        kind: 'practice',
        profile: { kind: 'time', duration_s: 300 },
        changed: null,
      }),
    ).toMatchObject({ label: 'profiles.practice_limit_min', value: 5 });
    expect(
      lengthField({
        kind: 'qualifying',
        profile: { kind: 'time', duration_s: 120 },
        changed: null,
      }),
    ).toMatchObject({ label: 'profiles.duration_min', value: 2 });
  });

  it('has no field where there is no length to change', () => {
    expect(lengthField(null)).toBeNull();
    expect(lengthField(undefined)).toBeNull();
  });
});

describe('setLength', () => {
  const laps = lengthField({ kind: 'race', profile: { kind: 'laps', laps: 10 }, changed: null })!;
  const time = lengthField({
    kind: 'qualifying',
    profile: { kind: 'time', duration_s: 120 },
    changed: null,
  })!;

  it('sends whole laps from 1', () => {
    expect(setLength(laps, 15)).toEqual({
      type: 'set_length',
      kind: 'race',
      length: { kind: 'laps', laps: 15 },
    });
    for (const wrong of [null, 0, -1, 2.5, Number.NaN]) {
      expect(setLength(laps, wrong)).toBeNull();
    }
  });

  it('sends minutes as seconds to the millisecond', () => {
    expect(setLength(time, 1.5)).toEqual({
      type: 'set_length',
      kind: 'qualifying',
      length: { kind: 'time', duration_s: 90 },
    });
    expect(setLength(time, 1 / 3)).toMatchObject({ length: { duration_s: 20 } });
    for (const wrong of [null, 0, -2, Number.NaN, 0.000001]) {
      expect(setLength(time, wrong)).toBeNull();
    }
  });

  it('takes the length back to the profile', () => {
    expect(resetLength(laps)).toEqual({ type: 'set_length', kind: 'race', length: null });
  });
});
