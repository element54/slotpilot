import { describe, expect, it } from 'vitest';
import type { ResultSummary } from './api';
import { translate } from './i18n';
import {
  formatSeconds,
  groupRuns,
  raceProfileName,
  resultLength,
  resultTitle,
  markedLapTimes,
} from './results';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

function summary(id: number, run: string, extra: Partial<ResultSummary> = {}): ResultSummary {
  return {
    id,
    run,
    kind: 'race',
    heat: null,
    started_at: '2026-12-06T14:00:00Z',
    ended_at: '2026-12-06T14:05:00Z',
    track: { id: 'home', name: 'Home' },
    race_profile: { id: 'short', name: 'Short' },
    length: { kind: 'laps', laps: 10 },
    winner: null,
    entries: 2,
    ...extra,
  };
}

describe('results', () => {
  it('names a result by its kind and heat', () => {
    expect(resultTitle(summary(1, 'a'), t)).toBe('Race');
    expect(resultTitle(summary(1, 'a', { kind: 'practice' }), t)).toBe('Practice');
    expect(
      resultTitle(summary(1, 'a', { kind: 'heat', heat: { number: 3, round: 'heats' } }), t),
    ).toBe('Race in heats: heat 3');
    expect(
      resultTitle(summary(1, 'a', { kind: 'heat', heat: { number: 4, round: 'final' } }), t),
    ).toBe('Race in heats: final (heat 4)');
    expect(resultTitle(summary(1, 'a', { kind: 'meeting' }), t)).toBe('Race in heats: overall');
    expect(resultTitle(summary(1, 'a', { mini: true }), t)).toBe('Mini race');
  });

  it('names the race profile, or none for a mini race', () => {
    expect(raceProfileName(summary(1, 'a'), t)).toBe('Short');
    expect(
      raceProfileName(summary(1, 'a', { mini: true, race_profile: { id: '', name: '' } }), t),
    ).toBe('Mini race');
  });

  it('describes the length', () => {
    expect(resultLength({ kind: 'laps', laps: 10 }, t)).toBe('10 laps');
    expect(resultLength({ kind: 'time', duration_s: 300 }, t)).toBe('05:00');
    expect(resultLength(null, t)).toBe('');
  });

  it('formats seconds as lap times', () => {
    expect(formatSeconds(4.1)).toBe('4.100');
    expect(formatSeconds(64.321)).toBe('1:04.321');
    expect(formatSeconds(null)).toBe('–');
  });

  it('groups the results of a run, overall result first', () => {
    const list = [
      summary(5, 'm', { kind: 'meeting' }),
      summary(4, 'm', { kind: 'heat' }),
      summary(3, 'r'),
      summary(2, 'm', { kind: 'heat' }),
    ];
    expect(groupRuns(list).map((group) => group.map((r) => r.id))).toEqual([[5, 4, 2], [3]]);
  });

  it('marks the best lap of each driver', () => {
    expect(markedLapTimes([4.2, 4.0, 4.1])).toEqual([
      { lap: 1, time: 4.2, best: false },
      { lap: 2, time: 4.0, best: true },
      { lap: 3, time: 4.1, best: false },
    ]);
    expect(markedLapTimes([])).toEqual([]);
  });
});
