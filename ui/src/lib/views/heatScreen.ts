// Logic of the finish screen of a heat: between the heats of a race in
// heats, until the next one starts, every race view shows the result of the
// heat just driven, who drives next and the standings of its round so far;
// likewise between the groups or drivers of a qualifying by turns.

import { shownTeam } from '../driverNames';
import { openEvening } from '../evening';
import { entrantOf, heatsOf, type HeatsPlan } from '../meeting';
import type {
  DriverRef,
  Entrant,
  Heat,
  Meeting,
  Podium,
  PodiumEntry,
  QualifyingPlan,
  Snapshot,
} from '../protocol';
import { entrantViewName, oneLine, type ViewName } from './names';

/** Which screen covers the race views: the winner screen once a run is
 * over, between heats the finish screen of a heat or, in a tournament
 * bracket, the bracket, in setup during a race evening its plan and once it
 * is closed the day, until something else is set up, or none.
 * A run nobody drove (no drivers, no laps) has no winner: the view stays. */
export function resultScreen(
  snapshot: Snapshot | null,
): 'winner' | 'heat' | 'bracket' | 'evening' | 'day' | null {
  if (snapshot?.podium) return snapshot.podium.entries.length > 0 ? 'winner' : null;
  if (snapshot?.evening && snapshot.state === 'setup' && !snapshot.start_lights) {
    if (openEvening(snapshot)) return 'evening';
    if (!snapshot.evening.set_aside) return 'day';
  }
  // A qualifying by turns may come before a tournament bracket.
  const bracket = snapshot?.qualifying?.plan ? null : snapshot?.meeting?.bracket;
  if (bracket && snapshot?.state === 'between_runs') return 'bracket';
  return snapshot?.heat_podium && heatsOf(snapshot) ? 'heat' : null;
}

/** Who `entrant` is in a classification. */
function whoIs(entrant: Entrant | undefined) {
  return {
    driver: entrant?.driver ?? null,
    team: entrant?.team ? shownTeam(entrant.team, entrant.drivers) : null,
    // As the winner screen has it: a team's own, never its starter's.
    melody: (entrant?.team ? entrant.team.melody : entrant?.driver.melody) ?? null,
    car: entrant?.car ?? null,
  };
}

/** The standings of a qualifying by turns so far, by best lap, as a
 * classification; without those who have not driven yet. */
export function qualifyingSoFar(plan: QualifyingPlan): Podium {
  const drove = plan.standings.filter((standing) =>
    plan.runs.some(
      (run) => run.driven && run.seats.some((seat) => seat.driver === standing.driver),
    ),
  );
  const entries = drove.map((standing, index): PodiumEntry => ({
    position: index + 1,
    lane: standing.lane,
    ...whoIs(entrantOf(plan, standing.driver)),
    laps: standing.laps,
    time_ms: null,
    best_lap_ms: standing.best_lap_ms,
    disqualified: standing.disqualified,
  }));
  return { ranking: 'qualifying', entries, track_record: null };
}

/** The standings of the round of heat `heat` so far, as a classification:
 * of the heats, or of the final once it is driven. */
export function roundSoFar(meeting: Meeting, heat: number): Podium {
  const round = meeting.heats[heat]?.round ?? 'heats';
  const standings = meeting.rounds.find((r) => r.round === round)?.standings ?? [];
  const entries = standings.map((standing, index): PodiumEntry => {
    return {
      position: index + 1,
      lane: null,
      ...whoIs(entrantOf(meeting, standing.driver)),
      laps: standing.laps,
      time_ms: standing.laps > 0 ? standing.time_ms : null,
      best_lap_ms: standing.best_lap_ms,
      disqualified: false,
      ...(standing.metre_laps != null ? { metre_lap: standing.metre_laps } : {}),
    };
  });
  // A consistency race places by the spread, which only it carries.
  const consistency = standings.some((standing) => standing.consistency);
  return { ranking: consistency ? 'consistency' : 'race', entries, track_record: null };
}

/** The ids of the drivers on the lanes a display chose in heat `heat`, whom
 * it shows apart in the standings and the next heat too; with all lanes
 * (`null`) none. */
export function ownDrivers(
  meeting: HeatsPlan,
  heat: number,
  chosen: readonly number[] | null,
): number[] {
  const seats = meeting.heats[heat]?.seats ?? [];
  return seats.filter((seat) => chosen?.includes(seat.lane)).map((seat) => seat.driver);
}

/** Who drives on which lane in the next heat, in lane order; `drivers` are
 * those of the run. */
export function nextSeats(
  meeting: HeatsPlan,
  drivers: readonly DriverRef[],
): (Heat['seats'][number] & { name: ViewName })[] {
  const seats = meeting.heats[meeting.current_heat ?? -1]?.seats ?? [];
  return seats
    .map((seat) => {
      const entrant = entrantOf(meeting, seat.driver);
      return { ...seat, name: entrant ? entrantViewName(entrant, drivers) : oneLine('–') };
    })
    .sort((a, b) => a.lane - b.lane);
}

/** Which gauges the next heat's list shows beside its drivers, the tank
 * above the tires: those the snapshot gives the next heat's seats, as race
 * control's heat plan shows them (only while drivers take them from heat to
 * heat; the final starts with full tanks and new tires). */
export function nextGauges(
  seats: readonly Pick<Heat['seats'][number], 'fuel' | 'tires'>[],
): ('fuel' | 'tires')[] {
  return (['fuel', 'tires'] as const).filter((gauge) => seats.some((seat) => seat[gauge]));
}

/** Which of `entries` a list with room for `rows` lines shows: all if they
 * fit; else one line says how many are left out, and the rest goes to the
 * drivers the display chose (`own`) and the best. */
export function rowsShown(entries: PodiumEntry[], rows: number, own: number[]): Set<PodiumEntry> {
  if (entries.length <= rows) return new Set(entries);
  const isOwn = (entry: PodiumEntry) => entry.driver !== null && own.includes(entry.driver.id);
  const first = [...entries.filter(isOwn), ...entries.filter((entry) => !isOwn(entry))];
  return new Set(first.slice(0, Math.max(1, rows - 1)));
}

/** The heights of the parts beside the heat's result, in pixels of the
 * 1600 × 900 draft. */
const SIDE = 744;
const HEADING = 46;
const BETWEEN = 28;
/** The column titles and, of the standings, the line of who is left out. */
const COLUMNS = 24;
const ROW = { least: 34, most: 56 };

/** How `standings` drivers and `next` seats share the height beside the
 * heat's result: the height of a row of each, and for how many lines the
 * standings have room. */
export function sideRows(standings: number, next: number) {
  const nextRow = Math.min(ROW.most, 300 / Math.max(1, next));
  const room = SIDE - 2 * HEADING - BETWEEN - COLUMNS - next * nextRow;
  const rows = Math.min(standings, Math.floor(room / ROW.least));
  return { rows, row: Math.min(ROW.most, room / Math.max(1, rows)), nextRow };
}
