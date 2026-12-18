// The view chooser's two tabs: the presets, which anyone may
// open or show as a QR code, and setting up a view. The groups its designs
// are offered in as tiles are the directory's (`viewGroups` in
// `directory.ts`).

import type { ThemeSummary } from '../api';
import type { MessageKey, Params } from '../i18n';
import { STANDARD_THEME } from '../appearance/state.svelte';
import { viewEntry } from './directory';
import type { ViewSettings } from './route';

export type ChooserTab = 'saved' | 'setup';

export const chooserTabs: readonly ChooserTab[] = ['saved', 'setup'];

/** The tab shown first: the presets, unless there are none or they
 * could not be loaded (`null`). */
export function initialTab(presets: readonly unknown[] | null): ChooserTab {
  return presets !== null && presets.length > 0 ? 'saved' : 'setup';
}

/** A part of the short line that sums up a view, as a text to translate. */
export interface SummaryPart {
  key: MessageKey;
  params?: Params;
}

/** What the action bar says about the view being set up, besides its
 * name: its lanes, the winner screen, the ghost and whether it plays
 * sound, as far as its entry in the directory has them; and its own
 * theme, named `themeName`, if it has one. */
export function viewSummary(
  settings: ViewSettings,
  themeName: string | null = null,
): SummaryPart[] {
  const theme: SummaryPart[] =
    settings.theme === null
      ? []
      : [{ key: 'view.display_theme.summary', params: { name: themeName ?? settings.theme } }];
  const entry = viewEntry(settings.design);
  if (entry === null || !entry.lanes) return theme;
  const { lanes } = settings;
  const parts: SummaryPart[] = [
    lanes === null
      ? { key: 'view.summary.all_lanes' }
      : lanes.length === 0
        ? { key: 'view.summary.no_lanes' }
        : {
            key: 'view.summary.lanes',
            params: { count: lanes.length, lanes: lanes.map((lane) => lane + 1).join(', ') },
          },
  ];
  if (settings.winner) parts.push({ key: 'view.summary.winner' });
  if (settings.ghost !== 'off' && entry.ghost) {
    parts.push({ key: 'view.summary.ghost' });
  }
  parts.push({ key: settings.sound ? 'view.summary.sound_on' : 'view.summary.sound_off' });
  return [...parts, ...theme];
}

/** The themes a view may choose as its own, besides the installation's
 * (`null`) and the standard (`standard`). */
export interface ThemeChoices {
  /** Those built into SlotPilot. */
  builtin: ThemeSummary[];
  /** The club's own, those without a problem. */
  own: ThemeSummary[];
  /** The id chosen when it is none of these: kept as a choice so that
   * nothing changes it unasked. */
  other: string | null;
  /** Whether `other` is known to be missing or to have a problem: the
   * display then shows the installation's theme. */
  missing: boolean;
}

/** What the chooser offers as a view's theme from `themes`
 * (`GET /api/themes`; `null` while not known), with `chosen` the theme
 * chosen. */
export function themeChoices(
  themes: readonly ThemeSummary[] | null,
  chosen: string | null,
): ThemeChoices {
  const usable = (themes ?? []).filter(
    (theme) => theme.id !== STANDARD_THEME && theme.problem === undefined,
  );
  const builtin = usable.filter((theme) => theme.builtin);
  const own = usable.filter((theme) => !theme.builtin);
  const other =
    chosen === null || chosen === STANDARD_THEME || usable.some((theme) => theme.id === chosen)
      ? null
      : chosen;
  return { builtin, own, other, missing: other !== null && themes !== null };
}
