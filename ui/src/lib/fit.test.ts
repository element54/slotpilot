import { describe, expect, it } from 'vitest';
import { fitHeight, fitLargest, fitPlan } from './fit';

describe('fitting a line of print', () => {
  it('keeps the size of a line that fits', () => {
    expect(fitPlan(100, 200, 0.45, 0.7)).toEqual({ scale: 1, wrap: false });
    expect(fitPlan(200, 200, 0.45, 0.7)).toEqual({ scale: 1, wrap: false });
  });

  it('makes a line that is too wide smaller until it fits', () => {
    expect(fitPlan(400, 200, 0.45, 0.7)).toEqual({ scale: 0.5, wrap: false });
  });

  it('wraps a line still too wide at the smallest size, a little larger again', () => {
    expect(fitPlan(1000, 200, 0.45, 0.7)).toEqual({ scale: 0.7, wrap: true });
  });

  it('wraps at the smallest size where it is told to', () => {
    expect(fitPlan(1000, 200, 0.5, 0.5)).toEqual({ scale: 0.5, wrap: true });
    // Never larger than the size itself, never smaller than the smallest.
    expect(fitPlan(1000, 200, 0.5, 1.5)).toEqual({ scale: 1, wrap: true });
    expect(fitPlan(1000, 200, 0.5, 0.2)).toEqual({ scale: 0.5, wrap: true });
  });

  it('leaves a line alone that has no width to measure', () => {
    expect(fitPlan(0, 200, 0.5, 0.5)).toEqual({ scale: 1, wrap: false });
    expect(fitPlan(100, 0, 0.5, 0.5)).toEqual({ scale: 1, wrap: false });
  });
});

describe('fitting cards into a height', () => {
  /** A box of cards `available` high whose content is `cards` high at full
   * size and scales with `--fit`, plus `fixed` pixels that do not (lines
   * and borders). */
  function box(available: number, cards: number, fixed = 0) {
    let fit = 1;
    let height = 'auto';
    return {
      get fit() {
        return fit;
      },
      get height() {
        return height;
      },
      get scrollHeight() {
        return Math.ceil(cards * fit + fixed);
      },
      clientHeight: available,
      style: {
        setProperty(name: string, value: string) {
          if (name === '--fit') fit = Number(value);
          if (name === '--fit-height') height = value;
        },
      },
    };
  }

  it('leaves cards that fit at their full size', () => {
    const cards = box(500, 400);
    expect(fitHeight([cards])).toBe(1);
    expect(cards.fit).toBe(1);
  });

  it('draws cards that are too high smaller until they fit', () => {
    const cards = box(500, 1000);
    expect(fitHeight([cards])).toBe(0.5);
    expect(cards.fit).toBe(0.5);
  });

  it('takes the pixels that do not shrink into account', () => {
    const cards = box(500, 1000, 20);
    fitHeight([cards]);
    expect(cards.scrollHeight).toBeLessThanOrEqual(500);
    expect(cards.fit).toBeGreaterThan(0.45);
  });

  it('corrects the share until much that does not shrink fits as well', () => {
    const cards = box(150, 300, 50);
    fitHeight([cards]);
    expect(cards.scrollHeight).toBeLessThanOrEqual(150);
  });

  it('measures at full size again, so cards that fit once more grow back', () => {
    const fewer = box(500, 300);
    fewer.style.setProperty('--fit', '0.5');
    expect(fitHeight([fewer])).toBe(1);
    expect(fewer.fit).toBe(1);
  });

  it('never goes below the smallest share', () => {
    const cards = box(100, 1000);
    expect(fitHeight([cards], 0.3)).toBe(0.3);
    expect(cards.fit).toBe(0.3);
  });

  it('fits several boxes at the share of the fullest, so that they line up', () => {
    const full = box(500, 1000);
    const light = box(500, 300);
    expect(fitHeight([full, light])).toBe(0.5);
    expect(full.fit).toBe(0.5);
    expect(light.fit).toBe(0.5);
  });

  it('makes all boxes as high as the highest content', () => {
    const full = box(500, 1000);
    const light = box(500, 300);
    fitHeight([full, light]);
    expect(full.height).toBe('500px');
    expect(light.height).toBe('500px');
    const fits = box(500, 200);
    const less = box(500, 100);
    fitHeight([fits, less]);
    expect(less.height).toBe('200px');
  });

  it('leaves no boxes alone', () => {
    expect(fitHeight([])).toBe(1);
  });
});

describe('fitting one element by itself', () => {
  /** An element 100 wide and `available` high with a line 20 high at full
   * size above words `words` wide, which wrap into lines 10 high. */
  function cell(available: number, words: number[], longest = 0) {
    let fit = 1;
    return {
      get fit() {
        return fit;
      },
      get scrollHeight() {
        let lines = words.length > 0 ? 1 : 0;
        let used = 0;
        for (const word of words) {
          if (used + word * fit > 100) {
            lines++;
            used = 0;
          }
          used += word * fit;
        }
        return Math.ceil((20 + 10 * lines) * fit);
      },
      clientHeight: available,
      get scrollWidth() {
        return Math.max(100, Math.ceil(longest * fit));
      },
      clientWidth: 100,
      style: {
        setProperty(_: string, value: string) {
          fit = Number(value);
        },
      },
    };
  }

  it('keeps the size of what fits', () => {
    const fits = cell(40, [60, 60]);
    expect(fitLargest(fits)).toBe(1);
    expect(fits.fit).toBe(1);
  });

  it('takes the largest share it fits in at, where lines no longer wrap', () => {
    // 40 high at full size, but its words fit one line from 0.83 on.
    const low = cell(24, [60, 60]);
    expect(fitLargest(low)).toBeGreaterThan(0.75);
    expect(low.scrollHeight).toBeLessThanOrEqual(25);
    expect(low.fit).toBeLessThanOrEqual(0.84);
  });

  it('makes a line too wide for it smaller too', () => {
    const wide = cell(40, [], 160);
    fitLargest(wide);
    expect(wide.scrollWidth).toBeLessThanOrEqual(101);
    expect(wide.fit).toBeGreaterThan(0.58);
  });

  it('never goes below the smallest share', () => {
    expect(fitLargest(cell(2, [60]), 0.3)).toBe(0.3);
  });
});
