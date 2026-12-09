// Logic of the records page: which track it shows and the rows of its
// lists. The service works the records out from the saved results.

import type { RecordLap, TrackRecords } from './api';
import type { MessageKey, Params } from './i18n';

type Translate = (key: MessageKey, params?: Params) => string;

/** The lists of a track's records: best laps, then the best time of each
 * sector of each lane and the highest top speed of each driver. */
export const recordLists = ['drivers', 'cars', 'lanes', 'sectors', 'top_speeds'] as const;
export type RecordList = (typeof recordLists)[number];

/** The lists `track` has entries in; the lists of laps always. */
export function shownLists(track: TrackRecords): RecordList[] {
  return recordLists.filter(
    (list) => (list !== 'sectors' && list !== 'top_speeds') || (track[list] ?? []).length > 0,
  );
}

/** Whether `list` lists laps, compared with the track record. */
export function listsLaps(list: RecordList): boolean {
  return list !== 'sectors' && list !== 'top_speeds';
}

/** A row of a list: its place and how far it is off the track record. */
export interface RecordRow {
  position: number;
  lap: RecordLap;
  /** Seconds slower than the track record; `null` for the record itself. */
  gap_s: number | null;
}

/** The track to show: the one asked for, else the one chosen in race
 * control, else the first with records; `null` without any. */
export function shownTrack(
  records: readonly TrackRecords[],
  asked: string | null,
  chosen: string | null,
): TrackRecords | null {
  const find = (id: string | null) => records.find((track) => track.track.id === id);
  return find(asked) ?? find(chosen) ?? records[0] ?? null;
}

/** The rows of `list` of `track`, fastest first (sectors by lane and
 * sector, without a gap). */
export function recordRows(track: TrackRecords, list: RecordList): RecordRow[] {
  const record = track.fastest.time_s;
  return (track[list] ?? []).map((lap, index) => {
    if (!listsLaps(list)) return { position: index + 1, lap, gap_s: null };
    // Rounded to the millisecond, as lap times are measured.
    const gap = Math.round((lap.time_s - record) * 1_000) / 1_000;
    return { position: index + 1, lap, gap_s: gap > 0 ? gap : null };
  });
}

/** Who or what a row of `list` is about. */
export function recordName(lap: RecordLap, list: RecordList, t: Translate): string {
  switch (list) {
    case 'drivers':
      return lap.driver?.name ?? '–';
    case 'cars':
      return lap.car?.name ?? '–';
    case 'lanes':
      return lap.lane === null ? '–' : t('lane.name', { number: lap.lane });
    case 'sectors':
      return t('records.sector_of', {
        lane: lap.lane === null ? '–' : t('lane.name', { number: lap.lane }),
        sector: lap.sector ?? 0,
      });
    case 'top_speeds':
      return lap.driver?.name ?? '–';
  }
}
