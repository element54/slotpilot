import { describe, expect, it } from 'vitest';
import type { ThemeSummary } from '../api';
import { designGroups, initialTab, themeChoices, viewSummary } from './chooser';
import { designs, viewFromPreset } from './route';

describe('initialTab', () => {
  it('shows the presets when there are some', () => {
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

  it('names the theme of its own last, by its name, else its id', () => {
    const own = { ...settings, theme: 'slotpilot-scanner' };
    expect(viewSummary(own, 'Scanner').at(-1)).toEqual({
      key: 'view.display_theme.summary',
      params: { name: 'Scanner' },
    });
    expect(viewSummary({ ...own, design: 'chaos' })).toEqual([
      { key: 'view.display_theme.summary', params: { name: 'slotpilot-scanner' } },
    ]);
    expect(viewSummary(settings, 'Scanner')).not.toContainEqual(
      expect.objectContaining({ key: 'view.display_theme.summary' }),
    );
  });
});

describe('themeChoices', () => {
  const summary = (id: string, builtin: boolean, problem = false): ThemeSummary => ({
    id,
    name: id,
    version: builtin ? null : '1',
    builtin,
    ...(problem ? { problem: { code: 'bad_color' as const, detail: 'broken' } } : {}),
  });
  const themes = [
    summary('standard', true),
    summary('slotpilot-neon', true),
    summary('slotpilot-scanner', true),
    summary('club', false),
    summary('broken', false, true),
  ];
  const ids = (list: ThemeSummary[]) => list.map((theme) => theme.id);

  it('offers the built-in themes and the own ones without a problem', () => {
    const choices = themeChoices(themes, null);
    expect(ids(choices.builtin)).toEqual(['slotpilot-neon', 'slotpilot-scanner']);
    expect(ids(choices.own)).toEqual(['club']);
    expect(choices).toMatchObject({ other: null, missing: false });
    expect(themeChoices(themes, 'standard')).toMatchObject({ other: null, missing: false });
    expect(themeChoices(themes, 'club')).toMatchObject({ other: null, missing: false });
  });

  it('warns of a theme chosen that is missing or has a problem, and keeps it', () => {
    expect(themeChoices(themes, 'gone')).toMatchObject({ other: 'gone', missing: true });
    expect(themeChoices(themes, 'broken')).toMatchObject({ other: 'broken', missing: true });
    expect(themeChoices(themes, 'dark')).toMatchObject({ other: 'dark', missing: true });
  });

  it('keeps a theme chosen without warning while the themes are not known', () => {
    expect(themeChoices(null, 'club')).toEqual({
      builtin: [],
      own: [],
      other: 'club',
      missing: false,
    });
  });
});
