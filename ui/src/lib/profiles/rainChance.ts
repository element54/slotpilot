// How likely rain at random is in a race, as the editor shows it beside
// the average times.

import { knockoutRace, type RaceForm } from './race';
import { rainProblems } from './raceFuel';
import { positiveSeconds, seconds } from './shared';

/** The race lengths the editor shows the chance of rain for, in minutes. */
export const RAIN_CHANCE_MIN = [5, 10, 15, 30] as const;

/** No dry time or shower is shorter, in seconds, whatever the warning. */
const SHORTEST_PHASE_S = 1;

/** The chance, from 0 to 1, that it rains at random at least once in a run
 * of `lengthS`: dry weather lasts at least the warning and on average
 * `averageDryS`, with a rest distributed exponentially, as the race logic
 * draws it (core's `Weather::draw_phase`). */
export function rainChance(lengthS: number, averageDryS: number, warningS: number): number {
  const least = Math.max(warningS, SHORTEST_PHASE_S);
  if (lengthS <= least) return 0;
  const rest = averageDryS - least;
  return rest <= 0 ? 1 : 1 - Math.exp(-(lengthS - least) / rest);
}

/** The chance of rain in a race of a length. */
export interface RainChance {
  minutes: number;
  /** Whether it is the length of the race profile itself. */
  own: boolean;
  /** Whole percent; `null` while the times of the form are not valid. */
  percent: number | null;
}

/** The chances of rain the editor shows, by length: the usual lengths and
 * the race profile's own if it has a time (a knock-out race of one run
 * lasts as many sections as it has lanes). In a race in heats it is the
 * heat's, as the weather begins anew with every heat. */
export function rainChances(form: RaceForm): RainChance[] {
  const own =
    form.mode === 'time' &&
    !knockoutRace(form) &&
    form.durationMin !== null &&
    positiveSeconds(form.durationMin * 60)
      ? form.durationMin
      : null;
  const valid = rainProblems({ ...form, tireChangeS: 1, tireWrongTypeS: 0 }).length === 0;
  const lengths = new Set<number>([...RAIN_CHANCE_MIN, ...(own === null ? [] : [own])]);
  return [...lengths]
    .sort((a, b) => a - b)
    .map((minutes) => ({
      minutes,
      own: minutes === own,
      percent: valid
        ? percentOf(
            rainChance(
              seconds(minutes),
              seconds(form.rainAverageDryMin ?? 0),
              form.rainWarningS ?? 0,
            ),
          )
        : null,
    }));
}

/** A chance in whole percent: 0 and 100 only where it is certain. */
function percentOf(chance: number): number {
  if (chance <= 0 || chance >= 1) return Math.round(chance * 100);
  return Math.min(99, Math.max(1, Math.round(chance * 100)));
}
