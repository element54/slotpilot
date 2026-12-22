// Keys 1–8 simulate cars on the start/finish sensor: pressing a key is a
// car reaching it, releasing the key the car leaving it. Holding a key
// keeps the car there, e.g. to refuel. Alt with a digit does the same at
// the lane's refuel sensor or refuel zone (pressing is the entry,
// releasing the exit), on lanes that have one. Shift with a digit presses
// the chaos button of that lane, Shift with 0 one that belongs to no lane.
// The letter keys of the top row from Q (Q W E R T Z U I on a German
// keyboard, by their position) pass the lane's next timing point in turn.
// S (by its position) holds the simulator's start button long enough.
// The letter keys of the bottom row from Z (Y X C V B N M , on a German
// keyboard, by their position) press the lane's ready button.

import type { ClientMessage, Refuel } from './protocol';

/** A key as race control's page hands it over: the character, the key's
 * position and whether Alt or Shift are down or it repeats. */
export interface SimKey {
  key: string;
  code: string;
  altKey: boolean;
  shiftKey: boolean;
  repeat: boolean;
}

/** What a key of the simulator does: the message to send (`null`:
 * none), and whether its default is to be prevented. */
export interface SimKeyAction {
  message: ClientMessage | null;
  prevent: boolean;
}

export class SimKeys {
  /** Lanes whose key is held, counting from 0. */
  private held = new Set<number>();
  /** Lanes whose car is held at its refuel point, by the key code. */
  private refuelling = new Map<string, number>();

  /** The message for a key going down, if it is a lane key (`lanes` lanes)
   * and not a repeat of a key already held. */
  down(key: string, lanes: number): ClientMessage | null {
    const lane = laneOf(key, lanes);
    if (lane === null || this.held.has(lane)) return null;
    this.held.add(lane);
    return { type: 'sim_pass', lane };
  }

  /** The message for a key coming up, if its car is on the sensor. */
  up(key: string, lanes: number): ClientMessage | null {
    const lane = laneOf(key, lanes);
    if (lane === null || !this.held.delete(lane)) return null;
    return { type: 'sim_leave', lane };
  }

  /** The message for a key going down with Alt: the car of the lane
   * whose digit it is reaches its refuel point, if the lane has one of its
   * own (`refuel`, by lane) and the key is not held already. Reads the
   * key code, since Alt turns a digit into another character on some
   * layouts. */
  refuelDown(code: string, refuel: readonly Refuel[]): ClientMessage | null {
    const digit = /^(?:Digit|Numpad)([1-8])$/.exec(code)?.[1];
    const lane = digit === undefined ? null : laneOf(digit, refuel.length);
    if (lane === null || this.refuelling.has(code)) return null;
    if (refuel[lane] !== 'sensor' && refuel[lane] !== 'zone') return null;
    this.refuelling.set(code, lane);
    return { type: 'sim_refuel_enter', lane };
  }

  /** The message for a key coming up, if it holds a car at its refuel
   * point, with or without Alt still down. */
  refuelUp(code: string): ClientMessage | null {
    const lane = this.refuelling.get(code);
    if (lane === undefined) return null;
    this.refuelling.delete(code);
    return { type: 'sim_refuel_exit', lane };
  }

