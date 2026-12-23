import { describe, expect, it } from 'vitest';
import { translate, type MessageKey, type Params } from './i18n';
import { pursuitGap, qualifyingBestText, startGapText } from './pursuit';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

describe('pursuitGap', () => {
  const gap = (lane: number, gap_ms: number, best_ms: number | null = 4_000) => ({
    lane,
    gap_ms,
    best_ms,
  });
  const preview = [gap(0, 2_000), gap(2, 4_200, null)];

  it('gives a lane its start gap', () => {
    const snapshot = { pursuit_preview: preview, pursuit_without_qualifying: false };
    expect(pursuitGap(snapshot, 2)).toEqual(gap(2, 4_200, null));
    // A lane without a driver starts nobody.
    expect(pursuitGap(snapshot, 1)).toBeNull();
  });

  it('gives none outside a pursuit race or without any qualifying time', () => {
    expect(pursuitGap({ pursuit_without_qualifying: false }, 0)).toBeNull();
    // The notice says everyone starts together.
    expect(
      pursuitGap({ pursuit_preview: preview, pursuit_without_qualifying: true }, 0),
    ).toBeNull();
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
