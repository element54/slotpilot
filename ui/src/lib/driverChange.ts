// Handing the car of a team to another of its drivers during a run: when
// race control may, and what the race views' dialog for it shows
// (views/DriverChangeDialog.svelte).

import { shownTeam, withPickNames } from './driverNames';
import type { Translate } from './i18n';
import { laneName } from './lanes';
import type { Lane, Snapshot } from './protocol';
import { offeredCommands } from './raceControl';
import { isField } from './shortcuts';
import { isCountingDown } from './startLights';
import { changeBadge } from './teams';

/** A lane whose car can go to another driver. */
export interface DriverChangeLane {
  lane: number;
  color: string;
  /** The team, or the lane's name for drivers put together for the run. */
  team: string;
  /** Every driver of the team in its order, so that none changes places. */
  drivers: {
    id: number;
    name: string;
    /** Is at the controller. */
    drives: boolean;
    /** Takes over at the change planned next. */
    next: boolean;
  }[];
  /** The change planned next, `due` once it waits to be made. */
  change: { text: string; due: boolean } | null;
}

/** Whether the drivers of teams can change now, as the service takes it:
 * while a practice or race runs or is paused. */
export function allowsDriverChange(
  snapshot: Pick<Snapshot, 'kind' | 'state' | 'start_lights'>,
): boolean {
  return (
    snapshot.kind !== 'qualifying' &&
    (snapshot.state === 'running' || snapshot.state === 'paused') &&
    !isCountingDown(snapshot.start_lights ?? null)
  );
}

/** The lanes whose driver can change now, in their order; none while no
 * change is allowed. */
export function driverChangeLanes(snapshot: Snapshot, t: Translate): DriverChangeLane[] {
  if (!allowsDriverChange(snapshot)) return [];
  return snapshot.track.lanes.flatMap((entry, lane) => {
    const standing = snapshot.standings.find((standing) => standing.lane === lane);
    if (!standing || !entry.team || entry.drivers.length < 2) return [];
    const planned = standing.next_change;
    const text = changeBadge(standing, t);
    return [
      {
        lane,
        color: entry.color,
        team: teamName(snapshot.track.lanes, lane, entry.team, t),
        drivers: withPickNames(entry.drivers).map(({ id, name }) => ({
          id,
          name,
          drives: id === entry.driver?.id,
          next: id === planned?.driver.id,
        })),
        change: planned && text !== null ? { text, due: planned.in_ms <= 0 } : null,
      },
    ];
  });
}

/** A team's own name; one that only lists its drivers says nothing beside
 * them. */
function teamName(
  lanes: Lane[],
  lane: number,
  team: NonNullable<Lane['team']>,
  t: Translate,
): string {
  const { drivers } = lanes[lane];
  const listed = team.id == null && team.name === drivers.map((driver) => driver.name).join(' / ');
  return listed ? laneName(lanes, lane, t) : shownTeam(team, drivers);
}

/** Whether a planned change waits to be made on one of `lanes`. */
export function isChangeDue(lanes: readonly DriverChangeLane[]): boolean {
  return lanes.some((lane) => lane.change?.due);
}

/** Whether a key pressed in the dialog stops the race: the space bar, as
 * cars are moving behind it. It never resumes there. */
export function stopsRace(
  key: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'repeat'>,
  snapshot: Snapshot,
): boolean {
  if (key.key !== ' ' || key.repeat) return false;
  if (key.ctrlKey || key.metaKey || key.altKey || key.shiftKey) return false;
  return offeredCommands(snapshot).includes('pause');
}

/** What the space bar does in a dialog the cars go on behind: it stops the
 * run or calls its countdown off (`stop`), wherever the focus is but in a
 * field that takes a space (a number does not), and while the run is paused
 * or the key held down it does `nothing`, so that a second press neither
 * answers a question nor presses the button clicked last. `null`: the dialog has the key, as it has every other one. */
export function spaceBehindDialog(
  event: Pick<
    KeyboardEvent,
    'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'repeat' | 'target'
  >,
  snapshot: Snapshot,
): 'stop' | 'nothing' | null {
  const target = event.target as HTMLInputElement | null;
  const number = target?.type === 'number' || target?.inputMode === 'numeric';
  if (event.key !== ' ' || (isField(target) && !number)) return null;
  if (stopsRace(event, snapshot)) return 'stop';
  const under = snapshot.state === 'paused' || offeredCommands(snapshot).includes('pause');
  return under ? 'nothing' : null;
}
