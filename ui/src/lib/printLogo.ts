// The logo at the top of a printout (a result, a race evening, a series,
// the guests' sign-up poster) and on a certificate, the first of a chain
// that loads: the logo for printouts (Admin → Appearance & output →
// Results & printing), else the track profile's, else the logo of the
// display's theme in its light version, else SlotPilot's (light, as paper
// is white). A certificate puts its
// design's own logo in front. A saved result and its certificates use the
// logo of the result's own track profile; everything else uses the chosen
// track profile's. A logo that does not load gives way to the next
// (PrintHeader.svelte, `loadedLogo`, `firstThatLoads`).
// See docs/development/ui.md, "Printing".
import type { Api, Evening, PrintSettings, SavedResult } from './api';
import { trackLogoUrl } from './certificates';
import { slotpilotLogo } from './views/logo';

/** SlotPilot's logo on paper, the end of every chain. */
export const SLOTPILOT_PRINT_LOGO = slotpilotLogo('light');

/** Whether an address is one (neither `null` nor empty). */
const given = (address: string | null | undefined): address is string =>
  address !== null && address !== undefined && address !== '';

/** The logos at the top of a printout, in turn: the logo for printouts,
 * `trackLogo`, `themeLogo` (the light logo of the display's theme), then
 * SlotPilot's. `settings` is `null` while not known. */
export function printoutLogos(
  settings: PrintSettings | null,
  trackLogo: string | null,
  themeLogo: string | null,
): string[] {
  return [settings?.logo, trackLogo, themeLogo, SLOTPILOT_PRINT_LOGO].filter(given);
}

/** The logos of a certificate, in turn: the design's own, then those of a
 * printout. */
export function certificateLogos(
  designLogo: string | null,
  settings: PrintSettings | null,
  trackLogo: string | null,
  themeLogo: string | null,
): string[] {
  return [designLogo, ...printoutLogos(settings, trackLogo, themeLogo)].filter(given);
}

/** The logo of `chain` to show: where the first one not known to fail
 * (`failed`) was loaded from (`loaded`, by address), `null` while it
 * still loads or when all fail. */
export function loadedLogo(
  chain: readonly string[],
  loaded: ReadonlyMap<string, string>,
  failed: ReadonlySet<string>,
): string | null {
  const first = chain.find((address) => !failed.has(address));
  return first === undefined ? null : (loaded.get(first) ?? null);
}

/** Whether the image at `address` loads, in the browser. */
export function imageLoads(address: string): Promise<boolean> {
  return new Promise((resolve) => {
    const image = new Image();
    image.onload = () => resolve(true);
    image.onerror = () => resolve(false);
    image.src = address;
  });
}

/** The first of `chain` that loads, tried in turn; `null` if none does. */
export async function firstThatLoads(
  chain: readonly string[],
  loads: (address: string) => Promise<boolean> = imageLoads,
): Promise<string | null> {
  for (const address of chain) {
    if (await loads(address)) return address;
  }
  return null;
}

/** The track logo of a printout: that of the track profile a `saved` result
 * was driven on (which may be gone: then it does not load; none for a track
 * of another installation), otherwise that of the chosen track profile. */
export function printTrackLogo(
  settings: PrintSettings | null,
  saved?: Pick<SavedResult, 'own_track'> | null,
): string | null {
  if (saved) return saved.own_track === null ? null : trackLogoUrl(saved.own_track);
  const chosen = settings?.track_logo;
  return given(chosen) ? chosen : null;
}

/** The track logo of a race day's printouts: that of the chosen track
 * profile, but none for a day on a track of another installation. */
export function dayTrackLogo(
  settings: PrintSettings | null,
  { day }: Pick<Evening, 'day'>,
): string | null {
  return day.foreign_track ? null : printTrackLogo(settings);
}

/** Where the logos of printouts are served; `null` when the service
 * cannot say (the printout then shows the result's track logo, or the
 * theme's or SlotPilot's). */
export async function loadPrintSettings(api: Api): Promise<PrintSettings | null> {
  try {
    return await api.printSettings();
  } catch {
    return null;
  }
}
