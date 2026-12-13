import { describe, expect, it } from 'vitest';
import { denseRows, gridColumns, laneColumns, panelColumns } from './layout';

describe('gridColumns', () => {
  it('puts up to three lanes side by side', () => {
    expect([1, 2, 3].map(gridColumns)).toEqual([1, 2, 3]);
  });

  it('uses two rows for more lanes', () => {
    expect([4, 5, 6, 7, 8].map(gridColumns)).toEqual([2, 3, 3, 4, 4]);
  });

  it('uses three rows for more than eight lanes', () => {
    expect([9, 10, 12, 13, 16].map(gridColumns)).toEqual([3, 4, 4, 5, 6]);
  });

  it('has one column without lanes', () => {
    expect(gridColumns(0)).toBe(1);
  });
});

describe('panelColumns', () => {
  it('keeps at most six panels in a column', () => {
    expect([1, 4, 5, 8, 9, 16].map(panelColumns)).toEqual([1, 1, 2, 2, 3, 3]);
  });
});

describe('laneColumns', () => {
  it('gives each lane a column up to eight, then two rows of them', () => {
    expect([1, 8, 9, 16].map(laneColumns)).toEqual([1, 8, 5, 8]);
  });
});

describe('denseRows', () => {
  it('makes the rows dense for more than eight lanes', () => {
    expect([1, 8, 9, 16].map(denseRows)).toEqual([false, false, true, true]);
  });
});
