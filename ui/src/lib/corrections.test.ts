import { describe, expect, it } from 'vitest';
import {
  MAX_LAP_ADJUSTMENT,
  correctionFromInput,
  lapAdjustmentProblem,
  correctionsOfHeat,
  correctionText,
  revocableCorrections,
  revocableResultCorrections,
  resultCorrectable,
} from './corrections';
import type { ResultCorrectionKind } from './api';
import { formatNumber } from './format';
import { translate } from './i18n';
import { limitParams } from './limits';
import type { CorrectionEntry } from './protocol';

const en = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);
const de = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('de', key, params);

describe('correctionText', () => {
  it('says what a correction does', () => {
    expect(correctionText({ kind: 'split_lap', lap: 3 }, en)).toBe('lap 3 split in two');
    expect(correctionText({ kind: 'remove_lap', lap: 2 }, en)).toBe('lap 2 struck');
    expect(correctionText({ kind: 'set_lap_time', lap: 4, time_ms: 4250 }, en)).toBe(
      'lap 4 set to 4.250',
    );
    expect(correctionText({ kind: 'adjust_laps', laps: 2 }, en)).toBe('2 laps added');
    expect(correctionText({ kind: 'adjust_laps', laps: -1 }, en)).toBe('1 lap taken off');
    expect(correctionText({ kind: 'remove_lap', lap: 2 }, de)).toBe('Runde 2 gestrichen');
  });

  it('says it for saved results, which have the same shape', () => {
    const saved: ResultCorrectionKind = { kind: 'set_lap_time', lap: 1, time_ms: 3_500 };
    expect(correctionText(saved, en)).toBe('lap 1 set to 3.500');
  });
});

describe('correctionFromInput', () => {
  it('needs a lap from 1, a time above 0 and laps other than 0', () => {
    expect(correctionFromInput('split_lap', 2, 0)).toEqual({ kind: 'split_lap', lap: 2 });
    expect(correctionFromInput('remove_lap', 0, 0)).toBeNull();
    expect(correctionFromInput('remove_lap', 1.5, 0)).toBeNull();
    expect(correctionFromInput('set_lap_time', 3, 4.2505)).toEqual({
      kind: 'set_lap_time',
      lap: 3,
      time_ms: 4251,
    });
    expect(correctionFromInput('set_lap_time', 3, 0)).toBeNull();
    expect(correctionFromInput('adjust_laps', 0, -2)).toEqual({ kind: 'adjust_laps', laps: -2 });
    expect(correctionFromInput('adjust_laps', 0, 0)).toBeNull();
    expect(correctionFromInput('adjust_laps', 0, 1.5)).toBeNull();
  });

  it('adds or takes off at most as many laps as the service takes', () => {
    expect(MAX_LAP_ADJUSTMENT).toBe(10_000);
    for (const laps of [10_000, -10_000]) {
      expect(correctionFromInput('adjust_laps', 0, laps)).toEqual({ kind: 'adjust_laps', laps });
      expect(lapAdjustmentProblem(laps)).toBeNull();
    }
    for (const laps of [10_001, -10_001]) {
      expect(correctionFromInput('adjust_laps', 0, laps)).toBeNull();
      expect(lapAdjustmentProblem(laps)).toBe('corrections.too_many_laps');
    }
    // Nothing typed yet, or nothing to add, is no mistake to point out.
    expect(lapAdjustmentProblem(0)).toBeNull();
    expect(lapAdjustmentProblem(Number.NaN)).toBeNull();
  });

  it('names the most laps in the words of each language', () => {
    expect(en('corrections.too_many_laps', limitParams)).toContain(
      formatNumber(MAX_LAP_ADJUSTMENT, 'en'),
    );
    expect(de('corrections.too_many_laps', limitParams)).toContain(
      formatNumber(MAX_LAP_ADJUSTMENT, 'de'),
    );
  });
});

describe('corrections of a run', () => {
  const entry = (
    id: number,
    lane: number,
    heat: number | null,
    revoked = false,
  ): CorrectionEntry => ({
    id,
    heat,
    lane,
    correction: { kind: 'adjust_laps', laps: 1 },
    revoked,
  });

  it('lists those of the heat newest first', () => {
    const all = [entry(0, 0, 0), entry(0, 1, 1), entry(1, 0, 0)];
    expect(correctionsOfHeat(all, 0).map((c) => c.id)).toEqual([1, 0]);
    expect(correctionsOfHeat([entry(0, 0, null)], null)).toHaveLength(1);
  });

  it('takes back only the latest in force of each lane', () => {
    const all = [entry(0, 0, null), entry(1, 1, null), entry(2, 0, null), entry(3, 1, null, true)];
    expect([...revocableCorrections(all)].sort()).toEqual([1, 2]);
  });
});

describe('corrections of saved results', () => {
  it('are made in races, heats and qualifying', () => {
    expect(resultCorrectable('race')).toBe(true);
    expect(resultCorrectable('heat')).toBe(true);
    expect(resultCorrectable('qualifying')).toBe(true);
    expect(resultCorrectable('practice')).toBe(false);
    expect(resultCorrectable('meeting')).toBe(false);
  });

  it('are taken back latest first per entry', () => {
    const made = (id: number, lane: number, revoked = false) => ({
      id,
      lane,
      driver: lane === 1 ? null : { id: 7, name: 'Anna', short_name: 'ANN' },
      correction: { kind: 'adjust_laps' as const, laps: 1 },
      revoked,
      at_s: null,
    });
    const all = [made(0, 1), made(1, 2), made(2, 2), made(3, 1, true)];
    expect([...revocableResultCorrections(all)].sort()).toEqual([0, 2]);
  });
});
