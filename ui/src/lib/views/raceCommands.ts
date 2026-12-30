// Race control's commands on the race views, so that one screen is enough
// for a race: the buttons, during a run folded to the pause (in a block of
// their own on a layout always all), the metre laps once the time is up, who
// drives in setup and during a practice, the shortcuts always, except on the chaos button. Displays without a login as
// race control have none of it.

import type { Role } from '../api';
import { owesMetreLaps, positionFields } from '../markEntry';
import { can } from '../permissions';
import { turnsOf } from '../meeting';
import type { ClientMessage, DeviceStatus, RaceCommand, Snapshot } from '../protocol';
import { inHeats, isHeldBack, offeredCommands } from '../raceControl';
import { shortcutFor } from '../shortcuts';
import { isCountingDown } from '../startLights';
import { phoneButtons } from './phone';
import { practiceOpen } from './practice';
import { viewEntry, type ViewId } from './directory';

/** Whether race control's buttons show over a view, folded during a run
 * (`foldedCommands`). The phone (`controls` `phone` in the directory) calls
 * a countdown off with its own button. On the chaos button (`chaos`) they
 * take the place of the button, so it stays during a run and a countdown,
 * and while a chaos switch is on. A layout with a block of their own
 * (`block`) has them there at any time, as the race page has them: they
 * cover nothing. */
export function showsRaceCommands(view: ViewId, snapshot: Snapshot, role: Role | null): boolean {
  if (!can(role, 'control_race')) return false;
  const controls = viewEntry(view)?.controls;
  if (controls === 'block') return true;
  const countingDown = isCountingDown(snapshot.start_lights ?? null);
  if (controls === 'chaos') {
    return snapshot.state !== 'running' && !countingDown && snapshot.chaos_switches.length === 0;
  }
  return controls !== 'phone' || !countingDown;
}

/** How race control's buttons fold over a view, `null` where all of them
 * show: during a run only the pause stays, and beside the phone's own
 * button to pause or resume nothing (`elsewhere`: what that gives); the
 * others come out by a button of their own. Not in a countdown, where the
 * pause calling it off is all there is before a run. */
export function foldedCommands(
  view: ViewId,
  snapshot: Snapshot,
  role: Role | null,
): { elsewhere: RaceCommand[] } | null {
  const controls = viewEntry(view)?.controls;
  if (controls === 'block' || controls === 'chaos') return null;
  if (isCountingDown(snapshot.start_lights ?? null)) return null;
  if (controls === 'phone' && phoneButtons(snapshot.state, role).toggle !== null) {
    return { elsewhere: ['pause', 'resume'] };
  }
  return snapshot.state === 'running' ? { elsewhere: [] } : null;
}

/** Whether a view asks race control for the metre laps now, in a dialog
 * that opens by itself: wherever its buttons are, but not on the chaos
 * button. */
export function asksMetreLaps(view: ViewId, snapshot: Snapshot, role: Role | null): boolean {
  return (
    can(role, 'control_race') && viewEntry(view)?.controls !== 'chaos' && owesMetreLaps(snapshot)
  );
}

/** Whether a view offers race control what the race page has beside the
 * commands while nothing runs: not in a countdown, nor on the chaos button,
 * which has the commands alone. */
function offersBeside(view: ViewId, snapshot: Snapshot, role: Role | null): boolean {
  return (
    can(role, 'control_race') &&
    viewEntry(view)?.controls !== 'chaos' &&
    !isCountingDown(snapshot.start_lights ?? null)
  );
}

/** Whether race control may note on a view where the cars stand, as the
 * race page offers it: between the heats, while a driver goes on from
 * there. */
export function notesPositions(view: ViewId, snapshot: Snapshot, role: Role | null): boolean {
  return (
    offersBeside(view, snapshot, role) &&
    inHeats(snapshot) &&
    positionFields(snapshot, (key) => key).length > 0
  );
}

/** What draws again on a view who drives when, as the race page offers it;
 * `null` where it does not. In setup only: the groups or the order of a
 * qualifying whose drivers take turns, and the start order of a race in
 * heats if it is drawn. */
export function drawAgain(
  view: ViewId,
  snapshot: Snapshot,
  role: Role | null,
): ClientMessage | null {
  if (!offersBeside(view, snapshot, role) || !can(role, 'manage_roster')) return null;
  const turns = turnsOf(snapshot);
  if (snapshot.state !== 'setup' || turns === null) return null;
  if (turns === 'heats') {
    const { heats = [], order } = snapshot.meeting ?? {};
    return heats.length > 0 && order === 'random' ? { type: 'draw_start_order' } : null;
  }
  return snapshot.qualifying.plan?.runs.length ? { type: 'draw_qualifying_order' } : null;
}

/** Whether race control may change who drives from a view, in a dialog:
 * where its buttons are, in setup until the start lights count down, and
 * during a practice until its time is up. */
export function changesDrivers(view: ViewId, snapshot: Snapshot, role: Role | null): boolean {
  if (!can(role, 'manage_roster') || !showsRaceCommands(view, snapshot, role)) return false;
  const inSetup = snapshot.state === 'setup' && !isCountingDown(snapshot.start_lights ?? null);
  return inSetup || practiceOpen(snapshot);
}

/** The command of a key on a view, as on the race page. While the display
 * still asks about its sound (`asking`), or a run broken off waits to be
 * recovered, which a start would throw away (`recovery`), only a pause.
 * The chaos button has no shortcuts: its buttons are locked at first. */
export function keyCommand(
  key: string,
  view: ViewId,
  snapshot: Snapshot,
  devices: readonly DeviceStatus[],
  role: Role | null,
  waiting: { asking: boolean; recovery: boolean },
): RaceCommand | null {
  if (viewEntry(view)?.controls === 'chaos' || !can(role, 'control_race')) return null;
  const offered = offeredCommands(snapshot).filter(
    (command) =>
      command === 'pause' ||
      !(waiting.asking || waiting.recovery || isHeldBack(command, snapshot, devices)),
  );
  const shortcut = shortcutFor(key, offered);
  return shortcut === 'help' ? null : shortcut;
}
