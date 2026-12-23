// The rows of race control's setup, one per lane (`LaneSetup.svelte`): who
// drives there, whether they are ready, and what else belongs to the lane
// before the start: its start gap in a pursuit race and what its tank holds.

import { shownName } from './driverNames';
import type { Translate } from './i18n';
import { laneName } from './lanes';
import type { Fuel, Lane, PursuitGap, Snapshot } from './protocol';
import { pursuitGap } from './pursuit';
import { readyState } from './ready';

export interface LaneRow {
  /** The track lane, counting from 0. */
  lane: number;
  name: string;
  entry: Lane;
  /** Whether the lane is ready; `null` while it is not asked. */
  ready: boolean | null;
  /** Its start gap in the pursuit race about to start. */
  gap: PursuitGap | null;
  /** What its tank holds already in setup, as a Carrera Control Unit
   * reports it; `null` otherwise. */
  fuel: Fuel | null;
}

/** Every lane of the track with what setup shows of it, in lane order. */
export function laneRows(
  snapshot: Pick<
    Snapshot,
    'track' | 'ready' | 'pursuit_preview' | 'pursuit_without_qualifying' | 'standings'
  >,
  t: Translate,
): LaneRow[] {
  return snapshot.track.lanes.map((entry, lane) => {
    const ready = readyState(snapshot.ready, lane);
    return {
      lane,
      name: laneName(snapshot.track.lanes, lane, t),
      entry,
      ready: ready === null ? null : ready === 'ready',
      gap: pursuitGap(snapshot, lane),
      fuel: setupFuel(snapshot, lane),
    };
  });
}

/** What the tank of lane `lane` holds, as the standings have it. */
export function setupFuel(snapshot: Pick<Snapshot, 'standings'>, lane: number): Fuel | null {
  return snapshot.standings.find((standing) => standing.lane === lane)?.fuel ?? null;
}

/** The drivers of a team lane by name, the one who starts first; empty for
 * a single driver. */
export function crewNames(entry: Pick<Lane, 'driver' | 'drivers'>): string[] {
  const { driver, drivers } = entry;
  if (drivers.length === 0) return [];
  const others = drivers.filter((each) => each.id !== driver?.id);
  return [...(driver ? [driver] : []), ...others].map(shownName);
}
