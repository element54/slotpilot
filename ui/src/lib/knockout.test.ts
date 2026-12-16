import { describe, expect, it } from 'vitest';
import { translate, type MessageKey, type Params } from './i18n';
import { knockedOutText, knockoutStatus, raceMark } from './knockout';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

describe('raceMark', () => {
  it('marks the driver out, else finished, else in danger', () => {
    const out = { lap: 3, at_ms: 12_000 };
    expect(raceMark({ finished: false })).toBeNull();
    expect(raceMark({ finished: true })).toBe('finished');
    expect(raceMark({ finished: false, in_danger: true })).toBe('danger');
    expect(raceMark({ finished: false, knocked_out: out, in_danger: true })).toBe('out');
    expect(raceMark({ finished: true, knocked_out: null })).toBe('finished');
  });
});

describe('knockoutStatus', () => {
  it('says how long until the next knock-out, by laps or time', () => {
    expect(knockoutStatus(undefined, t)).toBeNull();
    const laps = { every: { kind: 'laps', laps: 5 }, section: 2, remaining: 3 } as const;
    expect(knockoutStatus({ ...laps, laps_left: 1, in_ms: null }, t)).toBe(
      'Section 2 · knock-out in 1 lap',
    );
    expect(knockoutStatus({ ...laps, laps_left: 4, in_ms: null }, t)).toBe(
      'Section 2 · knock-out in 4 laps',
    );
    const time = {
      every: { kind: 'time', duration_ms: 120_000 },
      section: 1,
      remaining: 4,
    } as const;
    expect(knockoutStatus({ ...time, laps_left: null, in_ms: 41_200 }, t)).toBe(
      'Section 1 · knock-out in 00:42',
    );
  });
});

describe('knockedOutText', () => {
  it('gives the lap and the race clock of the knock-out', () => {
    expect(knockedOutText(undefined, t)).toBe('');
    expect(knockedOutText({ lap: 3, at_s: 141.4 }, t)).toBe('lap 3 · 02:21.4');
  });
});
