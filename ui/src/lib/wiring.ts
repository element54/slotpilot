// Testing a track profile's wiring: what each input and output of the
// controller is for, and what the levels the controller reports mean.

import type { Level, TrackFile } from './profiles'

/** The levels of a controller's inputs and outputs: `true` is high; input
 * or output `n` is entry `n - 1`. */
export interface IoLevels {
  inputs: boolean[]
  outputs: boolean[]
}

/** What a pin is for: a lane's sensor, chaos button or relay (`lane`
 * counting from 0), or a chaos button of no lane. */
export type PinUse =
  | { kind: 'sensor' | 'power'; lane: number }
  | { kind: 'chaos'; lane: number | null }

/** Whether a pin at `high` counts as active at the `active` level. */
export function isActive(high: boolean, active: Level): boolean {
  return high === (active === 'high')
}

/** What the levels mean for each lane: car on the sensor, chaos button
 * pressed, power on; `null` where the lane has no such pin or the
 * controller does not report it. */
export function laneStates(
  track: TrackFile,
  io: IoLevels,
): { sensor: boolean | null; chaos: boolean | null; power: boolean | null }[] {
  const input = (pin: { input: number; active: Level } | undefined) => {
    const level = pin ? io.inputs[pin.input - 1] : undefined
    return level === undefined || !pin ? null : isActive(level, pin.active)
  }
  return track.lanes.map((lane) => {
    const level = lane.power ? io.outputs[lane.power.output - 1] : undefined
    return {
      sensor: input(lane.sensor),
      chaos: input(lane.chaos_button),
      power: level === undefined || !lane.power ? null : isActive(level, lane.power.on),
    }
  })
}

/** What each input and output is for, by number. */
export function ioLabels(track: TrackFile): {
  inputs: Map<number, PinUse[]>
  outputs: Map<number, PinUse[]>
} {
  const inputs = new Map<number, PinUse[]>()
  const outputs = new Map<number, PinUse[]>()
  const add = (map: Map<number, PinUse[]>, number: number, use: PinUse) =>
    map.set(number, [...(map.get(number) ?? []), use])
  track.lanes.forEach((lane, index) => {
    if (lane.sensor) add(inputs, lane.sensor.input, { kind: 'sensor', lane: index })
    if (lane.chaos_button) add(inputs, lane.chaos_button.input, { kind: 'chaos', lane: index })
    if (lane.power) add(outputs, lane.power.output, { kind: 'power', lane: index })
  })
  for (const button of track.chaos_buttons ?? []) {
    add(inputs, button.input, { kind: 'chaos', lane: null })
  }
  return { inputs, outputs }
}

/** The numbers of the inputs whose level differs between `before` and
 * `after`; none without `before`. */
export function changedInputs(before: boolean[] | null, after: boolean[]): number[] {
  if (before === null) return []
  return after.flatMap((level, index) =>
    index < before.length && before[index] !== level ? [index + 1] : [],
  )
}
