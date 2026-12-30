// Race days: planned, driven and closed, of a series or on their own (an
// evening in the API). What does not fit before one begins
// (EveningStart.svelte), dates planned at once, and what may be done with
// one of the list (RaceDaysPage.svelte).

import type {
  Api,
  Evening,
  EveningInput,
  EveningTemplate,
  EveningTemplateSection,
  SeriesKind,
} from './api';
import type { SnapshotEvening } from './evening';
import type { Translate } from './i18n';
import type { Profile, RaceFile } from './profiles';
import type { EntrantInput, Snapshot } from './protocol';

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

/** The day race control most likely drives next: the first planned from
 * `today` (`YYYY-MM-DD`) on, else the last one missed, else one without a
 * date. */
export function nextDay(days: readonly Evening[], today: string): Evening | null {
  const planned = days.filter((day) => day.status === 'planned' && !isFixed(day));
  const dated = planned
    .filter((day) => day.day.date !== null)
    .sort((a, b) => a.day.date!.localeCompare(b.day.date!));
  return dated.find((day) => day.day.date! >= today) ?? dated.at(-1) ?? planned[0] ?? null;
}

/** Whether a day is over without a result: closed before its race was
 * driven, or before anything was. */
export function withoutResult(day: Evening): boolean {
  if (day.status !== 'done') return false;
  const round = day.day.round;
  return round !== null
    ? round.race === null
    : !day.sections.some((section) => section.status === 'done');
}

/** What a day is called: its own name, else its series with "Day 3". */
export function dayTitle(day: Pick<Evening, 'name' | 'title' | 'day'>, t: Translate): string {
  const round = day.day.round;
  return day.name.trim() !== '' || round === null
    ? day.title
    : t('race_day.of_series', { series: round.series_name, number: round.number });
}

/** What a day is called where the service gives only its title, as in the
 * snapshot and with a result: the title is made of the series' name and the
 * number where the day has no name of its own. */
export function titleOf(
  title: string,
  series: { name: string; number: number } | null | undefined,
  t: Translate,
): string {
  return series && title === `${series.name} ${series.number}`
    ? t('race_day.of_series', { series: series.name, number: series.number })
    : title;
}

/** What the day under way is called. */
export function eveningName(
  evening: Pick<SnapshotEvening, 'name' | 'series'>,
  t: Translate,
): string {
  const series = evening.series;
  return titleOf(evening.name, series && { name: series.name, number: series.round_number }, t);
}

/** What stands beside the name of the day under way: its place in the
 * series where the name does not tell it, else that it is a race day. */
export function eveningCaption(
  evening: Pick<SnapshotEvening, 'name' | 'series'>,
  t: Translate,
): string {
  const { series } = evening;
  if (!series || eveningName(evening, t) !== evening.name) return t('evening.title');
  return t('race_day.of_series', { series: series.name, number: series.round_number });
}

/** That the run set up or under way is not on the track of the race day;
 * `null` where it is. `trackName` names a track profile. */
export function otherTrack(
  snapshot: Pick<Snapshot, 'track' | 'evening'>,
  trackName: (id: string) => string,
  t: Translate,
): string | null {
  const track = snapshot.evening?.track ?? null;
  if (track === null || track === snapshot.track.id) return null;
  return t('race_day.other_track', { track: trackName(track) });
}

/** The name a race day begun without a date planned gets when race control
 * gives none: that of the stored plan it drives. */
export function nameOfPlan(
  plan: readonly EveningTemplateSection[],
  templates: readonly EveningTemplate[],
  t: Translate,
): string {
  const text = JSON.stringify(plan.map(({ kind, race_profile }) => [kind, race_profile]));
  const same = ({ sections }: EveningTemplate) =>
    JSON.stringify(sections.map(({ kind, race_profile }) => [kind, race_profile])) === text;
  return templates.find(same)?.name ?? t('evening.title');
}

/** What stands for the id of a day nobody planned, in the address of the
 * attendance page. */
export const UNPLANNED = 'new';

type BeginApi = Pick<Api, 'beginEvening' | 'planEvenings' | 'deleteEvening'>;

/** Begins `day` with who is `there`; without one (`null`) a new day of no
 * series, which does not stay when it is refused. */
