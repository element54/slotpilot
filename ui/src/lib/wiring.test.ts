import { describe, expect, it } from 'vitest';
import type { TrackFile } from './profiles';
import {
  changedInputs,
  featureList,
  ioLabels,
  isActive,
  laneStates,
  lightStates,
  refuelStates,
  timingStates,
} from './wiring';

const track: TrackFile = {
  format: 'slotpilot.track',
  version: 1,
  name: 'Club',
  grid: 'past_line',
  controller: { kind: 'legacy_arduino_due', port: '/dev/ttyACM0' },
  lanes: [
    {
      color: '#3b82f6',
      min_lap_s: 1.5,
      sensor: { input: 1, active: 'low' },
      power: { output: 3, on: 'high' },
      chaos_button: { input: 5, active: 'low' },
    },
    { color: '#ef4444', min_lap_s: 1.5, sensor: { input: 2, active: 'high' } },
  ],
  chaos_buttons: [{ input: 7, active: 'low' }],
};

/** All inputs high (open), but those listed low. */
function inputs(count: number, low: number[] = []): boolean[] {
  return Array.from({ length: count }, (_, index) => !low.includes(index + 1));
}

describe('isActive', () => {
  it('follows the active level', () => {
    expect(isActive(false, 'low')).toBe(true);
    expect(isActive(true, 'low')).toBe(false);
    expect(isActive(true, 'high')).toBe(true);
  });
});

describe('laneStates', () => {
  it('reads sensor, chaos button and relay of each lane', () => {
    const io = { inputs: inputs(32, [1, 5]), outputs: [false, false, true, false] };
    expect(laneStates(track, io)).toEqual([
      { sensor: true, chaos: true, power: true },
      { sensor: true, chaos: null, power: null },
    ]);
  });

  it('knows nothing of pins the controller does not have', () => {
    const io = { inputs: inputs(1), outputs: [] };
    expect(laneStates(track, io)).toEqual([
      { sensor: false, chaos: null, power: null },
      { sensor: null, chaos: null, power: null },
    ]);
  });
});

describe('timing points and speed traps', () => {
  const timed: TrackFile = {
    ...track,
    lanes: [
      {
        ...track.lanes[0],
        timing_points: [{ sensor: { input: 10, active: 'low' } }, {}],
        speed_trap: {
          kind: 'sensors',
          entry: { input: 11, active: 'high' },
          exit: { input: 12, active: 'low' },
          distance_cm: 40,
        },
      },
      { ...track.lanes[1], speed_trap: { kind: 'sector', sector: 1, length_cm: 100 } },
    ],
  };

  it('name their inputs', () => {
    const labels = ioLabels(timed);
    expect(labels.inputs.get(10)).toEqual([{ kind: 'timing_point', lane: 0, point: 1 }]);
    expect(labels.inputs.get(11)).toEqual([{ kind: 'trap_entry', lane: 0 }]);
    expect(labels.inputs.get(12)).toEqual([{ kind: 'trap_exit', lane: 0 }]);
  });

  it('say which inputs are active', () => {
    const inputs = Array.from({ length: 16 }, () => true);
    inputs[9] = false;
    const states = timingStates(timed, { inputs, outputs: [] });
    expect(states[0]).toEqual([
      { kind: 'timing_point', point: 1, input: 10, active: true },
      { kind: 'trap_entry', point: null, input: 11, active: true },
      { kind: 'trap_exit', point: null, input: 12, active: false },
    ]);
    // A trap in a sector has no inputs of its own.
    expect(states[1]).toEqual([]);
  });
});

describe('ioLabels', () => {
  it('names what each input and output is for', () => {
    const labels = ioLabels(track);
    expect(labels.inputs.get(1)).toEqual([{ kind: 'sensor', lane: 0 }]);
    expect(labels.inputs.get(5)).toEqual([{ kind: 'chaos', lane: 0 }]);
    expect(labels.inputs.get(7)).toEqual([{ kind: 'chaos', lane: null }]);
    expect(labels.inputs.has(3)).toBe(false);
    expect(labels.outputs.get(3)).toEqual([{ kind: 'power', lane: 0 }]);
  });
});

