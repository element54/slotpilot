import { describe, expect, it } from 'vitest';
import { layoutToCopy, type BuiltinLayout } from './builtin';
import { starterLayout } from './format';
import { layoutProblems, readLayout } from './validate';

const stack: BuiltinLayout = { layout: starterLayout(), arrangement: 'stack', root: 'tv' };

describe('a layout built in', () => {
  it('is copied as a layout of its own without how it is drawn', () => {
    const copy = layoutToCopy(stack);
    expect(copy).toEqual(starterLayout());
    expect(Object.keys(copy)).toEqual(['variants']);
    expect(layoutProblems(copy)).toEqual([]);
  });

  it('is copied as a copy of its own', () => {
    const copy = layoutToCopy(stack) as { variants: { wide: { gap: number } } };
    copy.variants.wide.gap = 0;
    expect(stack.layout.variants.wide.gap).toBe(24);
  });
});

describe('a layout of a package', () => {
  it('has no arrangement: a package may not say how it is drawn', () => {
    for (const key of ['arrangement', 'root']) {
      const sample = { ...starterLayout(), [key]: key === 'root' ? 'tv' : 'stack' };
      expect(layoutProblems(sample)).toEqual([
        expect.objectContaining({ reason: 'unknown_value', field: `layout.${key}` }),
      ]);
      expect(readLayout(sample)).toBeNull();
    }
    expect('arrangement' in readLayout(starterLayout())!).toBe(false);
  });
});
