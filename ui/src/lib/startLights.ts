// The start lights as the service reports them: counting down to a start
// or resume in the start mode of the occasion, green after the start,
// yellow during a pause.

import type { StartLights } from './protocol';

/** Whether the lights count down to a start or resume, also while they
 * are dark (a drag hold, a Le Mans start getting ready). */
export function isCountingDown(lights: StartLights | null): boolean {
  return lights?.counting ?? false;
}

/** The tone a display plays when the lights change from `before` to
 * `now`: `red` when the countdown reached a further step (a red light, a
 * traffic light's step, an amber), `go` when it ended in green for the
 * start, else `null`. */
export function lightsTone(
  before: StartLights | null,
  now: StartLights | null,
): 'red' | 'go' | null {
  const stepBefore = before?.counting === true ? before.step : 0;
  if (now?.counting === true && now.step > stepBefore) return 'red';
  if (before?.counting === true && now?.green === true) return 'go';
  return null;
}

/** How a race view shows the lights: big over the whole screen while
 * they count down and while green shows, small at the top while yellow
 * shows during a pause, so the standings stay readable. */
export function lightsSize(lights: StartLights): 'large' | 'compact' {
  return lights.yellow ? 'compact' : 'large';
}
