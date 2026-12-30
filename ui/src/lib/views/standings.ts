// The standings as a race view shows them: only the chosen lanes, in the
// order of the race, with values derived from the snapshot.

import {
  isRace,
  usesFuel,
  type Fuel,
  type KnockedOut,
  type Tires,
  type Gap,
  type LiveConsistency,
  type NextChange,
  type QualifyingPlan,
  type SessionKind,
  type Snapshot,
  type Standing,
  type StopAndGo,
} from '../protocol';
import type { Translate } from '../i18n';
import { laneLabel } from '../lanes';
import { entrantName } from '../meeting';
import { gapLabel } from '../session';
import { formatLapTime } from '../format';
import { practiceName, practiceStandings, withEveryone } from './practice';

export interface ViewRow {
  lane: number;
  /** Position in the whole race, counted from 1, also when only some lanes
   * are shown. */
  position: number;
  laps: number;
  last_lap_ms: number | null;
  best_lap_ms: number | null;
  /** The driver has reached the finish, so the view shows the finish mark;
   * never one disqualified. */
  finished: boolean;
  /** Gap to the race leader; races only. */
  gap: Gap | null;
  /** Gap to the row above in the view; races only. */
  interval: Gap | null;
  /** The best lap is the fastest lap of all lanes. */
  fastest: boolean;
  /** The last lap was a personal best. */
  newBest: boolean;
  /** The tank, in a race with fuel. */
  fuel: Fuel | null;
  /** The tires, in a race with tire wear. */
  tires: Tires | null;
  /** Penalty time added to the driver's total. */
  penalty_ms: number;
  /** Laps taken off by penalties; in qualifying, best laps struck. */
  laps_deducted: number;
  disqualified: boolean;
  /** A stop-and-go still to serve; races only. */
  stop_and_go: StopAndGo | null;
  /** Pit stops made. */
  pit_stops: number;
  /** Pit stops still required; races only, `null` without such a rule. */
  pit_stops_open: number | null;
  /** The planned driver change of a team; `null` if none. */
  next_change: NextChange | null;
  /** How evenly the driver laps, in a consistency race only, which shows
   * it in place of the gap. */
  consistency: LiveConsistency | null;
  /** In a knock-out race, when the driver went out; `null` while in. */
  knocked_out: KnockedOut | null;
  /** In a knock-out race, the driver is warned to go out next. */
  in_danger: boolean;
  /** In a race ending with the metre lap, how far the driver got on the
   * last lap, in marks, once race control entered it; `null` before. */
  metre_lap: number | null;
}

/** The lanes a view shows: the chosen ones the track has, else all. */
export function shownLanes(chosen: number[] | null, laneCount: number): number[] {
  const all = Array.from({ length: laneCount }, (_, index) => index);
  return chosen === null ? all : all.filter((lane) => chosen.includes(lane));
}

/** How far `behind` is behind `ahead`, from their gaps to the leader;
 * `null` before the first lap, or if the time is not known (on the same
 * lap, but both laps behind the leader). */
export function gapBetween(ahead: Standing, behind: Standing): Gap | null {
  if (ahead.laps === 0) return null;
  if (behind.laps < ahead.laps) return { kind: 'laps', laps: ahead.laps - behind.laps };
  const leaderTime = (gap: Gap | null) => (gap === null ? 0 : gap.kind === 'time' ? gap.ms : null);
  const own = leaderTime(behind.gap);
  const other = leaderTime(ahead.gap);
  if (own === null || other === null || own < other) return null;
  return { kind: 'time', ms: own - other };
}

/** The fastest lap of all lanes, or `null` before the first lap time. */
export function fastestLap(standings: Standing[]): { lane: number; ms: number } | null {
  let fastest: { lane: number; ms: number } | null = null;
  for (const { lane, best_lap_ms: ms } of standings) {
    if (ms !== null && (fastest === null || ms < fastest.ms)) fastest = { lane, ms };
  }
  return fastest;
}

/** The best time to mark as the fastest: of all lanes, in a qualifying by
 * turns of everyone who drove so far. */
export function fastestTime(
  standings: Standing[],
  plan: QualifyingPlan | null | undefined,
): number | null {
  const lanes = fastestLap(standings)?.ms ?? null;
  if (!plan) return lanes;
  const times = plan.standings
    .filter((standing) => !standing.disqualified)
    .map((standing) => standing.best_lap_ms)
    .concat(lanes)
    .filter((ms) => ms !== null);
  return times.length > 0 ? Math.min(...times) : null;
}

/** The best time to mark as the fastest in the run shown: of everyone who
 * drove, also of those without a lane now. */
export function fastestTimeOf(snapshot: RunShown): number | null {
  return fastestTime(withEveryone(snapshot).standings, snapshot.qualifying?.plan);
}

type RunShown = Pick<Snapshot, 'standings' | 'track' | 'kind' | 'qualifying'> &
  Partial<Pick<Snapshot, 'practice'>>;

/** Where a driver who is alone on the track in a qualifying by turns stands
 * among all; `null` in a group, which has its own order. */