const lit: TrackFile = {
  ...track,
  start_lights: {
    red: [
      { output: 1, on: 'high' },
      { output: 2, on: 'low' },
    ],
    yellow: { output: 4, on: 'high' },
  },
};

describe('start lights on the controller', () => {
  it('name their outputs', () => {
    const labels = ioLabels(lit);
    expect(labels.outputs.get(1)).toEqual([{ kind: 'light_red', light: 1, lane: null }]);
    expect(labels.outputs.get(2)).toEqual([{ kind: 'light_red', light: 2, lane: null }]);
    expect(labels.outputs.get(4)).toEqual([{ kind: 'light_yellow', light: null, lane: null }]);
  });

  it('say which lamps are on', () => {
    expect(lightStates(lit, { inputs: [], outputs: [true, true, false, false] })).toEqual([
      { kind: 'light_red', light: 1, output: 1, on: true },
      { kind: 'light_red', light: 2, output: 2, on: false },
      { kind: 'light_yellow', light: null, output: 4, on: false },
    ]);
    // Unknown where the controller does not report the output.
    expect(lightStates(lit, { inputs: [], outputs: [] })[0].on).toBeNull();
    expect(lightStates(track, { inputs: [], outputs: [] })).toEqual([]);
  });
});

describe('changedInputs', () => {
  it('lists the inputs whose level changed, counting from 1', () => {
    expect(changedInputs(inputs(8), inputs(8, [2, 6]))).toEqual([2, 6]);
    expect(changedInputs(inputs(8, [2]), inputs(8, [2]))).toEqual([]);
  });

  it('has nothing to compare at first', () => {
    expect(changedInputs(null, inputs(8, [2]))).toEqual([]);
  });
});

describe('refuel points', () => {
  const refuelling: TrackFile = {
    ...track,
    lanes: [
      { ...track.lanes[0], refuel: { kind: 'sensor', sensor: { input: 9, active: 'low' } } },
      {
        ...track.lanes[1],
        refuel: {
          kind: 'zone',
          entry: { input: 10, active: 'low' },
          exit: { input: 11, active: 'high' },
        },
      },
    ],
  };

  it('names the inputs of refuel sensors and zones', () => {
    const labels = ioLabels(refuelling);
    expect(labels.inputs.get(9)).toEqual([{ kind: 'refuel', lane: 0 }]);
    expect(labels.inputs.get(10)).toEqual([{ kind: 'refuel_entry', lane: 1 }]);
    expect(labels.inputs.get(11)).toEqual([{ kind: 'refuel_exit', lane: 1 }]);
  });

  it('reads the refuel inputs of each lane', () => {
    const io = { inputs: inputs(32, [9, 11]), outputs: [] };
    expect(refuelStates(refuelling, io)).toEqual([
      [{ kind: 'refuel', input: 9, active: true }],
      [
        { kind: 'refuel_entry', input: 10, active: false },
        { kind: 'refuel_exit', input: 11, active: false },
      ],
    ]);
    expect(refuelStates(track, io)).toEqual([[], []]);
    expect(refuelStates(refuelling, { inputs: [], outputs: [] })[0]).toEqual([
      { kind: 'refuel', input: 9, active: null },
    ]);
  });
});

describe('featureList', () => {
  it('lists what the controller can do, in a fixed order', () => {
    expect(
      featureList({
        lane_power: true,
        halts: false,
        start_lights: false,
        own_start_lights: false,
        sectors: true,
        speed_trap: true,
        refuel_points: false,
        chaos: true,
      }),
    ).toEqual(['lane_power', 'sectors', 'speed_trap', 'chaos']);
    expect(
      featureList({
        lane_power: false,
        halts: true,
        start_lights: false,
        own_start_lights: true,
        sectors: false,
        speed_trap: false,
        refuel_points: false,
        chaos: false,
      }),
    ).toEqual(['halts', 'own_start_lights']);
  });
});
