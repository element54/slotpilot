// Opening a preset saved in the service (`/preset/<slug>`): its settings
// first, then the theme it names, so that the view mounts in its look. A
// preset that names a view of a package is decided at once when the page
// has the views of packages already; else its settings stay pending, and
// the view's page decides once they are there (`resolvePending`).

import { resolvePending, viewFromPreset, type ViewSettings } from './route';

/** The settings of the preset `load` gives, once the display shows the
 * theme it names (`showTheme`, which waits at most its deadline and never
 * fails); fails as `load` does. `packagesLoaded` says whether the
 * directory has the views of packages: then a view it names is decided
 * (the first view for one not known), else such settings come pending. */
export async function openPreset(
  load: () => Promise<{ settings: unknown }>,
  showTheme: (id: string | null) => Promise<void>,
  packagesLoaded: () => boolean,
): Promise<ViewSettings> {
  const settings = viewFromPreset((await load()).settings);
  await showTheme(settings.theme);
  return packagesLoaded() ? resolvePending(settings, 'first') : settings;
}
