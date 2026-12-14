// Race control's commands on the race views, so that one screen is enough
// for a race: the buttons while the race does not run, the shortcuts
// always. Displays without a login as race control have neither.

import type { Role } from '../api';
import { can } from '../permissions';
import type { DeviceStatus, RaceCommand, Snapshot } from '../protocol';
import { isHeldBack, offeredCommands } from '../raceControl';
import { shortcutFor } from '../shortcuts';
import { isCountingDown } from '../startLights';
import { phoneButtons } from './phone';
import type { Design } from './route';

/** Whether race control's buttons show over a view: not while the race
 * runs, never over the chaos button, nor over the phone's own buttons to
 * pause and resume. */
export function showsRaceCommands(design: Design, snapshot: Snapshot, role: Role | null): boolean {
  if (design === 'chaos' || !can(role, 'control_race')) return false;
  const countingDown = isCountingDown(snapshot.start_lights ?? null);
  if (design === 'phone' && phoneButtons(snapshot.state, role, countingDown).toggle !== null) {
    return false;
  }
  return snapshot.state !== 'running' || countingDown;
}

/** The command of a key on a view, as on the race page. While the display
 * still asks about its sound (`asking`), or a run broken off waits to be
 * recovered, which a start would throw away (`recovery`), only a pause. */
export function keyCommand(
  key: string,
  design: Design,
  snapshot: Snapshot,
  devices: readonly DeviceStatus[],
  role: Role | null,
  waiting: { asking: boolean; recovery: boolean },
): RaceCommand | null {
  if (design === 'chaos' || !can(role, 'control_race')) return null;
  const offered = offeredCommands(snapshot).filter(
    (command) =>
      command === 'pause' ||
      !(waiting.asking || waiting.recovery || isHeldBack(command, snapshot, devices)),
  );
  const shortcut = shortcutFor(key, offered);
  return shortcut === 'help' ? null : shortcut;
}
