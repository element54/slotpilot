// The warning of a lost connection on the chaos button and the phone view:
// a phone in a hand or a pocket must say that a press would do nothing.
//
// The page has lost its connection once `Connection` says so (a socket
// closed, or 6 s without a word from the service). The warning shows once
// that has lasted `WARN_AFTER_MS` without a break, so the gap of a new
// socket (after a login, or the reconnect after a short stall) raises none.
// While it shows and the warning is to be heard (armed, and on the phone
// view only while a run is under way), the alarm sounds at once and again
// every `ALARM_REPEAT_MS`; when the connection is back after it sounded, a
// short tone says so.

import type { Snapshot } from '../protocol';
import { isCountingDown } from '../startLights';
import { viewEntry, type ViewId } from './directory';

/** How long the page must be without a connection before it warns. */
export const WARN_AFTER_MS = 2_000;
/** How often the alarm sounds while the connection stays lost. */
export const ALARM_REPEAT_MS = 5_000;

/** How the phone vibrates with each alarm: three long pulses. */
export const ALARM_VIBRATION = [500, 200, 500, 200, 500];
/** How it vibrates when the connection is back. */
export const RESTORED_VIBRATION = 150;
/** How it vibrates when the chaos button is armed. */
export const ARMED_VIBRATION = 60;

/** What the page does for the alarm. */
export interface AlarmSignals {
  /** Shows the warning (`true`) or takes it away. */
  show(lost: boolean): void;
  /** Sounds the alarm and vibrates, once. */
  alarm(): void;
  /** Says that the connection is back, after the alarm sounded. */
  restored(): void;
}

/** What the alarm follows. */
export interface AlarmState {
  /** Whether the page warns of a lost connection at all (its design). */
  watching: boolean;
  connected: boolean;
  /** Whether the page may sound and vibrate: browsers allow it only after
   * a touch. */
  armed: boolean;
  /** Whether a lost connection is to be heard, not only seen. */
  audible: boolean;
}

/** Follows the connection with `update` and warns through `signals`. */
export class ConnectionAlarm {
  #signals: AlarmSignals;
  #state: AlarmState;
  /** Whether the warning shows. */
  #lost = false;
  /** Whether the alarm sounded since the warning began. */
  #sounded = false;
  #warnTimer: ReturnType<typeof setTimeout> | undefined;
  #repeatTimer: ReturnType<typeof setTimeout> | undefined;

  constructor(signals: AlarmSignals, state: AlarmState) {
    this.#signals = signals;
    this.#state = state;
    this.update(state);
  }

  update(state: AlarmState) {
    this.#state = state;
    if (!state.watching || state.connected) {
      clearTimeout(this.#warnTimer);
      this.#warnTimer = undefined;
      if (this.#lost) this.#end(state.watching);
      return;
    }
    if (!this.#lost) {
      // The gap counts from when it began, not from the latest update.
      this.#warnTimer ??= setTimeout(() => {
        this.#warnTimer = undefined;
        this.#lost = true;
        this.#signals.show(true);
        this.#sound();
      }, WARN_AFTER_MS);
      return;
    }
    if (this.#heard()) {
      if (this.#repeatTimer === undefined) this.#sound();
    } else {
      clearTimeout(this.#repeatTimer);
      this.#repeatTimer = undefined;
    }
  }

  /** Stops every timer, when the page goes. */
  stop() {
    clearTimeout(this.#warnTimer);
    clearTimeout(this.#repeatTimer);
    this.#warnTimer = this.#repeatTimer = undefined;
  }

  #heard(): boolean {
    return this.#state.armed && this.#state.audible;
  }

  /** Sounds now, if to be heard, and again after a while. */
  #sound() {
    this.#repeatTimer = undefined;
    if (!this.#lost || !this.#heard()) return;
    this.#signals.alarm();
    this.#sounded = true;
    this.#repeatTimer = setTimeout(() => this.#sound(), ALARM_REPEAT_MS);
  }

  /** Ends the warning: with the connection back (`back`), a tone says so
   * if the alarm sounded; else the page stopped watching, quietly. */
  #end(back: boolean) {
    clearTimeout(this.#repeatTimer);
    this.#repeatTimer = undefined;
    this.#lost = false;
    this.#signals.show(false);
    if (back && this.#sounded) this.#signals.restored();
    this.#sounded = false;
  }
}

/** Whether `view` warns of a lost connection (`lostConnection` in the
 * directory): the chaos button and the phone view, whose buttons call
 * chaos. */
export function warnsOfLostConnection(view: ViewId): boolean {
  return (viewEntry(view)?.lostConnection ?? 'none') !== 'none';
}

/** Whether a lost connection is to be heard on `view`, as the race stood
 * when last heard of (`race`; `null`: never). The chaos button is a device
 * of its own and always sounds (`always`); the phone view only while a run
 * is under way (`during_run`: running, paused, or the start lights counting
 * down), so that it does not nag between runs. */
export function alarmAudible(
  view: ViewId,
  race: Pick<Snapshot, 'state' | 'start_lights'> | null,
): boolean {
  const when = viewEntry(view)?.lostConnection ?? 'none';
  if (when === 'always') return true;
  if (when === 'none' || race === null) return false;
  return race.state === 'running' || race.state === 'paused' || isCountingDown(race.start_lights);
}
