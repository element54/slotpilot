/** The metre lap: once the time of a race (or heat) ending with it ran
 * out, race control enters how far each car got on its last lap, in
 * marks along the track. */

/** The lanes (from 0) race control enters a metre lap for: those with a
 * driver, or every lane while none has one. */
export function metreLapLanes(lanes: readonly { driver?: unknown }[]): number[] {
  const all = lanes.map((_, index) => index);
  const driven = all.filter((index) => lanes[index].driver != null);
  return driven.length > 0 ? driven : all;
}

/** The marks of the fields by lane, for `laneCount` lanes: whole numbers
 * from 0, without a bound, an empty or missing field 0; `null` while a
 * field holds anything else. */
export function metreLapMarks(fields: readonly string[], laneCount: number): number[] | null {
  const marks: number[] = [];
  for (let lane = 0; lane < laneCount; lane++) {
    const text = (fields[lane] ?? '').trim();
    if (text === '') {
      marks.push(0);
      continue;
    }
    if (!/^\d+$/.test(text)) return null;
    marks.push(Number(text));
  }
  return marks;
}

/** The laps as the standings show them: with the metre lap once entered,
 * e.g. "123 + 47". */
export function lapsWithMetreLap(laps: number, metreLap: number | null | undefined): string {
  return metreLap == null ? String(laps) : `${laps} + ${metreLap}`;
}
