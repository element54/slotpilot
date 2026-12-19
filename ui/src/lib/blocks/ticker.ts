// The block `ticker`: a band of the newest race events, as the log of the
// view has them (`ViewApi.log`, newest first, in the display's language),
// running from right to left when they are wider than the band, else
// standing still. How many it shows and whether it runs are settings.

import type { FormDescription, FormValues } from '../form/described';
import type { ViewLogEntry } from '../views/viewApi';
import { isOn, numberOf, numberSetting, switchSetting } from './settings';

/** How many race events the band shows: 1 to 12 (the log holds at most
 * 12), 5 by default. */
export const TICKER_COUNT = { min: 1, max: 12, value: 5 } as const;

/** The block's own settings: how many events, and whether the band runs. */
export const tickerSettings: FormDescription = [
  numberSetting('count', 'blocks.ticker.count', TICKER_COUNT),
  switchSetting('move', 'blocks.ticker.move'),
];

/** The race events the band shows with the settings `options`, newest
 * first. */
export function tickerItems(
  log: readonly ViewLogEntry[],
  options: Readonly<FormValues>,
): readonly ViewLogEntry[] {
  return log.slice(0, numberOf(options, 'count', TICKER_COUNT));
}

/** Whether the band runs: when wished and its events are wider than the
 * band (`width` and `band`, both in CSS pixels). */
export function tickerRuns(options: Readonly<FormValues>, width: number, band: number): boolean {
  return isOn(options, 'move') && band > 0 && width > band;
}

/** The seconds of one run of the band: as long as its events are wide, so
 * that it runs at the same speed however many there are, `width` and
 * `unit` (CSS pixels of a design pixel) in CSS pixels; 120 design pixels
 * a second, at least four seconds. */
export function tickerSeconds(width: number, unit: number): number {
  const designPixels = unit > 0 ? width / unit : width;
  return Math.max(4, designPixels / 120);
}