  /** What a key going down on race control's page does in the simulator,
   * with the track's refuel points (`refuel`, one per lane) and only if
   * the login may simulate (`simulate`). `null` when the key is not the
   * simulator's, so a shortcut may take it. Keys with Alt and the digits
   * of the lanes are always the simulator's; Shift with a digit and the
   * letters of the timing points, the start button and the ready buttons
   * only while it may simulate. */
  keyDown(key: SimKey, refuel: readonly Refuel[], simulate: boolean): SimKeyAction | null {
    const lanes = refuel.length;
    if (key.altKey) {
      const message = simulate ? this.refuelDown(key.code, refuel) : null;
      return { message, prevent: message !== null };
    }
    const once = (message: ClientMessage | null): SimKeyAction | null =>
      message === null ? null : { message: key.repeat ? null : message, prevent: false };
    const chaos = simulate ? once(chaosKey(key.code, key.shiftKey, lanes)) : null;
    if (chaos) return chaos;
    const sector = simulate && !key.shiftKey ? once(sectorKey(key.code, lanes)) : null;
    if (sector) return sector;
    const start = simulate && !key.shiftKey ? once(startButtonKey(key.code)) : null;
    if (start) return start;
    const ready = simulate && !key.shiftKey ? once(readyKey(key.code, lanes)) : null;
    if (ready) return ready;
    if (laneOf(key.key, lanes) === null) return null;
    return { message: simulate ? this.down(key.key, lanes) : null, prevent: false };
  }

  /** The message for a key coming up on race control's page: a car leaves
   * its refuel point or the sensor (`lanes` lanes), if the key held it. */
  keyUp(key: Pick<SimKey, 'key' | 'code'>, lanes: number): ClientMessage | null {
    return this.refuelUp(key.code) ?? this.up(key.key, lanes);
  }

  /** Every held car leaves, e.g. when the window loses focus and would
   * miss the key coming up. */
  releaseAll(): ClientMessage[] {
    const messages = [
      ...[...this.held].map((lane): ClientMessage => ({ type: 'sim_leave', lane })),
      ...[...this.refuelling.values()].map((lane): ClientMessage => ({
        type: 'sim_refuel_exit',
        lane,
      })),
    ];
    this.held.clear();
    this.refuelling.clear();
    return messages;
  }
}

function laneOf(key: string, lanes: number): number | null {
  const digit = Number(key);
  return Number.isInteger(digit) && digit >= 1 && digit <= lanes ? digit - 1 : null;
}

/** The key codes that pass a lane's next timing point, lane 1 first: the
 * top row of letters from Q, by position, whatever the layout. */
const SECTOR_KEYS = ['KeyQ', 'KeyW', 'KeyE', 'KeyR', 'KeyT', 'KeyY', 'KeyU', 'KeyI'];

/** The message for a key going down without modifiers: the next timing
 * point of the lane whose key it is (`lanes` lanes). */
export function sectorKey(code: string, lanes: number): ClientMessage | null {
  const lane = SECTOR_KEYS.indexOf(code);
  return lane < 0 || lane >= lanes ? null : { type: 'sim_sector', lane };
}

/** The message for a key going down with Shift: the chaos button of the
 * lane whose digit it is, or with 0 one without a lane. Reads the key
 * code, since Shift turns a digit into another character that differs
 * between keyboard layouts. */
export function chaosKey(code: string, shift: boolean, lanes: number): ClientMessage | null {
  const digit = /^(?:Digit|Numpad)([0-8])$/.exec(code)?.[1];
  if (!shift || digit === undefined) return null;
  if (digit === '0') return { type: 'sim_chaos' };
  const lane = laneOf(digit, lanes);
  return lane === null ? null : { type: 'sim_chaos', lane };
}

/** The message for a key going down without modifiers: S, by its
 * position, presses the simulator's first start button long enough. */
export function startButtonKey(code: string): ClientMessage | null {
  return code === 'KeyS' ? { type: 'sim_start_button', button: 0 } : null;
}

/** The key codes that press a lane's ready button, lane 1 first: the
 * bottom row of letters from Z, by position, whatever the layout. */
const READY_KEYS = ['KeyZ', 'KeyX', 'KeyC', 'KeyV', 'KeyB', 'KeyN', 'KeyM', 'Comma'];

/** The message for a key going down without modifiers: the ready button
 * of the lane whose key it is (`lanes` lanes). */
export function readyKey(code: string, lanes: number): ClientMessage | null {
  const lane = READY_KEYS.indexOf(code);
  return lane < 0 || lane >= lanes ? null : { type: 'sim_ready', lane };
}
