// The start lights as the service reports them: red while they count down
// to a start or resume, green after the start, yellow during a pause.

import type { StartLights } from './protocol';

/** Whether the lights count down to a start or resume. */
export function isCountingDown(lights: StartLights | null): boolean {
  return (lights?.red ?? 0) > 0;
}

/** The tone a display plays when the lights change from `before` to
 * `now`: `red` when red lights came on, `go` when they went out for the
 * start, else `null`. */
export function lightsTone(
  before: StartLights | null,
  now: StartLights | null,
): 'red' | 'go' | null {
  const redBefore = before?.red ?? 0;
  if (now !== null && now.red > redBefore) return 'red';
  if (redBefore > 0 && now?.green === true) return 'go';
  return null;
}

/** How a race view shows the lights: big over the whole screen while
 * they count down and while green shows, small at the top while yellow
 * shows during a pause, so the standings stay readable. */
export function lightsSize(lights: StartLights): 'large' | 'compact' {
  return lights.yellow ? 'compact' : 'large';
}
