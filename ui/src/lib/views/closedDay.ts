// Logic of the race views' screen after a race day (ClosedDayScreen.svelte):
// what of its overview and of its series' table a display nobody touches
// has room for, and the race day that comes next.

import type { Evening, EveningOverview } from '../api';
import { daysOf, nextDay } from '../raceDay';

/** The sections driven, by index, whose places or times stand beside those
 * of the final race, which lead the overview: at most `most`, the practices
 * left out first, then the earliest. */
export function shownParts(
  { sections, final_race }: Pick<EveningOverview, 'sections' | 'final_race'>,
  most: number,
): number[] {
  const driven = sections.flatMap((section, index) =>
    section.status === 'done' && index !== final_race ? [index] : [],
  );
  const practice = (index: number) => sections[index].kind === 'practice';
  const last = (indices: number[], count: number) => (count > 0 ? indices.slice(-count) : []);
  const counted = last(
    driven.filter((index) => !practice(index)),
    most,
  );
  const practices = last(driven.filter(practice), most - counted.length);
  return [...counted, ...practices].sort((a, b) => a - b);
}

/** The rows of a table with room for `room` lines: all of them, else the
 * top ones and in the last line how many `more` there are. */
export function topRows<T>(rows: readonly T[], room: number): { rows: T[]; more: number } {
  const shown = rows.length <= room ? rows.length : room - 1;
  return { rows: rows.slice(0, shown), more: rows.length - shown };
}

/** The race day after one of `series` (`null`: of none) closed: the next of
 * the series from `today` (`YYYY-MM-DD`) on, else the next planned at all;
 * none missed. */
export function dayAfter(
  days: readonly Evening[],
  series: number | null,
  today: string,
): Evening | null {
  const ahead = days.filter(({ day }) => day.date === null || day.date >= today);
  const own = series === null ? null : nextDay(daysOf(ahead, series), today);
  return own ?? nextDay(ahead, today);
}
