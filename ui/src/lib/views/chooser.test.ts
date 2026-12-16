import { describe, expect, it } from 'vitest';
import { designGroups, initialTab, viewSummary } from './chooser';
import { designs, viewFromPreset } from './route';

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
    const groupedDesigns = designGroups.flatMap((group) => group.designs);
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

describe('viewSummary', () => {
  const settings = viewFromPreset({ design: 'tv' });

  it('names all lanes, the winner screen and the sound by default', () => {
    expect(viewSummary(settings)).toEqual([
      { key: 'view.summary.all_lanes' },
      { key: 'view.summary.winner' },
      { key: 'view.summary.sound_off' },
    ]);
  });

  it('names the ghost on designs that have it', () => {
    const ghost = { ...settings, ghost: 'track' as const };
    expect(viewSummary({ ...ghost, design: 'cockpit' })).toContainEqual({
      key: 'view.summary.ghost',
    });
    expect(viewSummary(ghost)).not.toContainEqual({ key: 'view.summary.ghost' });
  });

  it('names the lanes chosen counted from 1, or none', () => {
    expect(viewSummary({ ...settings, lanes: [0, 2], winner: false, sound: true })).toEqual([
      { key: 'view.summary.lanes', params: { count: 2, lanes: '1, 3' } },
      { key: 'view.summary.sound_on' },
    ]);
    expect(viewSummary({ ...settings, lanes: [] })[0]).toEqual({ key: 'view.summary.no_lanes' });
  });

  it('says nothing more for designs without lanes', () => {
    expect(viewSummary({ ...settings, design: 'chaos' })).toEqual([]);
    expect(viewSummary({ ...settings, design: 'bracket' })).toEqual([]);
  });
});
