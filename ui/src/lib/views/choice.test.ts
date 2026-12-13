import { describe, expect, it } from 'vitest';
import { kindChoice } from './choice';

const choice = kindChoice(['a', 'b', 'c', 'd'] as const, ['a', 'b', 'c']);

describe('kindChoice', () => {
  it('keeps the known kinds in list order, without duplicates', () => {
    expect(choice.from(['c', 'x', 'a', 'c'])).toEqual(['a', 'c']);
  });

  it('reads a link parameter, the defaults when it is not given', () => {
    expect(choice.parse(null)).toEqual(['a', 'b', 'c']);
    expect(choice.parse('')).toEqual([]);
    expect(choice.parse('d, b,bogus,b')).toEqual(['b', 'd']);
  });

  it('writes a link parameter, none for the defaults', () => {
    expect(choice.format(['c', 'b', 'a'])).toBeNull();
    expect(choice.format([])).toBe('');
    expect(choice.format(['d', 'a'])).toBe('a,d');
    expect(choice.parse(choice.format(['d', 'a']))).toEqual(['a', 'd']);
  });

  it('switches a kind on or off', () => {
    expect(choice.toggle(['c'], 'a')).toEqual(['a', 'c']);
    expect(choice.toggle(['a', 'c'], 'a')).toEqual(['c']);
  });

  it('hands out a fresh list of the defaults', () => {
    const parsed = choice.parse(null);
    parsed.pop();
    expect(choice.parse(null)).toEqual(['a', 'b', 'c']);
  });
});
