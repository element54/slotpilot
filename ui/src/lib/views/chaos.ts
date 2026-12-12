// The chaos button: a phone as a chaos button for anyone, the race's
// state above it. It calls chaos while something runs or the start lights
// count down, as a chaos button without a lane does.

import type { MessageKey } from '../i18n';
import type { RaceStatus } from '../protocol';

/** What the view shows: the race's state, and whether the button calls
 * chaos now. */
export function chaosButton(
  state: RaceStatus,
  countingDown: boolean,
  chaosSwitches: readonly (number | null)[],
): { status: MessageKey; active: boolean } {
  if (countingDown) return { status: 'lights.label', active: true };
  if (chaosSwitches.length > 0 && state !== 'running') {
    return { status: 'chaos_view.switch_on', active: false };
  }
  return { status: `status.${state}`, active: state === 'running' };
}
