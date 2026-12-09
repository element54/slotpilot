// Speeds in the race views: the average of a lap, its length on the lane
// (track profile) over its time. Shown as the model's own speed or scaled
// up to the real car by the lane's scale (race profile, else the car's).
// A dot as decimal separator, as for lap times.

import type { Lane, Snapshot } from '../protocol';

/** How a view shows speeds: not at all, the model's own, or scaled up
 * (the model's own on a lane without a scale). */
export const speedModes = ['off', 'real', 'scale'] as const;
export type SpeedMode = (typeof speedModes)[number];
export const defaultSpeed: SpeedMode = 'scale';

/** Reads a link's `speed` parameter or a preset's field. */
export function speedFrom(value: unknown): SpeedMode {
  return (speedModes as readonly unknown[]).includes(value) ? (value as SpeedMode) : defaultSpeed;
}

/** A speed as shown: in km/h, and whether scaled up. */
export interface Speed {
  kmh: number;
  scaled: boolean;
}

/** The average speed of a lap of `lapMs` on `lane`, as `mode` shows it;
 * `null` if it shows none, or the lane's length or the lap is unknown. */
export function lapSpeed(
  lane: Pick<Lane, 'length_cm' | 'scale'> | undefined,
  lapMs: number | null,
  mode: SpeedMode,
): Speed | null {
  const length = lane?.length_cm ?? null;
  if (mode === 'off' || length === null || lapMs === null || lapMs <= 0) return null;
  // cm per ms is 36 km/h.
  const kmh = (length * 36) / lapMs;
  const scale = mode === 'scale' ? (lane?.scale ?? null) : null;
  return scale === null ? { kmh, scaled: false } : { kmh: kmh * scale, scaled: true };
}

/** The number of a speed: whole km/h scaled up, one decimal for the
 * model's own; `–` without one. */
export function formatSpeed(speed: Speed | null): string {
  if (speed === null) return '–';
  return speed.scaled ? String(Math.round(speed.kmh)) : speed.kmh.toFixed(1);
}

/** Whether a view shows speeds for any of `lanes`. */
export function showsSpeed(
  snapshot: Pick<Snapshot, 'kind' | 'qualifying' | 'track'>,
  lanes: number[],
  mode: SpeedMode,
): boolean {
  return mode !== 'off' && lanes.some((lane) => speedLane(snapshot, lane).length_cm !== null);
}

/** The length and scale the laps of the driver of `lane` have: the lane's
 * own, but in qualifying one at a time everybody drives on the qualifying
 * lane, in their own car. */
export function speedLane(
  snapshot: Pick<Snapshot, 'kind' | 'qualifying' | 'track'>,
  lane: number,
): Pick<Lane, 'length_cm' | 'scale'> {
  const own = snapshot.track.lanes[lane];
  const oneAtATime = snapshot.kind === 'qualifying' ? snapshot.qualifying.lane : null;
  const driven = oneAtATime === null ? own : snapshot.track.lanes[oneAtATime];
  return { length_cm: driven?.length_cm ?? null, scale: own?.scale ?? null };
}

/** The speeds of the last and the best lap of the driver of `lane`;
 * `null` if the view shows none for it. */
export function lapSpeeds(
  snapshot: Pick<Snapshot, 'kind' | 'qualifying' | 'track'>,
  lane: number,
  laps: { last_lap_ms: number | null; best_lap_ms: number | null } | undefined,
  mode: SpeedMode,
): { last: Speed | null; best: Speed | null } | null {
  const driven = speedLane(snapshot, lane);
  if (mode === 'off' || driven.length_cm === null) return null;
  return {
    last: lapSpeed(driven, laps?.last_lap_ms ?? null, mode),
    best: lapSpeed(driven, laps?.best_lap_ms ?? null, mode),
  };
}
