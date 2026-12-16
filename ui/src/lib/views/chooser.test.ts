import { describe, expect, it } from 'vitest';
import { designGroups, groupedDesigns, initialTab } from './chooser';
import { designs } from './route';

describe('initialTab', () => {
  it('shows the saved views when there are some', () => {
    expect(initialTab([{ slug: 'tv' }])).toBe('saved');
  });

  it('sets up a view when none are saved or the list cannot be loaded', () => {
    expect(initialTab([])).toBe('setup');
    expect(initialTab(null)).toBe('setup');
  });
});

describe('designGroups', () => {
  it('offers every design in exactly one group', () => {
    expect(new Set(groupedDesigns).size).toBe(groupedDesigns.length);
    expect([...groupedDesigns].sort()).toEqual([...designs].sort());
  });

  it('groups big screens, drivers, analog and others', () => {
    expect(designGroups.map((group) => [group.id, [...group.designs]])).toEqual([
      ['big', ['tv', 'tower']],
      ['driver', ['cockpit', 'columns', 'phone']],
      ['analog', ['sport', 'chrono', 'vintage']],
      ['other', ['chaos', 'bracket']],
    ]);
  });
});
