// Logic of the records page: which track it shows and the rows of its
// lists. The service works the records out from the saved results.

import type { RecordLap, TrackRecords } from './api';
import type { MessageKey, Params } from './i18n';

type Translate = (key: MessageKey, params?: Params) => string;

/** The lists of a track's records. */
export const recordLists = ['drivers', 'cars', 'lanes'] as const;
export type RecordList = (typeof recordLists)[number];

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

/** The rows of `list` of `track`, fastest first. */
export function recordRows(track: TrackRecords, list: RecordList): RecordRow[] {
  const record = track.fastest.time_s;
  return track[list].map((lap, index) => {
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
  }
}
