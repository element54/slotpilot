// The standings of everyone, for race control beside those of the lanes:
// over all groups of a qualifying whose drivers take turns, and of a
// practice whose drivers did.

import type { Translate } from './i18n';
import { laneName } from './lanes';
import { entrantName, entrantOf } from './meeting';
import type { QualifyingPlan, Snapshot } from './protocol';
import { practiceName, practiceStandings } from './views/practice';

export interface OverallRow {
  name: string;
  /** The lane of the best lap; `null` before one. */
  lane: string | null;
  /** On a lane now, where that is not everyone. */
  driving: boolean;
  laps: number;
  /** Best laps struck by penalties. */
  struck: number;
  disqualified: boolean;
  best_lap_ms: number | null;
}

type Shown = Pick<Snapshot, 'track' | 'practice'> & {
  qualifying?: { plan?: QualifyingPlan | null };
};

/** Everyone who drove, best first; empty where the standings of the lanes
 * have everyone. */
export function overallRows(snapshot: Shown, t: Translate): OverallRow[] {
  const { lanes } = snapshot.track;
  const plan = snapshot.qualifying?.plan;
  if (plan) {
    return plan.standings.map((standing) => {
      const entrant = entrantOf(plan, standing.driver);
      return {
        name: entrant ? entrantName(entrant) : '–',
        lane: standing.lane === null ? null : laneName(lanes, standing.lane, t),
        driving: false,
        laps: standing.laps,
        struck: standing.laps_deducted,
        disqualified: standing.disqualified,
        best_lap_ms: standing.best_lap_ms,
      };
    });
  }
  return practiceStandings(snapshot).map((standing) => ({
    name: practiceName(standing, lanes, t),
    lane: standing.best_lap_ms === null ? null : laneName(lanes, standing.lane, t),
    driving: standing.on_lane !== null,
    laps: standing.laps,
    struck: 0,
    disqualified: false,
    best_lap_ms: standing.best_lap_ms,
  }));
}
