import { describe, expect, it } from 'vitest';
import { initialTab } from './chooser';

describe('initialTab', () => {
  it('shows the saved views when there are some', () => {
    expect(initialTab([{ slug: 'tv' }])).toBe('saved');
  });

  it('sets up a view when none are saved or the list cannot be loaded', () => {
    expect(initialTab([])).toBe('setup');
    expect(initialTab(null)).toBe('setup');
  });
});
