// Race days: planned, driven and closed, of a series or on their own (an
// evening in the API). What does not fit before one begins
// (EveningStart.svelte), dates planned at once, and what may be done with
// one of the list (RaceDaysPage.svelte).

import type { Evening, EveningTemplateSection, SeriesKind } from './api';
import type { SnapshotEvening } from './evening';
import type { Translate } from './i18n';
import type { Profile, RaceFile } from './profiles';
import type { EntrantInput } from './protocol';

/** The parts of a race day as its page shows them. */
export type DayPlace = 'drivers' | 'track' | 'plan';

/** What does not fit, and where it belongs. */
export interface DayProblem {
  place: DayPlace;
  text: string;
  /** The day cannot begin like that. */
  blocks: boolean;
}

/** A race day as it would begin. */
export interface DayCheck {
  /** Who is there. */
  entrants: readonly EntrantInput[];
  plan: readonly EveningTemplateSection[];
  /** The race profiles there are. */
  races: readonly Profile<RaceFile>[];
  /** The track profile's id. */
  track: string;
  tracks: readonly { id: string; lanes: number }[];
  /** Who collects points in its series; `null` without one. */
  series: SeriesKind | null;
}

/** What does not fit before the day begins, in the order of the page. The
 * service refuses what blocks as well; what does not block shows up only
 * at the section it is about. */
export function dayProblems(day: DayCheck, t: Translate): DayProblem[] {
  const problems: DayProblem[] = [];
  const add = (place: DayPlace, text: string, blocks = true) =>
    problems.push({ place, text, blocks });

  if (day.entrants.length === 0) add('drivers', t('race_day.nobody'));
  const teams = day.entrants.filter((entrant) => entrant.team != null).length;
  if (day.series === 'drivers' && teams > 0) add('drivers', t('race_day.teams_in_drivers'));
  if (day.series === 'teams' && teams < day.entrants.length) {
    add('drivers', t('race_day.drivers_in_teams'));
  }

  const track = day.tracks.find((each) => each.id === day.track);
  if (track === undefined) add('track', t('race_day.no_track'));

  if (day.plan.length === 0) add('plan', t('race_day.no_plan'));
  day.plan.forEach((section, index) => {
    const at = { number: index + 1, kind: t(`kind.${section.kind}`) };
    if (section.race_profile === '') {
      add('plan', t('race_day.section_without_profile', at));
      return;
    }
    const race = day.races.find((each) => each.id === section.race_profile);
    if (race === undefined) {
      add('plan', t('race_day.section_profile_gone', { ...at, profile: section.race_profile }));
    } else if (
      section.kind === 'race' &&
      race.profile.meeting == null &&
      track !== undefined &&
      day.entrants.length > track.lanes
    ) {
      const params = { ...at, profile: race.profile.name, drivers: day.entrants.length };
      add('plan', t('race_day.section_without_heats', { ...params, lanes: track.lanes }), false);
    }
  });
  return problems;
}

/** Whether the day may begin with `problems`. */
export function canBegin(problems: readonly DayProblem[]): boolean {
  return !problems.some((problem) => problem.blocks);
}

/** Where what the service refused with `code` belongs on the page; `null`
 * for the day as a whole. */
export function placeOfRefusal(code: string | undefined): DayPlace | null {
  switch (code) {
    case 'unknown_track':
      return 'track';
    case 'unknown_race_profile':
    case 'invalid_evening':
      return 'plan';
    case 'wrong_entrants':
    case 'driver_twice':
    case 'unknown_driver':
    case 'unknown_car':
    case 'unknown_team':
      return 'drivers';
    default:
      return null;
  }
}

/** How dates planned at once repeat. */
export type Rhythm = 'weekly' | 'fortnightly' | 'monthly';
export const rhythms: readonly Rhythm[] = ['weekly', 'fortnightly', 'monthly'];

const DAY_MS = 86_400_000;
const iso = (time: number) => new Date(time).toISOString().slice(0, 10);

/** `count` dates (`YYYY-MM-DD`) from `first` on: monthly on the same
 * weekday of the month ("the third Friday"), the last one where `first` is
 * the fifth. */
export function recurring(first: string, rhythm: Rhythm, count: number): string[] {
  const start = Date.parse(`${first}T00:00:00Z`);
  if (Number.isNaN(start)) return [];
  // In UTC, whose days all have 24 hours.
  const from = new Date(start);
  const week = Math.floor((from.getUTCDate() - 1) / 7);
  return Array.from({ length: Math.max(0, count) }, (_, index) => {
    if (rhythm !== 'monthly') return iso(start + index * (rhythm === 'weekly' ? 7 : 14) * DAY_MS);
    const month = Date.UTC(from.getUTCFullYear(), from.getUTCMonth() + index, 1);
    const offset = (from.getUTCDay() - new Date(month).getUTCDay() + 7) % 7;
    const days = new Date(
      Date.UTC(from.getUTCFullYear(), from.getUTCMonth() + index + 1, 0),
    ).getUTCDate();
    let date = 1 + offset + week * 7;
    if (date > days) date -= 7;
    return iso(month + (date - 1) * DAY_MS);
  });
}

/** The days still to drive, the one under way first, and those over: the
 * service lists them in that order. */
export function dayGroups(days: readonly Evening[]): { ahead: Evening[]; over: Evening[] } {
  const ahead = (day: Evening) => day.status === 'under_way' || day.status === 'planned';
  return { ahead: days.filter(ahead), over: days.filter((day) => !ahead(day)) };
}

/** The days of a series, by their number in it. */
export function daysOf(days: readonly Evening[], series: number): Evening[] {
  return days
    .filter((day) => day.day.round?.series === series)
    .sort((a, b) => (a.day.round?.number ?? 0) - (b.day.round?.number ?? 0));
}

/** Whether a day's series is closed, so that nothing of it changes. */
export function isFixed(day: Pick<Evening, 'day'>): boolean {
  return day.day.round?.closed === true;
}

/** Whether a day may be cancelled, or take place after all. */
export function mayCancel(day: Evening): boolean {
  return (day.status === 'planned' || day.status === 'cancelled') && !isFixed(day);
}

/** Whether a day driven may be opened again: one done only by a result
 * put there by hand has nothing to open. */
export function mayReopen(day: Evening): boolean {
  return day.status === 'done' && day.started_at !== null && !isFixed(day);
}

/** What race control has to know about the day under way, or just closed,
 * as its results would not count as planned. */
export function offProblems(
  evening: Pick<SnapshotEvening, 'problems'> | null | undefined,
  t: Translate,
): string[] {
  return (evening?.problems ?? []).map((problem) => t(`race_day.problem.${problem}`));
}
