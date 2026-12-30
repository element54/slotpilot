// What race control enters in marks along the track (MarksForm.svelte), by
// what the snapshot says: the metre laps once the time is up, in a race in
// heats those owed and where the other cars stand; the positions between
// the heats; and at an early end the metre laps still missing.

import type { Translate } from './i18n';
import { laneName } from './lanes';
import { entrantName, entrantOf } from './meeting';
import { metreLapLanes } from './metreLaps';
import type { ClientMessage, Heat, Meeting, Snapshot } from './protocol';
import { withYear } from './driverNames';

/** A field of the form, for one car. */
export interface MarkField {
  /** Which car, the same as long as it is about the same stop: what was
   * typed stays with it while snapshots come. */
  key: string;
  /** The lane, or the driver where no lane is meant. */
  name: string;
  /** Beside it: the driver, or their laps. */
  detail: string;
  /** The lane's colour. */
  color?: string;
  /** What the field starts with; `null`: empty. */
  initial: number | null;
  /** What to know of `initial`, below the field. */
  note?: string;
}

/** A field for a car on a track lane. */
export interface LaneField extends MarkField {
  lane: number;
}

type Seat = Heat['seats'][number];

const driverName = (meeting: Meeting, driver: number) => {
  const entrant = entrantOf(meeting, driver);
  return entrant ? entrantName(entrant) : '–';
};

/** The fields once the time of a race (or heat) ran out: the metre laps
 * that count (`owed`), and in a race in heats where the cars of those with
 * more heats to come stand (`positions`). */
export function metreLapFields(
  snapshot: Pick<Snapshot, 'track' | 'meeting' | 'kind'>,
  t: Translate,
): { owed: LaneField[]; positions: LaneField[] } {
  const { track, meeting } = snapshot;
  const heat = meeting?.current_heat ?? null;
  const seats = meeting && heat !== null ? (meeting.heats[heat]?.seats ?? []) : [];
  const lanes = seats.length > 0 ? seats.map((seat) => seat.lane) : metreLapLanes(track.lanes);
  const fields = [...lanes]
    .sort((a, b) => a - b)
    .map((lane) => ({
      key: `${heat ?? ''}-${lane}`,
      lane,
      name: laneName(track.lanes, lane, t),
      detail: withYear(track.lanes[lane].driver?.name ?? '', track.lanes[lane].driver?.birth_year),
      color: track.lanes[lane].color,
      initial: null,
    }));
  const goesOn = (lane: number) =>
    seats.find((seat) => seat.lane === lane)?.metre_lap === 'position';
  return {
    owed: fields.filter((field) => !goesOn(field.lane)),
    positions: fields.filter((field) => goesOn(field.lane)),
  };
}

/** Whether race control has to enter metre laps now. In a heat that is
 * nobody's last nobody owes one: it is over by itself once the cars have
 * rolled out. */
export function owesMetreLaps(
  snapshot: Pick<Snapshot, 'state' | 'track' | 'meeting' | 'kind'>,
): boolean {
  return snapshot.state === 'metre_laps' && metreLapFields(snapshot, (key) => key).owed.length > 0;
}

/** `marks` of `fields` by track lane, for the command `enter_metre_laps`. */
export function marksByLane(
  fields: readonly LaneField[],
  marks: readonly (number | null)[],
  lanes: number,
): (number | null)[] {
  return Array.from({ length: lanes }, (_, lane) => {
    const at = fields.findIndex((field) => field.lane === lane);
    return at < 0 ? null : (marks[at] ?? null);
  });
}

/** A car that stands where its driver's last heat ended. */
export interface PositionField extends LaneField {
  heat: number;
}

/** The cars whose position may be noted or corrected between the heats:
 * those of drivers who go on within their lap and have not begun their next
 * heat, in the order of the entrants. */
export function positionFields(
  snapshot: Pick<Snapshot, 'track' | 'meeting' | 'state'>,
  t: Translate,
): PositionField[] {
  const { meeting, track } = snapshot;
  if (!meeting || snapshot.state !== 'between_runs') return [];
  return meeting.entrants.flatMap(({ driver }) => {
    const heat = meeting.heats.findLastIndex(
      (heat) => heat.driven && heat.seats.some((seat) => seat.driver === driver.id),
    );
    const seat = meeting.heats[heat]?.seats.find((seat) => seat.driver === driver.id);
    if (seat?.metre_lap !== 'position') return [];
    return {
      key: `${heat}-${seat.lane}`,
      heat,
      lane: seat.lane,
      name: driverName(meeting, driver.id),
      detail: laneName(track.lanes, seat.lane, t),
      color: track.lanes[seat.lane]?.color,
      initial: seat.position ?? null,
    };
  });
}

/** The commands that note `marks` for `fields`, one per heat with a change.
 * The other lanes of the heat keep what was noted. */
export function positionMessages(
  meeting: Meeting,
  fields: readonly PositionField[],
  marks: readonly (number | null)[],
): ClientMessage[] {
  const changed = fields
    .map((field, index) => ({ ...field, mark: marks[index] ?? null }))
    .filter((field) => field.mark !== field.initial);
  return [...new Set(changed.map((field) => field.heat))].map((heat) => {
    const { seats } = meeting.heats[heat];
    const lanes = Math.max(...seats.map((seat) => seat.lane)) + 1;
    return {
      type: 'note_positions',
      heat,
      marks: Array.from({ length: lanes }, (_, lane) => {
        const field = changed.find((field) => field.heat === heat && field.lane === lane);
        return field ? field.mark : (seats.find((seat) => seat.lane === lane)?.position ?? null);
      }),
    };
  });
}

/** Who has no metre lap, should the race end now: a driver of a race in
 * heats, or a lane of a race of one run. */
export interface OpenField extends MarkField {
  driver?: number;
  lane?: number;
}

/** The fields for ending a race now: every driver of a race in heats
 * without a metre lap, with the position noted last, or every such lane of
 * a race of one run; empty where nobody is without one. */
export function openMetreLapFields(
  snapshot: Pick<Snapshot, 'kind' | 'meeting' | 'open_metre_lap_lanes' | 'track'>,
  t: Translate,
): OpenField[] {
  const { meeting } = snapshot;
  if (!meeting) {
    const open = snapshot.open_metre_lap_lanes ?? [];
    return metreLapFields(snapshot, t).owed.filter((field) => open.includes(field.lane));
  }
  return (meeting.open_metre_laps ?? []).map(({ driver, position, outdated }) => {
    const laps = meeting.standings.find((standing) => standing.driver === driver)?.laps ?? 0;
    return {
      key: String(driver),
      driver,
      name: driverName(meeting, driver),
      detail: t('laps.count', { count: laps }),
      initial: position ?? null,
      note: outdated ? t('end_metre_laps.outdated') : undefined,
    };
  });
}

/** Where the car of `seat` starts its heat, if within a lap: "Starts at
 * 47", or where it stands if nobody noted it; `null` from the grid. */
export function startText(
  seat: Pick<Seat, 'starts_within_lap' | 'start_position'>,
  t: Translate,
): string | null {
  if (!seat.starts_within_lap) return null;
  return seat.start_position === undefined
    ? t('meeting.starts_where_it_stands')
    : t('meeting.starts_at', { mark: seat.start_position });
}
