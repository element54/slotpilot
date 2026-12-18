import { describe, expect, it } from 'vitest';
import { initialScheme } from './theme';

describe('initialScheme', () => {
  it('uses a saved choice', () => {
    expect(initialScheme('light', true)).toBe('light');
    expect(initialScheme('dark', false)).toBe('dark');
  });

  it('follows the system without a valid saved choice', () => {
    expect(initialScheme(null, true)).toBe('dark');
    expect(initialScheme(null, false)).toBe('light');
    expect(initialScheme('purple', true)).toBe('dark');
  });
});
