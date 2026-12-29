import type { RaceResult } from './api';
import type { Translate } from './i18n';
import type { Snapshot } from './protocol';

/** The metre lap: once the time of a race (or heat) ending with it ran
 * out, race control enters how far each car got on its last lap, in
 * marks along the track. The laps then read "123,047", with a comma in
 * every language: 123 laps and 47 marks. That is no decimal number, the
 * marks are no fraction of a lap, so it is only ever put together as text;
 * the ranking takes the laps, then the marks. */

/** The lanes (from 0) race control enters a metre lap for: those with a
 * driver, or every lane while none has one. */
export function metreLapLanes(lanes: readonly { driver?: unknown }[]): number[] {
  const all = lanes.map((_, index) => index);
  const driven = all.filter((index) => lanes[index].driver != null);
  return driven.length > 0 ? driven : all;
}

/** What is wrong with a metre lap as typed, `null` if nothing: no whole
 * number from 0, or no mark of a track with `marksPerLap` marks a lap (the
 * largest is one less). An empty field counts 0. */
export function metreLapProblem(
  field: string | undefined,
  marksPerLap?: number | null,
): 'invalid' | 'too_large' | null {
  const text = (field ?? '').trim();
  if (text === '') return null;
  if (!/^\d+$/.test(text)) return 'invalid';
  return marksPerLap != null && Number(text) >= marksPerLap ? 'too_large' : null;
}

/** The marks of the fields by lane, for `laneCount` lanes, `null` for an
 * empty or missing field (nothing given: a metre lap owed then counts 0);
 * `null` for all while a field has a problem (`metreLapProblem`). */
export function metreLapMarks(
  fields: readonly string[],
  laneCount: number,
  marksPerLap?: number | null,
): (number | null)[] | null {
  const lanes = Array.from({ length: laneCount }, (_, lane) => fields[lane] ?? '');
  if (lanes.some((field) => metreLapProblem(field, marksPerLap) !== null)) return null;
  return lanes.map((field) => (field.trim() === '' ? null : Number(field.trim())));
}

const digitsOf = (mark: number) => String(mark).length;

/** To how many digits the metre laps `marks`, shown together, are filled up
 * with zeros: those of the largest mark of the track, more if one of them
 * is larger all the same, so that they compare at a glance. Where
 * `marksPerLap` is not known they stay as entered (1). */
export function metreLapDigits(
  marksPerLap: number | null | undefined,
  marks: Iterable<number | null | undefined>,
): number {
  if (marksPerLap == null) return 1;
  const digits = digitsOf(Math.max(0, marksPerLap - 1));
  return Math.max(digits, metreLapWidth(digits, marks));
}

/** For how many digits a column of the metre laps `marks` needs room, filled
 * up to `digits`; 0 while none is entered. */
export function metreLapWidth(digits: number, marks: Iterable<number | null | undefined>): number {
  let width = 0;
  for (const mark of marks) if (mark != null) width = Math.max(width, digits, digitsOf(mark));
  return width;
}

/** The digits of every metre lap of the run on show, the same in all its
 * tables and views. */
export function runMetreLapDigits(
  snapshot: Pick<Snapshot, 'standings'> &
    Partial<Pick<Snapshot, 'meeting' | 'podium' | 'heat_podium'>> & {
      track: Pick<Snapshot['track'], 'marks_per_lap'>;
    },
): number {
  const { meeting } = snapshot;
  const overall = [
    ...(meeting?.standings ?? []),
    ...(meeting?.rounds ?? []).flatMap((round) => round.standings),
  ];
  const shown = [
    ...snapshot.standings,
    ...(snapshot.podium?.entries ?? []),
    ...(snapshot.heat_podium?.entries ?? []),
  ];
  return metreLapDigits(snapshot.track.marks_per_lap, [
    ...shown.map((row) => row.metre_lap),
    ...overall.map((row) => row.metre_laps),
  ]);
}

/** The digits of every metre lap of a saved result, by the marks per lap it
 * was driven with. */
export function resultMetreLapDigits(
  result: Pick<RaceResult, 'entries' | 'standings_after' | 'marks_per_lap'>,
): number {
  const rows = [...result.entries, ...(result.standings_after ?? [])];
  return metreLapDigits(
    result.marks_per_lap,
    rows.map((row) => row.metre_lap),
  );
}

/** What follows the laps once the metre lap is entered: ",047", filled up
 * to `digits` digits; empty before. */
export function metreLapPart(metreLap: number | null | undefined, digits: number): string {
  return metreLap == null ? '' : `,${String(metreLap).padStart(digits, '0')}`;
}

/** The laps as the standings show them: with the metre lap once entered,
 * e.g. "123,047" (`metreLapDigits` for `digits`). */
export function lapsWithMetreLap(
  laps: number,
  metreLap: number | null | undefined,
  digits: number,
): string {
  return `${laps}${metreLapPart(metreLap, digits)}`;
}

/** The laps with their metre lap in words, for screen readers: "123 laps
 * and 47 marks". */
export function spokenMetreLap(laps: number, metreLap: number, t: Translate): string {
  return t('laps.metre_lap_spoken', {
    laps: t('laps.count', { count: laps }),
    marks: t('marks.count', { count: metreLap }),
  });
}
