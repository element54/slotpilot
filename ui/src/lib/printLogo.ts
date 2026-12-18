// The logo at the top of a printout (a result, a race evening, a series,
// the guests' sign-up poster) and on a certificate: the logo for printouts
// (Settings → Results) first, else the track profile's, else none. A saved
// result and its certificates use the logo of the result's own track
// profile; everything else uses the chosen track profile's. A logo that
// does not load is left out where it is shown (PrintHeader.svelte).
// See docs/development/ui.md, "Printing".
import type { Api, PrintSettings, RaceResult } from './api';
import { trackLogoUrl } from './certificates';

/** An address, or `null` for none (also for an empty one). */
const given = (address: string | null | undefined): string | null =>
  address === null || address === undefined || address === '' ? null : address;

/** The logo at the top of a printout: the logo for printouts, else
 * `trackLogo`, else none. `settings` is `null` while not known. */
export function printoutLogo(
  settings: PrintSettings | null,
  trackLogo: string | null,
): string | null {
  return given(settings?.logo) ?? given(trackLogo);
}

/** The logo on a certificate: the design's own, else the one a printout
 * shows. */
export function certificateLogo(
  designLogo: string | null,
  settings: PrintSettings | null,
  trackLogo: string | null,
): string | null {
  return given(designLogo) ?? printoutLogo(settings, trackLogo);
}

/** The track logo of a printout: that of a saved `result`'s own track
 * profile (which may be gone: then it does not load), otherwise that of
 * the chosen track profile. */
export function printTrackLogo(
  settings: PrintSettings | null,
  result?: Pick<RaceResult, 'track'> | null,
): string | null {
  if (result) return trackLogoUrl(result.track.id);
  return given(settings?.track_logo);
}

/** Where the logos of printouts are served; `null` when the service
 * cannot say (the printout then shows none, or the result's track logo). */
export async function loadPrintSettings(api: Api): Promise<PrintSettings | null> {
  try {
    return await api.printSettings();
  } catch {
    return null;
  }
}
