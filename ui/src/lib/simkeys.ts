// Keys 1–8 simulate cars on the start/finish sensor: pressing a key is a
// car reaching it, releasing the key the car leaving it. Holding a key
// keeps the car there, e.g. to refuel. Shift with a digit presses the
// chaos button of that lane, Shift with 0 one that belongs to no lane.

import type { ClientMessage } from './protocol'

export class SimKeys {
  /** Lanes whose key is held, counting from 0. */
  private held = new Set<number>()

  /** The message for a key going down, if it is a lane key (`lanes` lanes)
   * and not a repeat of a key already held. */
  down(key: string, lanes: number): ClientMessage | null {
    const lane = laneOf(key, lanes)
    if (lane === null || this.held.has(lane)) return null
    this.held.add(lane)
    return { type: 'sim_pass', lane }
  }

  /** The message for a key coming up, if its car is on the sensor. */
  up(key: string, lanes: number): ClientMessage | null {
    const lane = laneOf(key, lanes)
    if (lane === null || !this.held.delete(lane)) return null
    return { type: 'sim_leave', lane }
  }

  /** Every held car leaves, e.g. when the window loses focus and would
   * miss the key coming up. */
  releaseAll(): ClientMessage[] {
    const messages = [...this.held].map((lane): ClientMessage => ({ type: 'sim_leave', lane }))
    this.held.clear()
    return messages
  }
}

function laneOf(key: string, lanes: number): number | null {
  const digit = Number(key)
  return Number.isInteger(digit) && digit >= 1 && digit <= lanes ? digit - 1 : null
}

/** The message for a key going down with Shift: the chaos button of the
 * lane whose digit it is, or with 0 one without a lane. Reads the key
 * code, since Shift turns a digit into another character that differs
 * between keyboard layouts. */
export function chaosKey(code: string, shift: boolean, lanes: number): ClientMessage | null {
  const digit = /^(?:Digit|Numpad)([0-8])$/.exec(code)?.[1]
  if (!shift || digit === undefined) return null
  if (digit === '0') return { type: 'sim_chaos' }
  const lane = laneOf(digit, lanes)
  return lane === null ? null : { type: 'sim_chaos', lane }
}
