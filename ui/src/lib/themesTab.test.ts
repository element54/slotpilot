import { describe, expect, it } from 'vitest';
import type { Appearance, Theme, ThemeSummary } from './api';
import { choiceWith, previewArea, themeActions, themeGroups } from './themesTab';

function summary(id: string, changes: Partial<ThemeSummary> = {}): ThemeSummary {
  const builtin = changes.builtin ?? false;
  return { id, name: id, version: '1', builtin, own: !builtin, ...changes };
}

const standard = summary('standard', { name: 'Standard', version: null, builtin: true });
const neon = summary('slotpilot-neon', { name: 'Neon', builtin: true });
const scanner = summary('slotpilot-scanner', { name: 'Scanner', builtin: true });
const colours = summary('club/colours', { name: 'Club colours' });
const night = summary('bundle/night', { name: 'Night', own: false });
const broken = summary('broken/theme', {
  name: 'Broken',
  problem: { code: 'bad_color', detail: 'not hex', field: 'dark.accent' },
});

const ids = (themes: readonly ThemeSummary[]) => themes.map((theme) => theme.id);

describe('themeGroups', () => {
  it('puts the built-in themes first, the standard at their head, then own ones and those of packages', () => {
    const groups = themeGroups([neon, colours, night, standard, scanner, broken]);
    expect(groups.map(({ group, themes }) => [group, ids(themes)])).toEqual([
      ['builtin', ['standard', 'slotpilot-neon', 'slotpilot-scanner']],
      ['own', ['club/colours', 'broken/theme']],
      ['packages', ['bundle/night']],
    ]);
  });

  it('keeps the group of own themes when it is empty and leaves out an empty one of packages', () => {
    const groups = themeGroups([standard, neon]);
    expect(groups.map(({ group, themes }) => [group, ids(themes)])).toEqual([
      ['builtin', ['standard', 'slotpilot-neon']],
      ['own', []],
    ]);
  });

  it('gives no group while nothing is listed', () => {
    expect(themeGroups([])).toEqual([]);
  });
});

function theme(id: string): Theme {
  return { id, name: id } as Theme;
}

function appearance(
  display: string | null,
  inter: string | null,
  chosen = { display, interface: inter },
): Appearance {
  return {
    chosen,
    display: display === null ? null : theme(display),
    interface: inter === null ? null : theme(inter),
    revision: 1,
  };
}

describe('choiceWith', () => {
  it('chooses a theme for one area and keeps the other', () => {
    expect(choiceWith(appearance('slotpilot-neon', null), 'interface', 'club/colours')).toEqual({
      display: 'slotpilot-neon',
      interface: 'club/colours',
    });
  });

  it('stores the standard as none', () => {
    expect(choiceWith(appearance('slotpilot-neon', 'club/colours'), 'display', 'standard')).toEqual(
      { display: null, interface: 'club/colours' },
    );
  });

  it('keeps what applies in the other area, not a chosen theme that does not', () => {
    const look = appearance(null, null, { display: 'gone/theme', interface: null });
    expect(choiceWith(look, 'interface', 'slotpilot-neon')).toEqual({
      display: null,
      interface: 'slotpilot-neon',
    });
  });
});

describe('themeActions', () => {
  const applied = { display: 'slotpilot-neon', interface: 'standard' };

  it('offers a built-in theme for the areas that do not show it, to copy and to open', () => {
    expect(themeActions(neon, applied)).toEqual(['use_interface', 'copy', 'open']);
    expect(themeActions(standard, applied)).toEqual(['use_display', 'copy', 'open']);
  });

  it('offers to edit only a theme of one’s own', () => {
    expect(themeActions(colours, applied)).toEqual([
      'use_display',
      'use_interface',
      'edit',
      'copy',
      'open',
    ]);
    expect(themeActions(night, applied)).toEqual(['use_display', 'use_interface', 'copy', 'open']);
  });

  it('offers nothing for a theme with a problem', () => {
    expect(themeActions(broken, applied)).toEqual([]);
  });
});

describe('previewArea', () => {
  it('shows the area that has the theme chosen, the display first', () => {
    expect(previewArea('club/colours', { display: null, interface: 'club/colours' })).toBe(
      'interface',
    );
    expect(
      previewArea('club/colours', { display: 'club/colours', interface: 'club/colours' }),
    ).toBe('display');
  });

  it('shows the display for a theme no area has chosen', () => {
    expect(previewArea('club/colours', { display: null, interface: null })).toBe('display');
  });
});
