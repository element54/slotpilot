// Holds race control's buttons back for a moment where a start takes the
// place of something else: once the metre laps are in, as the Enter or tap
// meant for the last field must not begin the next heat, also when another
// device was faster and the form is gone already; once the positions were
// noted over a race view or the list of drivers was closed there by key,
// for the same Enter; once a result was left, as a second tap on that button
// would start what is set up next; and once a heat or run was ended, thrown
// away or begun anew here, for the Enter that said so.

import type { ClientMessage, RaceStatus } from './protocol';

/** How long, in milliseconds. */
export const START_HOLD_MS = 1_500;

/** The commands that lead to a start in place of their own button. */
const LEADS_TO_START: readonly ClientMessage['type'][] = [
  'end_run',
  'discard_heat',
  'discard',
  'restart',
];

export class StartHold {
  /** Whether a start waits now. */
  held = $state(false);
  #state: RaceStatus | null = null;
  /** A command that leads to a start was given here in this state. */
  #leads = false;
  #timer: ReturnType<typeof setTimeout> | undefined;

  /** The race is in `state` now; `null`: not known. */
  follow(state: RaceStatus | null): void {
    const before = this.#state;
    this.#state = state;
    if (state === before) return;
    const led = this.#leads && (state === 'between_runs' || state === 'setup');
    this.#leads = false;
    const comes = led || before === 'metre_laps' || (before === 'over' && state === 'setup');
    if (comes && state !== null) this.hold();
  }

  /** Race control gave `command` here. */
  gave(command: ClientMessage['type']): void {
    if (LEADS_TO_START.includes(command)) this.#leads = true;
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
