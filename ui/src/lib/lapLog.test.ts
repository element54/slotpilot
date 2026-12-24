import { describe, expect, it } from 'vitest';
import { lapQuery, lapsExportUrl, type LoggedLap } from './api';
import { translate } from './i18n';
import {
  distanceText,
  lapPeriod,
  lapRange,
  lapRunText,
  noLapFilter,
  reasonText,
  trackNames,
} from './lapLog';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);
const now = new Date(2026, 11, 24, 12);

describe('the filter', () => {
  it('asks for everything unless something is chosen', () => {
    expect(lapRange(noLapFilter, now)).toEqual({});
    expect(lapQuery({})).toBe('');
  });

  it('asks for what is chosen, the last day whole', () => {
    const range = lapRange(
      {
        ...noLapFilter,
        period: 'custom',
        from: '2026-12-01',
        to: '2026-12-02',
        track: 'my club',
        lane: '2',
        driver: 'unknown',
        car: '7',
        kind: 'free',
        state: 'free',
        origin: 'measured',
      },
      now,
    );
    expect(range).toEqual({
      from: new Date(2026, 11, 1).toISOString().replace('.000', ''),
      to: new Date(2026, 11, 3).toISOString().replace('.000', ''),
      track: 'my club',
      lane: 2,
      driver: 'unknown',
      car: 7,
      kind: 'free',
      state: 'free',
      origin: 'measured',
    });
    expect(lapsExportUrl({ track: 'my club', lane: 2 })).toBe(
      '/api/laps/export.csv?track=my+club&lane=2',
    );
  });
});

describe('the period to delete', () => {
  const instant = (day: number) => new Date(2026, 11, day).toISOString().replace('.000', '');

  it('holds both days', () => {
    expect(lapPeriod('2026-12-01', '2026-12-01')).toEqual({ from: instant(1), to: instant(2) });
  });

  it('begins with the first lap without a first day', () => {
    expect(lapPeriod('', '2026-12-01')).toEqual({ from: '1970-01-01T00:00:00Z', to: instant(2) });
  });

  it('needs a last day that is not before the first', () => {
    expect(lapPeriod('2026-12-01', '')).toBeNull();
    expect(lapPeriod('2026-12-03', '2026-12-01')).toBeNull();
  });
});

describe('the words', () => {
  const lap = { kind: 'race', heat: null, run_name: null } as LoggedLap;

  it('say what a lap was driven in', () => {
    expect(lapRunText(lap, t)).toBe('Race');
    expect(lapRunText({ ...lap, kind: 'free' }, t)).toBe('Free driving');
    expect(lapRunText({ ...lap, heat: 2 }, t)).toBe('Heat 2');
    expect(lapRunText({ ...lap, heat: 2, run_name: 'Club race' }, t)).toContain('Club race');
  });

  it('give a way in metres, then in kilometres', () => {
    expect(distanceText(0, 'en')).toBe('0.0 m');
    expect(distanceText(999_900, 'en')).toBe('999.9 m');
    expect(distanceText(12_345_678, 'de')).toBe('12,3 km');
  });

  it('name each reason, also one of a newer service', () => {
    expect(reasonText('too_soon', t)).toBe('Under the minimum lap time');
    expect(reasonText('teleported', t)).toBe('teleported');
  });

  it('name tracks by their id', () => {
    expect(trackNames([{ id: 'club', name: 'Club' }]).get('club')).toBe('Club');
  });
});
