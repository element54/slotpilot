// Logic of the result settings page: how saved results are worked out,
// whether free driving goes into the lap log, and
// the logo for printouts.

import { type Api, MAX_OUTLIER_PERCENT, MIN_OUTLIER_PERCENT, type PrintSettings } from './api';
import { applyImageChange, shownImage, type ImageChange } from './imageChange';
import { SLOTPILOT_PRINT_LOGO } from './printLogo';

/** Whether `percent` may be the threshold for outliers of the consistency
 * rating: a whole number from 1 to 1000. */
export function outlierPercentValid(percent: number | null): percent is number {
  return (
    percent !== null &&
    Number.isInteger(percent) &&
    percent >= MIN_OUTLIER_PERCENT &&
    percent <= MAX_OUTLIER_PERCENT
  );
}

/** The slowest lap time, in ms, still counted for a driver whose median
 * lap is `medianMs`, with laps over `percent` % slower left out. */
export function slowestCounted(medianMs: number, percent: number): number {
  return Math.round(medianMs * (1 + percent / 100));
}

/** What the page's form holds, compared for unsaved changes
 * (`EditorForm`): the threshold, whether free driving counts and the logo for printouts as the form
 * shows it (`savedLogo`, its address as saved, changed by `logo`). */
export function resultSettingsForm(
  percent: number | null,
  freeDriving: boolean,
  savedLogo: string | null,
  logo: ImageChange,
): { percent: number | null; freeDriving: boolean; logo: string | null } {
  return { percent, freeDriving, logo: shownImage(savedLogo, logo) };
}

export type ResultSettingsApi = Pick<
  Api,
  'setResultSettings' | 'setLapLogSettings' | 'putPrintLogo' | 'deletePrintLogo'
>;

export interface SavedResultSettings {
  /** The threshold as saved. */
  outlierPercent: number;
  /** Whether free driving counts, as saved. */
  freeDriving: boolean;
  /** What the service answered about the logo for printouts once it was
   * replaced or deleted; `null` when it was left as it is. */
  print: PrintSettings | null;
}

/** Saves the threshold `percent`, whether free driving counts and then the logo for printouts as
 * `logo` changes it (`savedLogo`: the address of the one saved, if any). A
 * threshold refused sends no logo. */
export async function saveResultSettings(
  api: ResultSettingsApi,
  percent: number,
  freeDriving: boolean,
  savedLogo: string | null,
  logo: ImageChange,
): Promise<SavedResultSettings> {
  const settings = await api.setResultSettings({ outlier_percent: percent });
  const lapLog = await api.setLapLogSettings({ count_free_driving: freeDriving });
  let print: PrintSettings | null = null;
  await applyImageChange(logo, savedLogo !== null, {
    upload: async (image) => (print = await api.putPrintLogo(image)),
    remove: async () => (print = await api.deletePrintLogo()),
  });
  return {
    outlierPercent: settings.outlier_percent,
    freeDriving: lapLog.count_free_driving,
    print,
  };
}

/** The logo printouts show: the logo for printouts, else the logo of the
 * chosen track profile, else the light logo of the display's theme, else
 * SlotPilot's (lib/printLogo.ts). */
export type PrintedLogo = { kind: 'own' } | { kind: 'track' | 'theme' | 'slotpilot'; url: string };

/** The logo printed while the form shows `shown` as the logo for printouts,
 * the chosen track profile's logo is `trackLogo` and the display theme's
 * light logo `themeLogo` (addresses, `null`: none). */
export function printedLogo(
  shown: string | null,
  trackLogo: string | null,
  themeLogo: string | null,
): PrintedLogo {
  if (shown !== null) return { kind: 'own' };
  if (trackLogo !== null) return { kind: 'track', url: trackLogo };
  if (themeLogo !== null) return { kind: 'theme', url: themeLogo };
  return { kind: 'slotpilot', url: SLOTPILOT_PRINT_LOGO };
}
