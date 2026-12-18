// Opening a preset saved in the service (`/preset/<slug>`): its settings
// first, then the theme it names, so that the view mounts in its look.

import { viewFromPreset, type ViewSettings } from './route';

/** The settings of the preset `load` gives, once the display shows the
 * theme it names (`showTheme`, which waits at most its deadline and never
 * fails); fails as `load` does. */
export async function openPreset(
  load: () => Promise<{ settings: unknown }>,
  showTheme: (id: string | null) => Promise<void>,
): Promise<ViewSettings> {
  const settings = viewFromPreset((await load()).settings);
  await showTheme(settings.theme);
  return settings;
}
