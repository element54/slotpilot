// The browser settings page: what the service opens in a browser on its
// machine once it has started: the start page and any number of presets,
// each a box to tick.

import type { BrowserSettings, BrowserTarget } from './api';

/** What to save with the start page ticked (`home`) and the presets by
 * slug (`checked`): the start page first, then the presets in the order of
 * `presets`; one not among them is left out. Nothing ticked is an empty
 * list, which opens nothing. */
export function browserSettingsToSave(
  home: boolean,
  checked: readonly string[],
  presets: readonly { slug: string }[],
): BrowserSettings {
  const open: BrowserTarget[] = home ? [{ kind: 'home' }] : [];
  for (const { slug } of presets) {
    if (checked.includes(slug)) open.push({ kind: 'preset', slug });
  }
  return { open };
}

/** The boxes to show ticked for the saved `settings`: the start page, and
 * the saved presets that still exist (one deleted since the service skips
 * at the start). */
export function checkedTargets(
  settings: BrowserSettings,
  presets: readonly { slug: string }[],
): { home: boolean; presets: string[] } {
  const saved = new Set<string>();
  let home = false;
  for (const target of settings.open) {
    if (target.kind === 'home') home = true;
    else saved.add(target.slug);
  }
  return { home, presets: presets.map(({ slug }) => slug).filter((slug) => saved.has(slug)) };
}
