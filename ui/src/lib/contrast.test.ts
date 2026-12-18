import { describe, expect, it } from 'vitest';
import {
  CONTRAST_PAIRS,
  MIN_CONTRAST,
  contrastRatio,
  contrastWarnings,
  relativeLuminance,
} from './contrast';

describe('relative luminance', () => {
  it('is 0 for black and 1 for white', () => {
    expect(relativeLuminance('#000000')).toBe(0);
    expect(relativeLuminance('#ffffff')).toBe(1);
  });

  it('follows the formula of the guidelines', () => {
    // sRGB 0x80 = 128: ((128/255 + 0.055) / 1.055) ^ 2.4 ≈ 0.2159.
    expect(relativeLuminance('#808080')).toBeCloseTo(0.2159, 4);
    expect(relativeLuminance('#f00')).toBeCloseTo(0.2126, 4);
  });

  it('is null for what is no opaque hex colour', () => {
    expect(relativeLuminance('red')).toBeNull();
    expect(relativeLuminance('rgb(0 0 0)')).toBeNull();
  });
});

describe('contrast ratio', () => {
  it('is 21 for black on white and 1 for equal colours', () => {
    expect(contrastRatio('#000', '#fff')).toBeCloseTo(21, 5);
    expect(contrastRatio('#fff', '#000')).toBeCloseTo(21, 5);
    expect(contrastRatio('#2563eb', '#2563eb')).toBe(1);
  });

  it('matches known pairs', () => {
    // The standard's text on its background in light.
    expect(contrastRatio('#0f172a', '#f1f5f9')).toBeCloseTo(16.3, 1);
    expect(contrastRatio('#777777', '#ffffff')).toBeCloseTo(4.48, 2);
  });

  it('lays a see-through text over its background', () => {
    // Half-transparent black on white is mid grey.
    const half = contrastRatio('#00000080', '#ffffff');
    expect(half).toBeGreaterThan(3);
    expect(half).toBeLessThan(5);
  });

  it('is null for what it cannot read', () => {
    expect(contrastRatio('nope', '#fff')).toBeNull();
  });
});

describe('contrast warnings', () => {
  it('checks text, accent and link against their backgrounds', () => {
    expect(CONTRAST_PAIRS).toEqual([
      { foreground: 'fg', background: 'bg' },
      { foreground: 'fg', background: 'surface' },
      { foreground: 'accent-fg', background: 'accent' },
      { foreground: 'link', background: 'bg' },
      { foreground: 'link', background: 'surface' },
    ]);
    expect(MIN_CONTRAST).toBe(4.5);
  });

  it('has none for the standard', () => {
    expect(contrastWarnings({}, 'light')).toEqual([]);
    expect(contrastWarnings({}, 'dark')).toEqual([]);
  });

  it('warns below 4.5 : 1, with the base for what is not set', () => {
    const warnings = contrastWarnings({ fg: '#999999' }, 'light');
    expect(warnings.map((each) => `${each.foreground}/${each.background}`)).toEqual([
      'fg/bg',
      'fg/surface',
    ]);
    expect(warnings[0].ratio).toBeLessThan(4.5);
  });

  it('warns for the accent text and for links', () => {
    const warnings = contrastWarnings({ accent: '#ffff00', link: '#eeeeee' }, 'light');
    expect(warnings.map((each) => `${each.foreground}/${each.background}`)).toEqual([
      'accent-fg/accent',
      'link/bg',
      'link/surface',
    ]);
  });

  it('takes the scheme’s base values', () => {
    // Light text is fine on the dark base, not on the light one.
    expect(contrastWarnings({ fg: '#eeeeee' }, 'dark')).toEqual([]);
    expect(contrastWarnings({ fg: '#eeeeee' }, 'light')).toHaveLength(2);
  });

  it('skips a value being typed, using the base meanwhile', () => {
    expect(contrastWarnings({ fg: '#99' }, 'light')).toEqual([]);
  });

  it('lays a see-through background over the page’s', () => {
    // A transparent surface shows the background behind it.
    const warnings = contrastWarnings({ surface: '#ffffff00', bg: '#000000' }, 'light');
    expect(warnings.map((each) => `${each.foreground}/${each.background}`)).toContain('fg/surface');
  });
});
