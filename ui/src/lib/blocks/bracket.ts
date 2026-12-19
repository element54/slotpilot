// The block `bracket`: the tournament bracket of the race under way, the
// tree the view `bracket` shows (BracketTree.svelte in its display look),
// scaled to the block's field. `bracketOf` is what both show.

import { bracketColumns, liveBracket, type BracketColumn } from '../bracket';
import { entrantName, entrantOf } from '../meeting';
import type { Snapshot } from '../protocol';

/** The columns of the bracket of the race under way, by round; `null`
 * without one. */
export function bracketOf(snapshot: Pick<Snapshot, 'meeting' | 'state'>): BracketColumn[] | null {
  const meeting = snapshot.meeting;
  if (!meeting) return null;
  const name = (driver: number) => {
    const entrant = entrantOf(meeting, driver);
    return entrant ? entrantName(entrant) : '–';
  };
  const bracket = liveBracket(meeting, snapshot.state, name);
  return bracket ? bracketColumns(bracket.rounds, bracket.duels) : null;
}
