// The chaos button: a phone as a chaos button for anyone, the race's
// state above it. It calls chaos while something runs or the start lights
// count down, as a chaos button without a lane does. Race control, logged
// in on the phone, gets its command buttons in its place while nothing runs
// (`showsRaceCommands`), locked at first (`lockCommands`).

import { stateText, type Turns } from '../meeting';
import type { MessageKey } from '../i18n';
import type { RaceStatus } from '../protocol';

/** How long the command buttons stay locked once they have taken the chaos
 * button's place, so that hasty taps on chaos do not hit e.g. resume. */
const COMMANDS_LOCK_MS = 3_000;

/** Calls `unlock` when the lock of command buttons that appear now is
 * over; gives a way to forget it, for when they go before. */
export function lockCommands(unlock: () => void): () => void {
  const timer = setTimeout(unlock, COMMANDS_LOCK_MS);
  return () => clearTimeout(timer);
}

/** What the view shows: the race's state, and whether the button calls
 * chaos now. During a replay (`replay`) it never does: what it shows is
 * not the race; nor while the page warns that the connection is lost
 * (`lost`): the call would be dropped. */
export function chaosButton(
  state: RaceStatus,
  countingDown: boolean,
  chaosSwitches: readonly (number | null)[],
  replay = false,
  lost = false,
  turns: Turns = null,
): { status: MessageKey; active: boolean } {
  if (replay) return { status: 'replay.badge', active: false };
  if (lost)
    return {
      ...chaosButton(state, countingDown, chaosSwitches, false, false, turns),
      active: false,
    };
  if (countingDown) return { status: 'lights.label', active: true };
  if (chaosSwitches.length > 0 && state !== 'running') {
    return { status: 'chaos_view.switch_on', active: false };
  }
  return { status: stateText(state, turns), active: state === 'running' };
}