export async function beginDay(
  api: BeginApi,
  day: Pick<Evening, 'id'> | null,
  there: Parameters<Api['beginEvening']>[1],
  fresh: { name: string; date: string },
): Promise<void> {
  if (day !== null) {
    await api.beginEvening(day.id, there);
    return;
  }
  const [made] = await api.planEvenings(null, [{ ...fresh, track: null }]);
  try {
    await api.beginEvening(made.id, there);
  } catch (problem) {
    await api.deleteEvening(made.id).catch(() => {});
    throw problem;
  }
}

/** A plan in a line, e.g. "Practice (Free) · Race (Sprint)". */
export function planText(
  plan: readonly EveningTemplateSection[],
  raceName: (id: string) => string,
  t: Translate,
): string {
  return plan
    .map(({ kind, race_profile }) => {
      const name = raceName(race_profile);
      return name === '' ? t(`kind.${kind}`) : `${t(`kind.${kind}`)} (${name})`;
    })
    .join(' · ');
}

/** A date to plan, as a form holds it. */
export interface DateRow {
  date: string;
  name: string;
  /** The track profile's id; empty: whichever is chosen when it begins. */
  track: string;
}

/** The dates as the service takes them, in order; who drives and what is
 * the series'. */
export function plannedDates(rows: readonly DateRow[]): EveningInput[] {
  return [...rows]
    .sort((a, b) => (a.date || '9999').localeCompare(b.date || '9999'))
    .map((row) => ({
      name: row.name.trim(),
      date: row.date || null,
      track: row.track || null,
    }));
}

type DayApi = Pick<Api, 'planEvenings' | 'updateEvening' | 'setEveningSeries'>;

/** The name of the track a day is planned on or was driven on, also one of
 * another installation; `null`: none yet. */
export function dayTrack(
  { day }: Pick<Evening, 'day'>,
  trackName: (id: string) => string,
): string | null {
  return day.foreign_track?.name ?? (day.track === null ? null : trackName(day.track));
}

/** What the track of another installation is chosen by among the profiles
 * here, which are chosen by their ids. */
export const foreignChoice = (uuid: string) => `foreign:${uuid}`;

/** The choice of a day's track as it is; empty: none. */
export const trackChoice = ({ day }: Pick<Evening, 'day'>): string =>
  day.foreign_track ? foreignChoice(day.foreign_track.uuid) : (day.track ?? '');

/** What a choice of the track means. None is said of both kinds: left out,
 * one of another installation would stay. */
export function trackInput(choice: string): Pick<EveningInput, 'track' | 'foreign_track'> {
  const foreign = foreignChoice('');
  return choice.startsWith(foreign)
    ? { track: null, foreign_track: choice.slice(foreign.length) }
    : { track: choice || null, foreign_track: null };
}

/** Saves the form of a race day, `before` the one changed (`null`: a new
 * one), in `series` or of its own. What `input` leaves out of the drivers
 * and the plan are those of the series; of one that began both are. */
export async function saveDay(
  api: DayApi,
  before: Evening | null,
  series: number | null,
  input: EveningInput,
): Promise<void> {
  if (before === null) {
    await api.planEvenings(series, [input]);
    return;
  }
  if ((before.day.round?.series ?? null) === series) {
    await api.updateEvening(before.id, input);
  } else {
    // In one step: refused, or with the connection lost, the day keeps all.
    await api.setEveningSeries(before.id, series, input);
  }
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
 * put there by hand has nothing to open, and one driven on a track of
 * another installation is not repeated on the track here. */
export function mayReopen(day: Evening): boolean {
  const here = !day.day.foreign_track;
  return day.status === 'done' && day.started_at !== null && here && !isFixed(day);
}

/** What the buttons of a day do (DayActions.svelte). */
export interface DayActs {
  /** To the attendance page, or to the race page while it is under way. */
  drive: (day: Evening) => void;
  reopen: (day: Evening) => void;
  view: (day: Evening) => void;
  edit: (day: Evening) => void;
  /** Cancels it, or lets it take place after all. */
  cancel: (day: Evening) => void;
  remove: (day: Evening) => void;
}

/** What race control has to know about the day under way, or just closed,
 * as its results would not count as planned. */
export function offProblems(
  evening: Pick<SnapshotEvening, 'problems'> | null | undefined,
  t: Translate,
): string[] {
  return (evening?.problems ?? []).map((problem) => t(`race_day.problem.${problem}`));
}
