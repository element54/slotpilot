import { describe, expect, it } from 'vitest';
import { activeAfterKey, firstPickable, listPlace } from './combo';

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

  it('passes over entries that cannot be picked', () => {
    const skips = (index: number) => index === 1 || index === 2;
    expect(activeAfterKey(0, 4, 'ArrowDown', skips)).toBe(3);
    expect(activeAfterKey(3, 4, 'ArrowUp', skips)).toBe(0);
    expect(activeAfterKey(-1, 4, 'ArrowDown', (index) => index === 0)).toBe(1);
  });

  it('has nothing active when no entry can be picked', () => {
    expect(activeAfterKey(-1, 3, 'ArrowDown', () => true)).toBe(-1);
  });
});

describe('firstPickable', () => {
  it('finds the first entry not disabled', () => {
    const options = [
      { value: 'a', text: 'A', disabled: true },
      { value: 'b', text: 'B' },
    ];
    expect(firstPickable(options)).toBe(1);
    expect(firstPickable([options[0]])).toBe(-1);
    expect(firstPickable([])).toBe(-1);
  });

  it('never makes something new by itself', () => {
    const create = { value: '+', text: 'Enter as a guest', creates: true };
    expect(firstPickable([create])).toBe(-1);
    expect(firstPickable([{ value: 'a', text: 'A' }, create])).toBe(0);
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
