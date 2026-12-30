// A practice whose drivers take turns on the lanes: the snapshot's
// standings have a row per lane, `practice.standings` everyone who drove.
// The lists of the race views show everyone, places and the fastest lap go
// by all of them.

import { shownName, shownTeam } from '../driverNames';
import type { Translate } from '../i18n';
import { laneName } from '../lanes';
import type { Lane, Practice, PracticeStanding, Snapshot, Standing } from '../protocol';

type Shown = Pick<Snapshot, 'track' | 'standings'> & { practice?: Practice };

/** The standings of everyone who drove, best first; empty while the
 * standings of the lanes say it all: in any other run, and until the first
 * lane changes its driver. */
export function practiceStandings(snapshot: { practice?: Practice }): PracticeStanding[] {
  return snapshot.practice?.standings ?? [];
}

/** `snapshot` with a row for everyone who drove in a practice in turns, in
 * the order of all: who has no lane now gets one of their own behind those
 * of the track, without a colour. Any other snapshot stays as it is. */
export function withEveryone<T extends Shown>(snapshot: T): T {
  const everyone = practiceStandings(snapshot);
  if (everyone.length === 0) return snapshot;
  const lanes = [...snapshot.track.lanes];
  const standings: Standing[] = [];
  for (const entry of everyone) {
    const own = snapshot.standings.find((standing) => standing.lane === entry.on_lane);
    if (own) {
      standings.push(own);
    } else if (entry.on_lane === null) {
      standings.push(waitingStanding(entry, lanes.length));
      lanes.push(waitingLane(entry));
    }
  }
  // A lane nobody drove on yet.
  standings.push(...snapshot.standings.filter((standing) => !standings.includes(standing)));
  return { ...snapshot, standings, track: { ...snapshot.track, lanes } };
}

/** The lanes of `withEveryone` a list shows on a display with `lanes`: also
 * those who wait, unless the display shows only some lanes. */
export function lanesOfEveryone(
  snapshot: Pick<Snapshot, 'track'>,
  everyone: Pick<Snapshot, 'track'>,
  lanes: number[],
): number[] {
  return lanes.length < snapshot.track.lanes.length ? lanes : [...everyone.track.lanes.keys()];
}

/** What an entry of `practiceStandings` is called: the team, else the
 * driver, else the lane nobody had. */
export function practiceName(
  { team, driver, lane }: Pick<PracticeStanding, 'team' | 'driver' | 'lane'>,
  lanes: Lane[],
  t: Translate,
): string {
  if (team) return shownTeam(team);
  return driver ? shownName(driver) : laneName(lanes, lane, t);
}

function waitingLane({ driver, car, team }: PracticeStanding): Lane {
  return {
    name: null,
    color: 'transparent',
    driver,
    car,
    team,
    drivers: [],
    refuel: 'none',
    scale: null,
    length_cm: null,
  };
}

function waitingStanding(entry: PracticeStanding, lane: number): Standing {
  return {
    lane,
    laps: entry.laps,
    last_lap_ms: entry.last_lap_ms,
    best_lap_ms: entry.best_lap_ms,
    finished: entry.finished,
    gap: null,
    fuel: null,
    penalty_ms: 0,
    recent_laps_ms: entry.last_lap_ms === null ? [] : [entry.last_lap_ms],
    timed_laps: entry.laps,
    previous_best_lap_ms: null,
    laps_deducted: 0,
    disqualified: false,
    stop_and_go: null,
    pit_stops: 0,
    pit_stops_open: null,
    next_change: null,
  };
}

/** Whether race control may change who drives in the practice under way:
 * until its time is up. */
export function practiceOpen(
  snapshot: Pick<Snapshot, 'kind' | 'state' | 'practice' | 'elapsed_ms'>,
): boolean {
  const { kind, state, practice, elapsed_ms: elapsed } = snapshot;
  if (kind !== 'practice' || (state !== 'running' && state !== 'paused')) return false;
  const limit = practice.time_limit_ms;
  return limit === null || elapsed < limit;
}
