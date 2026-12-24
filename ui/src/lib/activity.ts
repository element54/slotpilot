// Logic of the statistics' tab about how much went on at the track: its
// totals with the period before, the bars of its chart and the words of its
// lists. The service counts everything (`GET /api/statistics/activity`).

import { niceScale, timeTicks } from './analysis';
import type {
  Activity,
  ActivityDays,
  ActivityDistance,
  ActivityPoint,
  ActivityStarter,
  WinningStreak,
} from './api';
import { shownName } from './driverNames';
import { formatMonth, formatNumber, formatSeconds } from './format';
import { localNumber, type Translate } from './i18n';
import { distanceText } from './lapLog';

/** `mm` as a way that is only about right: no more decimals than that is
 * worth. */
function roughText(mm: number, language: string): string {
  if (mm < 999_500) return `${formatNumber(mm / 1_000, language)} m`;
  return `${formatNumber(mm / 1_000_000, language, mm < 10_000_000 ? 1 : 0)} km`;
}

/** `mm` as a way, "about" it if `approximate`; the unit never breaks off
 * its number. */
function wayText(mm: number, approximate: boolean, language: string, t: Translate): string {
  if (mm === 0) return '0\u00a0km';
  const way = approximate ? roughText(mm, language) : distanceText(mm, language);
  const distance = way.replace(' ', '\u00a0');
  return approximate ? t('statistics.activity.about', { distance }) : distance;
}

/** The way driven; a dash if no length is known. */
export function driven(distance: ActivityDistance, language: string, t: Translate): string {
  if (distance.mm === null) return '–';
  return wayText(distance.mm, distance.approximate, language, t);
}

/** Whether laps were driven, but no length of any lane is known. */
export const lengthsMissing = (distance: ActivityDistance): boolean => distance.mm === null;

/** A number beside that of the period before. */
export interface Change {
  /** `null` if the two cannot be compared. */
  trend: 'more' | 'less' | 'same' | null;
  /** How much more or less, in words. */
  text: string;
  /** What it was before. */
  before: string;
}

/** One of the totals. */
export interface ActivityTile {
  id: 'laps' | 'races' | 'race_days' | 'drivers' | 'distance';
  label: string;
  hint: string;
  value: string;
  /** `null` without a period before. */
  change: Change | null;
}

/** `now` against `before`, amounts written by `text`, a smaller one called
 * `less`. */
function change(
  now: number,
  before: number,
  text: (amount: number) => string,
  less: 'less' | 'fewer',
  t: Translate,
): Pick<Change, 'trend' | 'text'> {
  if (now === before) return { trend: 'same', text: t('statistics.activity.same') };
  const trend = now > before ? 'more' : 'less';
  return {
    trend,
    text: t(`statistics.activity.${trend === 'less' ? less : trend}`, {
      amount: text(Math.abs(now - before)),
    }),
  };
}

/** The ways of both periods beside each other: nothing if one is unknown,
 * no difference if one lacks laps. */
function wayChange(
  now: ActivityDistance,
  before: ActivityDistance,
  language: string,
  t: Translate,
): Change | null {
  if (now.mm === null || before.mm === null) return null;
  const was = driven(before, language, t);
  if (now.laps_without > 0 || before.laps_without > 0)
    return { trend: null, text: '', before: was };
  const about = now.approximate || before.approximate;
  return {
    ...change(now.mm, before.mm, (mm) => wayText(mm, about, language, t), 'less', t),
    before: was,
  };
}

/** The totals to show, each with the period before if there is one. */
export function activityTiles(
  { totals, before }: Pick<Activity, 'totals' | 'before'>,
  language: string,
  t: Translate,
): ActivityTile[] {
  const number = (value: number) => formatNumber(value, language);
  const counted = (['laps', 'races', 'race_days', 'drivers'] as const).map((id) => ({
    id,
    value: number(totals[id]),
    change:
      before === null
        ? null
        : {
            ...change(totals[id], before.totals[id], number, 'fewer', t),
            before: number(before.totals[id]),
          },
  }));
  const distance = {
    id: 'distance' as const,
    value: driven(totals.distance, language, t),
    change:
      before === null ? null : wayChange(totals.distance, before.totals.distance, language, t),
  };
  return [...counted, distance].map((tile) => ({
    ...tile,
    label: t(`statistics.activity.${tile.id}`),
    hint: t(`statistics.activity.${tile.id}_hint`),
  }));
}

