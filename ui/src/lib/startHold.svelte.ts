// Holds race control's buttons back for a moment where a start takes the
// place of something else: once the metre laps are in, as the Enter or tap
// meant for the last field must not begin the next heat, also when another
// device was faster and the form is gone already; once the positions were
// noted over a race view, for the same Enter; and once a result was left,
// as a second tap on that button would start what is set up next.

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
    const comes =
      before === 'metre_laps' ? state !== before : before === 'over' && state === 'setup';
    if (comes && state !== null) this.hold();
  }

  /** Holds a start back from now on for a moment. */
  hold(): void {
    this.held = true;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => (this.held = false), START_HOLD_MS);
  }

  stop(): void {
    clearTimeout(this.#timer);
    this.held = false;
  }
}
