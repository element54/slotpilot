// Logic of the result settings page: how saved results are worked out.

import { MAX_OUTLIER_PERCENT, MIN_OUTLIER_PERCENT } from './api';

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
