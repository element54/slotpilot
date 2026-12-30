// Holds a start back for a moment once the metre laps are in: the Enter or
// tap meant for the last field must not begin the next heat, also when
// another device was faster and the form is gone already.

import type { RaceStatus } from './protocol';

/** How long, in milliseconds. */
export const START_HOLD_MS = 1_500;

export class StartHold {
  /** Whether a start waits now. */
  held = $state(false);
  #state: RaceStatus | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;

  /** The race is in `state` now; `null`: not known. */
  follow(state: RaceStatus | null): void {
    const before = this.#state;
    this.#state = state;
    if (before !== 'metre_laps' || state === before || state === null) return;
    this.held = true;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => (this.held = false), START_HOLD_MS);
  }

  stop(): void {
    clearTimeout(this.#timer);
    this.held = false;
  }
}
