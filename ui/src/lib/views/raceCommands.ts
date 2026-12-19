// Race control's commands on the race views, so that one screen is enough
// for a race: the buttons while the race does not run (in a block of their
// own on a layout at any time), the shortcuts always, except on the chaos
// button. Displays without a login as race control have neither.

import type { Role } from '../api';
import { can } from '../permissions';
import type { DeviceStatus, RaceCommand, Snapshot } from '../protocol';
import { isHeldBack, offeredCommands } from '../raceControl';
import { shortcutFor } from '../shortcuts';
import { isCountingDown } from '../startLights';
import { phoneButtons } from './phone';
import { viewEntry, type ViewId } from './directory';

/** Whether race control's buttons show over a view: not while the race
 * runs, nor over the phone's own buttons to pause and resume (`controls`
 * `phone` in the directory). On the chaos button (`chaos`) they take the
 * place of the button, so it stays also during a countdown, and while a
 * chaos switch is on. A layout with a block of their own (`block`) has
 * them there at any time, as the race page has them: they cover nothing. */
export function showsRaceCommands(view: ViewId, snapshot: Snapshot, role: Role | null): boolean {
  if (!can(role, 'control_race')) return false;
  const controls = viewEntry(view)?.controls;
  if (controls === 'block') return true;
  const countingDown = isCountingDown(snapshot.start_lights ?? null);
  if (controls === 'chaos' && (countingDown || snapshot.chaos_switches.length > 0)) return false;
  if (controls === 'phone' && phoneButtons(snapshot.state, role, countingDown).toggle !== null) {
    return false;
  }
  return snapshot.state !== 'running' || countingDown;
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
