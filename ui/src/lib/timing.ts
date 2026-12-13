// Sector times and top speeds of saved results: what each lap measured
// besides its time (`lap_timing` of a result entry), summed up for the
// analysis, and speeds written as the race views write them.

import type { ResultEntry } from './api';
import { formatSpeed, type Speed } from './views/speed';

/** A speed in metres per second as shown: scaled up by `scale` if given,
 * else the model's own. */
export function speedOf(metresPerSecond: number, scale: number | null | undefined): Speed {
  const kmh = metresPerSecond * 3.6;
  return scale ? { kmh: kmh * scale, scaled: true } : { kmh, scaled: false };
}

/** The model's own speed in km/h with one decimal, e.g. `14.4`. */
export function formatModelSpeed(metresPerSecond: number): string {
  return formatSpeed(speedOf(metresPerSecond, null));
}

/** The top speed of an announcement, written as the views write speeds:
 * scaled up if the car's scale is known. */
export function formatTopSpeed(speedMmPerS: number, scale: number | null): string {
  return formatSpeed(speedOf(speedMmPerS / 1_000, scale));
}

/** What an entry's laps measured, summed up. */
interface TimingSummary {
  /** How many sectors the entry's laps have. */
  sectors: number;
  /** The best time of each sector in seconds; `null` for one never timed. */
  bestSectors: (number | null)[];
  /** The sum of the best sectors, if every sector was timed. */
  idealLap: number | null;
  /** The highest top speed in metres per second, and on which lap. */
  topSpeed: { speed: number; lap: number } | null;
}

/** The sector times and top speeds of `entry`, summed up; `null` if its
 * laps measured nothing. */
export function timingSummary(entry: ResultEntry): TimingSummary | null {
  const laps = entry.lap_timing ?? [];
  if (laps.length === 0) return null;
  const sectors = Math.max(0, ...laps.map((lap) => lap.sectors_s?.length ?? 0));
  const bestSectors: (number | null)[] = Array.from({ length: sectors }, (_, index) => {
    const times = laps
      .map((lap) => lap.sectors_s?.[index] ?? null)
      .filter((time): time is number => time !== null);
    return times.length === 0 ? null : Math.min(...times);
  });
  const idealLap =
    sectors > 0 && bestSectors.every((time) => time !== null)
      ? Math.round(bestSectors.reduce<number>((sum, time) => sum + (time ?? 0), 0) * 1_000) / 1_000
      : null;
  let topSpeed: TimingSummary['topSpeed'] = null;
  for (const lap of laps) {
    const speed = lap.top_speed_m_s;
    if (speed !== undefined && (topSpeed === null || speed > topSpeed.speed)) {
      topSpeed = { speed, lap: lap.lap };
    }
  }
  return { sectors, bestSectors, idealLap, topSpeed };
}

/** The best time of each sector over `entries` (by sector), to mark the
 * fastest; entries on other lanes may have sectors of other lengths, so
 * pass the entries of one lane. Groundwork for marking the fastest sectors;
 * not used yet. */
export function bestOfAll(entries: ResultEntry[]): (number | null)[] {
  const summaries = entries.map(timingSummary).filter((s): s is TimingSummary => s !== null);
  const sectors = Math.max(0, ...summaries.map((s) => s.sectors));
  return Array.from({ length: sectors }, (_, index) => {
    const times = summaries
      .map((s) => s.bestSectors[index] ?? null)
      .filter((time): time is number => time !== null);
    return times.length === 0 ? null : Math.min(...times);
  });
}

/** Whether any entry measured sector times or top speeds. */
export function hasTiming(entries: ResultEntry[]): boolean {
  return entries.some((entry) => (entry.lap_timing ?? []).length > 0);
}
