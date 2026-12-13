import { describe, expect, it } from 'vitest';
import { formatClock, formatLapTime, formatRaceClock, formatWhen, pad } from './format';

describe('pad', () => {
  it('fills with leading zeros', () => {
    expect(pad(5)).toBe('05');
    expect(pad(5, 3)).toBe('005');
    expect(pad(1234, 3)).toBe('1234');
  });
});

describe('formatClock', () => {
  it('shows minutes and whole seconds, rounded down', () => {
    expect(formatClock(0, 'down')).toBe('00:00');
    expect(formatClock(221_999, 'down')).toBe('03:41');
  });

  it('rounds up a countdown, so that it shows 00:00 only at the end', () => {
    expect(formatClock(371_001, 'up')).toBe('06:12');
    expect(formatClock(372_000, 'up')).toBe('06:12');
    expect(formatClock(1, 'up')).toBe('00:01');
  });

  it('adds hours from an hour', () => {
    expect(formatClock(3_741_000, 'down')).toBe('1:02:21');
  });
});

describe('formatLapTime', () => {
  it('shows seconds and milliseconds below a minute', () => {
    expect(formatLapTime(4_000)).toBe('4.000');
    expect(formatLapTime(12_345)).toBe('12.345');
    expect(formatLapTime(7)).toBe('0.007');
  });

  it('adds minutes from a minute', () => {
    expect(formatLapTime(64_321)).toBe('1:04.321');
    expect(formatLapTime(600_000)).toBe('10:00.000');
  });

  it('shows a dash when there is no time', () => {
    expect(formatLapTime(null)).toBe('–');
  });
});

describe('formatRaceClock', () => {
  it('shows minutes, seconds and tenths', () => {
    expect(formatRaceClock(0)).toBe('00:00.0');
    expect(formatRaceClock(141_400)).toBe('02:21.4');
    expect(formatRaceClock(141_499)).toBe('02:21.4');
  });

  it('adds hours from an hour', () => {
    expect(formatRaceClock(3_741_400)).toBe('1:02:21.4');
  });
});

describe('formatWhen', () => {
  it('writes a moment in the UI language, whatever the browser speaks', () => {
    const when = Date.UTC(2026, 11, 11, 12, 0);
    expect(formatWhen(when, 'de')).toBe(
      new Date(when).toLocaleString('de', { dateStyle: 'medium', timeStyle: 'short' }),
    );
    expect(formatWhen(new Date(when).toISOString(), 'en')).toContain('Dec 11, 2026');
    expect(formatWhen(when, 'de')).toContain('11.12.2026');
  });
});
