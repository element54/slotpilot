import { describe, expect, it } from 'vitest';
import { gridColumns } from './layout';

describe('gridColumns', () => {
  it('puts up to three lanes side by side', () => {
    expect([1, 2, 3].map(gridColumns)).toEqual([1, 2, 3]);
  });

  it('uses two rows for more lanes', () => {
    expect([4, 5, 6, 7, 8].map(gridColumns)).toEqual([2, 3, 3, 4, 4]);
  });

  it('has one column without lanes', () => {
    expect(gridColumns(0)).toBe(1);
  });
});
