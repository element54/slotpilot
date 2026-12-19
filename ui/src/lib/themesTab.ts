// The themes tab of the extensions page (ThemesTab.svelte): the list in
// groups, what the preview beside it offers for a theme, the choice when a
// theme is used for one area, and the area the preview shows first. The
// texts of problems, names and the choice as the service keeps it are in
// extensions.ts.

import type { Appearance, ChosenThemes, ThemeSummary } from './api';
import { STANDARD_THEME } from './appearance/state.svelte';
import { areas, type Area } from './designValues';
import { choiceOf, chosenOf, mayEdit } from './extensions';

/** The groups of the list: built in (the standard first), one's own (made
 * with the editor) and those of uploaded packages. */
export type ThemeGroup = 'builtin' | 'own' | 'packages';

/** The themes in their groups, each in the order of the list, the standard
 * at the head of the built-in ones. The group of own themes shows also
 * when it is empty (it says how to make one); the one of packages only
 * when it has some. Nothing while nothing is listed. */
export function themeGroups(
  themes: readonly ThemeSummary[],
): { group: ThemeGroup; themes: ThemeSummary[] }[] {
  if (themes.length === 0) return [];
  const builtin = themes.filter((theme) => theme.builtin);
  const groups: { group: ThemeGroup; themes: ThemeSummary[] }[] = [
    {
      group: 'builtin',
      themes: [
        ...builtin.filter((theme) => theme.id === STANDARD_THEME),
        ...builtin.filter((theme) => theme.id !== STANDARD_THEME),
      ],
    },
    { group: 'own', themes: themes.filter((theme) => !theme.builtin && theme.own) },
  ];
  const packages = themes.filter((theme) => !theme.builtin && !theme.own);
  if (packages.length > 0) groups.push({ group: 'packages', themes: packages });
  return groups;
}

/** The choice that gives `area` the theme `id` and keeps what applies in
 * the other area (a chosen theme that is gone or has a problem would be
 * refused, so that area gets the standard it shows). */
export function choiceWith(appearance: Appearance, area: Area, id: string): ChosenThemes {
  return chosenOf({ ...choiceOf(appearance), [area]: id });
}

/** What the preview offers for a theme: to use it for an area that does
 * not show it, to edit it (one's own), to copy it, and to open a race view
 * with it. Nothing for a theme with a problem. */
export type ThemeAction = 'use_display' | 'use_interface' | 'edit' | 'copy' | 'open';

/** The actions for `theme`, given the theme that applies per area
 * (`choiceOf`). */
export function themeActions(theme: ThemeSummary, applied: Record<Area, string>): ThemeAction[] {
  if (theme.problem) return [];
  const actions: ThemeAction[] = areas
    .filter((area) => applied[area] !== theme.id)
    .map((area) => `use_${area}` as const);
  if (mayEdit(theme)) actions.push('edit');
  actions.push('copy', 'open');
  return actions;
}

/** The area the preview shows first for the theme `id`: the one that has
 * it chosen, the display first; the display for a theme no area has. */
export function previewArea(id: string, chosen: ChosenThemes): Area {
  return areas.find((area) => chosen[area] === id) ?? 'display';
}
