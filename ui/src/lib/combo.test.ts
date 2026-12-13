import { describe, expect, it } from 'vitest';
import { activeAfterKey, listPlace } from './combo';

describe('activeAfterKey', () => {
  it('moves down and up in a circle', () => {
    expect(activeAfterKey(-1, 3, 'ArrowDown')).toBe(0);
    expect(activeAfterKey(0, 3, 'ArrowDown')).toBe(1);
    expect(activeAfterKey(2, 3, 'ArrowDown')).toBe(0);
    expect(activeAfterKey(-1, 3, 'ArrowUp')).toBe(2);
    expect(activeAfterKey(0, 3, 'ArrowUp')).toBe(2);
  });

  it('has nothing active in an empty list', () => {
    expect(activeAfterKey(-1, 0, 'ArrowDown')).toBe(-1);
    expect(activeAfterKey(-1, 0, 'ArrowUp')).toBe(-1);
  });

  it('starts afresh when the list became shorter', () => {
    expect(activeAfterKey(5, 3, 'ArrowDown')).toBe(0);
  });
});

describe('listPlace', () => {
  const field = { left: 20, top: 100, bottom: 136, width: 90 };

  it('opens below the field, at least as wide as it', () => {
    expect(listPlace(field, 800)).toEqual({ left: 20, minWidth: 90, top: 140, bottom: null });
  });

  it('opens above the field when there is more room there', () => {
    const low = { left: 20, top: 700, bottom: 736, width: 90 };
    expect(listPlace(low, 800)).toEqual({ left: 20, minWidth: 90, top: null, bottom: 104 });
  });

  it('stays below when the room there is enough', () => {
    const middle = { left: 20, top: 500, bottom: 536, width: 90 };
    expect(listPlace(middle, 800).top).toBe(540);
  });
});
