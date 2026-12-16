// A tournament bracket as it is shown: in race control, in the race views
// between duels and in the bracket's own view (the snapshot's meeting), and
// in a saved overall result (its `bracket`). Both become the same columns of
// duels, one per round, the match for third place under the final.

import type { RaceResult } from './api';
import type { MessageKey, Params } from './i18n';
import { heatStatus } from './meeting';
import type { Meeting, RaceStatus } from './protocol';

/** One side of a duel as shown. */
export type BracketSide =
  | {
      kind: 'entrant';
      /** The driver's id, as entrants and entries name them. */
      driver: number;
      name: string;
      /** Counting from 1. */
      seed: number;
      /** Laps of both runs added up; `null` before the first run. */
      laps: number | null;
      /** The race clocks of the last laps added up, in ms; `null` without a lap. */
      timeMs: number | null;
      disqualified: boolean;
      /** Whether this side won the duel. */
      won: boolean;
    }
  | { kind: 'bye' }
  | { kind: 'open' };

/** Where a duel stands: `walkover` won by a bye, `open` waiting for a
 * duel before it, `planned` its sides known, then `next`, `driving`,
 * `driven`. */
export type DuelStatus = 'open' | 'walkover' | 'planned' | 'next' | 'driving' | 'driven';

export interface BracketDuel {
  /** Its position among all duels, as in the snapshot and the result. */
  index: number;
  round: number;
  thirdPlace: boolean;
  sides: BracketSide[];
  status: DuelStatus;
  /** The run under way or next, counting from 1 (1 or 2); `null` else. */
  run: number | null;
}

export interface BracketColumn {
  /** The round's title, as a text key. */
  title: { key: MessageKey; params: Params };
  duels: BracketDuel[];
}

/** The title of round `round` (counting from 0) of a bracket of `rounds`
 * rounds: the final, the semi-finals, the quarter-finals, else its number. */
export function roundTitle(round: number, rounds: number): { key: MessageKey; params: Params } {
  switch (rounds - 1 - round) {
    case 0:
      return { key: 'bracket.final', params: {} };
    case 1:
      return { key: 'bracket.semi_final', params: {} };
    case 2:
      return { key: 'bracket.quarter_final', params: {} };
    default:
      return { key: 'bracket.round', params: { number: round + 1 } };
  }
}

/** The duels in columns by round, the match for third place in the final's
 * column under the final. */
export function bracketColumns(rounds: number, duels: BracketDuel[]): BracketColumn[] {
  return Array.from({ length: rounds }, (_, round) => ({
    title: roundTitle(round, rounds),
    duels: duels
      .filter((duel) => duel.round === round)
      .sort((a, b) => Number(a.thirdPlace) - Number(b.thirdPlace)),
  }));
}

/** The status of a duel from where its runs stand and whether it was won. */
function duelStatus(
  runs: ('driven' | 'driving' | 'next' | 'planned')[],
  sides: BracketSide[],
  won: boolean,
): { status: DuelStatus; run: number | null } {
  const driving = runs.indexOf('driving');
  if (driving >= 0) return { status: 'driving', run: driving + 1 };
  const next = runs.indexOf('next');
  if (next >= 0) return { status: 'next', run: next + 1 };
  if (runs.length > 0 && runs.every((run) => run === 'driven')) {
    return { status: 'driven', run: null };
  }
  if (runs.length === 0 && won) return { status: 'walkover', run: null };
  if (sides.some((side) => side.kind === 'open')) return { status: 'open', run: null };
  return { status: 'planned', run: null };
}

/** The bracket of a race under way (or in setup as it would begin), by
 * `name` for each driver's id; `null` without one. */
export function liveBracket(
  meeting: Meeting,
  state: RaceStatus,
  name: (driver: number) => string,
): {
  rounds: number;
  duels: BracketDuel[];
  unusedLane: number | null;
  unusedLaneOff: boolean;
} | null {
  const bracket = meeting.bracket;
  if (!bracket) return null;
  const duels = bracket.duels.map((duel, index): BracketDuel => {
    const sides = duel.sides.map((side, at): BracketSide => {
      if (side.kind !== 'entrant') return { kind: side.kind };
      const started = duel.heats.some((heat) =>
        ['driving', 'driven'].includes(heatStatus(meeting, heat, state)),
      );
      return {
        kind: 'entrant',
        driver: side.driver,
        name: name(side.driver),
        seed: side.seed,
        laps: started ? side.laps : null,
        timeMs: side.laps > 0 ? side.time_ms : null,
        disqualified: side.disqualified,
        won: duel.winner === at,
      };
    });
    const runs = duel.heats.map((heat) => heatStatus(meeting, heat, state));
    return {
      index,
      round: duel.round,
      thirdPlace: duel.third_place,
      sides,
      ...duelStatus(runs, sides, duel.winner !== null),
    };
  });
  return {
    rounds: bracket.rounds,
    duels,
    unusedLane: bracket.unused_lane,
    unusedLaneOff: bracket.unused_lane_off,
  };
}

/** The bracket of a saved overall result, by `name` for each driver's id;
 * `null` without one. */
export function savedBracket(
  result: Pick<RaceResult, 'bracket'>,
  name: (driver: number) => string,
): { rounds: number; duels: BracketDuel[] } | null {
  const bracket = result.bracket;
  if (!bracket) return null;
  const duels = bracket.duels.map((duel, index): BracketDuel => {
    const heats = duel.heats ?? [];
    const sides = duel.sides.map((side, at): BracketSide => {
      if (side.kind !== 'entrant') return { kind: side.kind };
      return {
        kind: 'entrant',
        driver: side.driver,
        name: name(side.driver),
        seed: side.seed,
        laps: heats.length > 0 ? side.laps : null,
        timeMs: side.time_s === null || side.time_s === undefined ? null : side.time_s * 1_000,
        disqualified: side.disqualified ?? false,
        won: duel.winner === at,
      };
    });
    const runs = heats.map(() => 'driven' as const);
    return {
      index,
      // Saved rounds count from 1.
      round: duel.round - 1,
      thirdPlace: duel.third_place ?? false,
      sides,
      ...duelStatus(runs, sides, duel.winner !== undefined),
    };
  });
  return { rounds: bracket.rounds, duels };
}

/** The duel under way or next, if any. */
export function currentDuel(duels: BracketDuel[]): BracketDuel | null {
  return duels.find((duel) => duel.status === 'driving' || duel.status === 'next') ?? null;
}

/** A place as a position column writes it: `3`, or a shared one `5–8`. */
export function placeText(from: number, to: number = from): string {
  return to > from ? `${from}–${to}` : `${from}`;
}
