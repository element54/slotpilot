// The browser settings page: what the service opens in a browser on its
// machine once it has started.

import type { BrowserSettings } from './api';

/** What to save for the choice `open` with the preset `preset` picked;
 * `null` while a preset is wanted but none is picked. */
export function browserSettingsToSave(
  open: BrowserSettings['open'],
  preset: string | null,
): BrowserSettings | null {
  if (open !== 'preset') return { open, preset: null };
  return preset === null ? null : { open, preset };
}

/** The preset to show as picked: the saved one while it exists, else
 * none. */
export function chosenPreset(saved: string | null, presets: { slug: string }[]): string | null {
  return presets.some((preset) => preset.slug === saved) ? saved : null;
}
