import { describe, expect, it } from 'vitest';
import { translate, type MessageKey, type Params } from './i18n';
import { pursuitPreview, qualifyingBestText, startGapText } from './pursuit';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

describe('pursuitPreview', () => {
  const gap = (lane: number, gap_ms: number, best_ms: number | null = 4_000) => ({
    lane,
    gap_ms,
    best_ms,
  });

  it('lists the start gaps in the order the lanes start', () => {
    const preview = [gap(0, 2_000), gap(1, 0), gap(2, 4_200, null), gap(3, 0)];
    expect(
      pursuitPreview({ pursuit_preview: preview, pursuit_without_qualifying: false }).map(
        (entry) => entry.lane,
      ),
    ).toEqual([1, 3, 0, 2]);
  });

  it('shows nothing outside a pursuit race or without any qualifying time', () => {
    expect(pursuitPreview({ pursuit_without_qualifying: false })).toEqual([]);
    expect(pursuitPreview({ pursuit_preview: [], pursuit_without_qualifying: false })).toEqual([]);
    // The notice says everyone starts together.
    const untimed = [gap(0, 0, null), gap(1, 0, null)];
    expect(pursuitPreview({ pursuit_preview: untimed, pursuit_without_qualifying: true })).toEqual(
      [],
    );
  });
});

describe('startGapText', () => {
  it('writes a gap as the standings write one, the first start in words', () => {
    expect(startGapText(4_200, t)).toBe('+4.200');
    expect(startGapText(65_300, t)).toBe('+1:05.300');
    expect(startGapText(0, t)).toBe('With the first green');
  });
});

describe('qualifyingBestText', () => {
  it('writes the best lap, or that the driver has no time', () => {
    expect(qualifyingBestText(4_012, t)).toBe('4.012');
    expect(qualifyingBestText(null, t)).toBe('No time');
    expect(qualifyingBestText(undefined, t)).toBe('No time');
  });
});
