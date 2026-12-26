import { describe, expect, it } from 'vitest';
import { arrowAfterMove, moveChoice } from './reorder';

describe('moveChoice', () => {
  const list = ['a', 'b', 'c'];

  it('moves a row up and down and leaves the list given as it is', () => {
    expect(moveChoice(list, 1, -1)).toEqual(['b', 'a', 'c']);
    expect(moveChoice(list, 1, 1)).toEqual(['a', 'c', 'b']);
    expect(list).toEqual(['a', 'b', 'c']);
  });

  it('moves nothing past either end, nor a row that is not there', () => {
    expect(moveChoice(list, 0, -1)).toBe(list);
    expect(moveChoice(list, 2, 1)).toBe(list);
    expect(moveChoice(list, -1, 1)).toBe(list);
    expect(moveChoice(list, 3, -1)).toBe(list);
  });
});

describe('arrowAfterMove', () => {
  it('stays on the arrow pressed', () => {
    expect(arrowAfterMove(1, 4, -1)).toBe(-1);
    expect(arrowAfterMove(2, 4, 1)).toBe(1);
  });

  it('goes to the other arrow at either end', () => {
    expect(arrowAfterMove(0, 4, -1)).toBe(1);
    expect(arrowAfterMove(3, 4, 1)).toBe(-1);
    expect(arrowAfterMove(0, 2, -1)).toBe(1);
    expect(arrowAfterMove(1, 2, 1)).toBe(-1);
  });
});