export function placeAlone(plan: QualifyingPlan | null | undefined, lane: number): number | null {
  const seats = plan?.runs[plan.shown_run ?? plan.current_run ?? -1]?.seats ?? [];
  if (!plan || seats.length !== 1 || plan.runs.some((run) => run.seats.length > 1)) return null;
  const driver = seats[0].lane === lane ? seats[0].driver : null;
  const at = plan.standings.findIndex((standing) => standing.driver === driver);
  return at < 0 ? null : at + 1;
}

/** The fastest lap of the run and what whoever drove it is called. In a
 * qualifying by turns it is that of all groups or drivers so far, in a
 * practice in turns of everyone, and the one to beat may not be on the
 * track. */
export function fastestOfRun(
  snapshot: Pick<Snapshot, 'standings' | 'track' | 'qualifying'> &
    Partial<Pick<Snapshot, 'practice'>>,
  t: Translate,
): { name: string; lane: number; ms: number } | null {
  const { standings, track, qualifying } = snapshot;
  const everyone = practiceStandings(snapshot).filter((entry) => entry.best_lap_ms !== null);
  if (everyone.length > 0) {
    // Equal times stay in the order of the standings.
    const best = everyone.reduce((a, b) => (b.best_lap_ms! < a.best_lap_ms! ? b : a));
    return {
      name: practiceName(best, track.lanes, t),
      lane: best.lane,
      ms: best.best_lap_ms!,
    };
  }
  const plan = qualifying?.plan;
  if (plan) {
    const best = plan.standings.find((standing) => !standing.disqualified);
    const entrant = plan.entrants.find((entrant) => entrant.driver.id === best?.driver);
    if (!best || !entrant || best.best_lap_ms === null) return null;
    return { name: entrantName(entrant), lane: best.lane ?? 0, ms: best.best_lap_ms };
  }
  const fastest = fastestLap(standings);
  return fastest && { ...fastest, name: laneLabel(track.lanes, fastest.lane, t) };
}

/** The rows of the chosen lanes (`null`: all) in the run shown, with place
 * and fastest lap among everyone who drove (`viewRows`). */
export function rowsOf(snapshot: RunShown, lanes: number[] | null): ViewRow[] {
  const { standings } = withEveryone(snapshot);
  return viewRows(standings, lanes, snapshot.kind, snapshot.qualifying?.plan);
}

/** The rows of the chosen lanes (`null`: all), in the order of the race.
 * With the `plan` of a qualifying by turns, the fastest lap is that of
 * everyone so far, and a driver alone on the track has the place among
 * all. */
export function viewRows(
  standings: Standing[],
  lanes: number[] | null,
  kind: SessionKind,
  plan: QualifyingPlan | null = null,
): ViewRow[] {
  const fastest = fastestTime(standings, plan);
  const race = isRace(kind);
  const rows: ViewRow[] = [];
  let above: Standing | null = null;
  standings.forEach((standing, index) => {
    if (lanes !== null && !lanes.includes(standing.lane)) return;
    rows.push({
      lane: standing.lane,
      position: placeAlone(plan, standing.lane) ?? index + 1,
      laps: standing.laps,
      last_lap_ms: standing.last_lap_ms,
      best_lap_ms: standing.best_lap_ms,
      finished: standing.finished && !standing.disqualified,
      gap: race ? standing.gap : null,
      interval: race && above !== null ? gapBetween(above, standing) : null,
      fastest: fastest !== null && standing.best_lap_ms === fastest,
      newBest: standing.last_lap_ms !== null && standing.last_lap_ms === standing.best_lap_ms,
      fuel: usesFuel(kind) ? standing.fuel : null,
      tires: usesFuel(kind) ? (standing.tires ?? null) : null,
      penalty_ms: race ? standing.penalty_ms : 0,
      laps_deducted: standing.laps_deducted,
      disqualified: standing.disqualified,
      stop_and_go: race ? standing.stop_and_go : null,
      pit_stops: standing.pit_stops,
      pit_stops_open: race ? standing.pit_stops_open : null,
      next_change: standing.next_change ?? null,
      consistency: race ? (standing.consistency ?? null) : null,
      knocked_out: standing.knocked_out ?? null,
      in_danger: standing.in_danger ?? false,
      metre_lap: standing.metre_lap ?? null,
    });
    above = standing;
  });
  return rows;
}

/** How a row stands in a race: leading, else its gap to the leader, or in
 * a consistency race its spread; empty outside a race, before its first lap
 * or without a gap. */
export function raceGapText(kind: SessionKind, row: ViewRow, t: Translate): string {
  if (kind !== 'race' || row.laps === 0) return '';
  if (row.consistency !== null) return spreadText(row.consistency);
  if (row.position === 1) return t('view.leads');
  return gapLabel(row.gap, t);
}

/** A driver's spread in a consistency race: `±0.049`, in brackets while
 * too few laps count to place the driver by it; `–` before it has one. */
export function spreadText(consistency: LiveConsistency): string {
  if (consistency.spread_ms === null) return '–';
  const spread = `±${formatLapTime(consistency.spread_ms)}`;
  return consistency.rated ? spread : `(${spread})`;
}

/** How far a lap was off the driver's mean: `+0.060` slower, `-0.040`
 * faster; empty without one. */
export function offMeanText(ms: number | null | undefined): string {
  if (ms === null || ms === undefined) return '';
  const sign = ms > 0 ? '+' : ms < 0 ? '-' : '±';
  return `${sign}${formatLapTime(Math.abs(ms))}`;
}