/** Whether nothing went on, in the period before neither. */
export function nothingDriven({ totals, before }: Pick<Activity, 'totals' | 'before'>): boolean {
  return [totals, before?.totals].every(
    (each) => each === undefined || (each.laps === 0 && each.races === 0 && each.drivers === 0),
  );
}

/** The kinds of laps in the chart, from the bottom of a bar to its top,
 * each always in its colour. */
export const lapKindColors = {
  races: 'var(--accent)',
  training: 'var(--highlight)',
  free: 'var(--fastest)',
} as const;
export type ChartKind = keyof typeof lapKindColors;
const kinds: readonly ChartKind[] = ['races', 'training', 'free'];

/** The kinds driven in `points`, with their laps. */
export function chartKinds(points: readonly ActivityPoint[]): { kind: ChartKind; laps: number }[] {
  return kinds
    .map((kind) => ({ kind, laps: points.reduce((sum, point) => sum + point[kind], 0) }))
    .filter(({ laps }) => laps > 0);
}

/** All laps of a month or year. */
export const lapsOf = (point: ActivityPoint): number => point.races + point.training + point.free;

/** Round steps of whole laps. */
const LAP_STEPS = [1, 10, 100, 1_000, 10_000, 100_000, 1_000_000].flatMap((unit) => [
  unit,
  2 * unit,
  5 * unit,
]);

/** The numbers on the axis of the laps, the highest first, down to 0. */
export function barAxis(points: readonly ActivityPoint[]): number[] {
  return timeTicks(niceScale(0, Math.max(1, ...points.map(lapsOf)), LAP_STEPS));
}

/** A label below a bar: of which, and where it lies, as a share of the
 * chart's width: centred below the bar, or at an edge of the chart it would
 * reach over. */
export interface BarLabel {
  index: number;
  at: number;
  align: 'start' | 'center' | 'end';
}

/** Which of `count` bars on a chart `width` wide get a label that takes
 * `room`: every one, or every second, third …, so that none touches
 * another; always the last. */
export function barLabels(count: number, width: number, room: number): BarLabel[] {
  const label = (index: number): BarLabel => {
    const at = (index + 0.5) / count;
    if (count === 1) return { index, at, align: 'center' };
    if ((1 - at) * width < room / 2) return { index, at: 1, align: 'end' };
    if (at * width < room / 2) return { index, at: 0, align: 'start' };
    return { index, at, align: 'center' };
  };
  const shift = { start: 0, center: 0.5, end: 1 };
  const begin = ({ at, align }: BarLabel) => at * width - shift[align] * room;
  for (let step = 1; step < count; step += 1) {
    const labels = Array.from({ length: Math.ceil(count / step) }, (_, i) =>
      label(count - 1 - i * step),
    ).reverse();
    const apart = labels.every((each, i) => i === 0 || begin(each) - begin(labels[i - 1]) >= room);
    if (apart) return labels;
  }
  return count === 0 ? [] : [label(count - 1)];
}

/** A month (`2026-12`) or year below its bar. */
export const pointLabel = (period: string, language: string): string =>
  period.length === 4 ? period : formatMonth(period, language, 'short');

/** A month or year in full. */
export const pointName = (period: string, language: string): string =>
  period.length === 4 ? period : formatMonth(period, language);

/** What a bar shows, in words. */
export function pointText(point: ActivityPoint, language: string, t: Translate): string {
  const laps = t('statistics.activity.lap_count', { count: localNumber(lapsOf(point)) });
  const parts = chartKinds([point]).map(
    (part) => `${t(`statistics.activity.kind.${part.kind}`)}: ${formatNumber(part.laps, language)}`,
  );
  const text = `${pointName(point.period, language)}: ${laps}`;
  return parts.length === 0 ? text : `${text} (${parts.join(', ')})`;
}

/** Whether `streak` still goes on `today`: not if the period ended before,
 * as what came after is not counted. */
export function streakRuns(
  streak: WinningStreak,
  { days }: { days: ActivityDays },
  today: string,
): boolean {
  return streak.running && (days.last === null || days.last >= today);
}

/** Who drove: the team, else the driver. */
export function starterName({ driver, team }: ActivityStarter, t: Translate): string {
  return team ?? (driver === null ? t('driver.unknown') : shownName(driver));
}

/** The time between two cars at the finish: `0.012 s`, `1:04.500`. */
export function gapText(seconds: number): string {
  return seconds < 60 ? `${formatSeconds(seconds)} s` : formatSeconds(seconds);
}
