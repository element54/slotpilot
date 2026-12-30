import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  formatClock,
  formatCountdown,
  formatDate,
  formatLapTime,
  formatMonth,
  formatNumber,
  formatRaceClock,
  formatSeconds,
  formatSize,
  formatSpread,
  formatStand,
  formatWhen,
  localDecimal,
  pad,
  formatDays,
} from './format';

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

describe('formatSeconds', () => {
  it('formats seconds as lap times', () => {
    expect(formatSeconds(4.1)).toBe('4.100');
    expect(formatSeconds(64.321)).toBe('1:04.321');
    expect(formatSeconds(null)).toBe('–');
  });

  it('formats spreads with a plus-minus sign', () => {
    expect(formatSpread(0.0485)).toBe('±0.049');
    expect(formatSpread(1.25)).toBe('±1.250');
    expect(formatSpread(null)).toBe('–');
    expect(formatSpread(undefined)).toBe('–');
  });
});

describe('formatStand', () => {
  it('shows how long a car stood with one decimal, halves up', () => {
    expect(formatStand(2_500)).toBe('2.5');
    expect(formatStand(1_150)).toBe('1.2');
    expect(formatStand(1_149)).toBe('1.1');
    expect(formatStand(0)).toBe('0.0');
  });
});

describe('formatCountdown', () => {
  it('counts down in minutes and seconds, rounded up, short as on a card', () => {
    expect(formatCountdown(62_000)).toBe('1:02');
    expect(formatCountdown(2_100)).toBe('0:03');
    expect(formatCountdown(4_500_000)).toBe('75:00');
    expect(formatCountdown(0)).toBe('0:00');
    expect(formatCountdown(-50)).toBe('0:00');
  });
});

describe('dates', () => {
  afterEach(() => vi.unstubAllEnvs());

  it('writes a calendar day in the UI language', () => {
    expect(formatDate('2026-03-01', 'en')).toBe('Mar 1, 2026');
    expect(formatDate('2026-03-01', 'de')).toBe('01.03.2026');
    expect(formatDate('2026-03-01', 'en', 'long')).toBe('March 1, 2026');
    expect(formatDate('2026-03-01', 'de', 'long')).toBe('1. März 2026');
    expect(formatDate('2026-03-01', 'en', 'weekday')).toBe('Sun, Mar 1');
    expect(formatDate('2026-03-01', 'de', 'weekday')).toBe('So., 1. März');
    expect(formatDate('2026-03-01', 'en', 'full')).toBe('Sun, Mar 1, 2026');
    expect(formatDate('2026-03-01', 'de', 'full')).toBe('So., 1. März 2026');
  });

  it('keeps a calendar day the same day wherever the browser is', () => {
    for (const where of ['Pacific/Pago_Pago', 'Pacific/Kiritimati', 'Europe/Berlin']) {
      vi.stubEnv('TZ', where);
      expect(formatDate('2026-03-01', 'de')).toBe('01.03.2026');
      expect(formatDate('2026-01-01', 'en', 'long')).toBe('January 1, 2026');
      expect(formatMonth('2026-03', 'de')).toBe('März 2026');
    }
  });

  it('writes a moment as its local day', () => {
    vi.stubEnv('TZ', 'Europe/Berlin');
    // 23:30 UTC on the last day of February is already March in Berlin.
    expect(formatDate('2026-02-28T23:30:00Z', 'de', 'long')).toBe('1. März 2026');
    expect(formatDate(Date.UTC(2026, 1, 28, 12), 'en')).toBe('Feb 28, 2026');
    vi.stubEnv('TZ', 'America/New_York');
    expect(formatDate('2026-03-01T03:00:00Z', 'de', 'long')).toBe('28. Februar 2026');
  });

  it('writes a month and its year', () => {
    expect(formatMonth('2026-12', 'en')).toBe('December 2026');
    expect(formatMonth('2026-12', 'de')).toBe('Dezember 2026');
    expect(formatMonth(new Date(2026, 4, 31), 'de')).toBe('Mai 2026');
    expect(formatMonth(new Date(2026, 4, 31), 'en')).toBe('May 2026');
  });
});

describe('numbers', () => {
  it('writes a number in the UI language with its decimals', () => {
    expect(formatNumber(1234.5, 'de', 1)).toBe('1.234,5');
    expect(formatNumber(1234.5, 'en', 1)).toBe('1,234.5');
    expect(formatNumber(4.3, 'de', 2)).toBe('4,30');
    expect(formatNumber(2, 'en')).toBe('2');
  });

  it('shows decimals only as needed', () => {
    expect(formatNumber(14, 'de', 1, { upTo: true })).toBe('14');
    expect(formatNumber(14.44, 'de', 1, { upTo: true })).toBe('14,4');
    expect(formatNumber(2.5, 'en', 3, { upTo: true })).toBe('2.5');
  });

  it('leaves thousands ungrouped for times and speeds', () => {
    expect(formatNumber(1234.567, 'de', 2, { grouping: false })).toBe('1234,57');
    expect(formatNumber(1234.567, 'en', 2, { grouping: false })).toBe('1234.57');
  });

  it('puts the language’s decimal separator into a time', () => {
    expect(localDecimal('1:04.321', 'de')).toBe('1:04,321');
    expect(localDecimal('4.100', 'en')).toBe('4.100');
    expect(localDecimal('12', 'de')).toBe('12');
  });

  it('says megabytes with one decimal in the language', () => {
    expect(formatSize(63_201_294, 'de')).toBe('63,2 MB');
    expect(formatSize(63_201_294, 'en')).toBe('63.2 MB');
    expect(formatSize(1_234_000_000, 'de')).toBe('1.234,0 MB');
  });

  it('says small sizes in kilobytes or bytes, never rounded up to a megabyte', () => {
    expect(formatSize(0, 'en')).toBe('0 B');
    expect(formatSize(0, 'de')).toBe('0 B');
    expect(formatSize(512, 'en')).toBe('512 B');
    expect(formatSize(999, 'en')).toBe('999 B');
    expect(formatSize(1_000, 'en')).toBe('1 kB');
    expect(formatSize(4_000, 'en')).toBe('4 kB');
    expect(formatSize(312_400, 'de')).toBe('312 kB');
    expect(formatSize(999_499, 'en')).toBe('999 kB');
    expect(formatSize(999_500, 'en')).toBe('1.0 MB');
    expect(formatSize(1_000_000, 'en')).toBe('1.0 MB');
  });
});

describe('formatDays', () => {
  // Without regard to which kind of space the browser's data has.
  const days = (first: string, last: string, language: string) =>
    formatDays(first, last, language).replace(/\s/g, ' ');

  it('writes what two days share only once', () => {
    expect(days('2026-12-01', '2026-12-24', 'de')).toBe('01.–24.12.2026');
    expect(days('2026-12-01', '2026-12-24', 'en')).toBe('Dec 1 – 24, 2026');
    expect(days('2025-12-25', '2026-12-24', 'de')).toBe('25.12.2025 – 24.12.2026');
  });

  it('writes a single day as such', () => {
    expect(days('2026-12-01', '2026-12-01', 'de')).toBe('01.12.2026');
  });
});
