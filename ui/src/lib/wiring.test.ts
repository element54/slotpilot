import { describe, expect, it } from 'vitest';
import { newDeviceForm, type DeviceForm, type TrackFile } from './profiles';
import {
  changedInputs,
  featureList,
  ioLabels,
  isActive,
  lampUseText,
  laneChaosButtons,
  laneReadyButtons,
  laneReadyStates,
  laneStates,
  lightStates,
  pinCells,
  pinHint,
  pinQueries,
  pinsQuery,
  pinText,
  refuelStates,
  startButtonStates,
  relaySharers,
  timingStates,
  type PinName,
} from './wiring';

const track: TrackFile = {
  format: 'slotpilot.track',
  version: 2,
  name: 'Club',
  grid: 'past_line',
  devices: [
    {
      id: 'due',
      name: 'Due',
      main: true,
      connection: { kind: 'cockpitxp_arduino_due', port: '/dev/ttyACM0' },
    },
  ],
  lanes: [
    {
      color: '#3b82f6',
      min_lap_s: 1.5,
      sensor: { device: 'due', input: 1, active: 'low' },
      power: { device: 'due', output: 3, on: 'high' },
    },
    { color: '#ef4444', min_lap_s: 1.5, sensor: { device: 'due', input: 2, active: 'high' } },
  ],
  buttons: [
    { device: 'due', input: 5, active: 'low', action: 'chaos', lane: 1 },
    { device: 'due', input: 7, active: 'low', action: 'chaos' },
    { device: 'due', input: 8, active: 'low', action: 'start' },
  ],
};

/** `track` with a second start button on another device. */
const twoStartButtons: TrackFile = {
  ...track,
  buttons: [
    ...(track.buttons ?? []),
    { device: 'relays', input: 2, active: 'high', action: 'start' },
  ],
};

/** `track` as files before `buttons` had its buttons. */
const olderTrack: TrackFile = {
  ...track,
  lanes: [
    { ...track.lanes[0], chaos_button: { device: 'due', input: 5, active: 'low' } },
    track.lanes[1],
  ],
  buttons: undefined,
  chaos_buttons: [{ device: 'due', input: 7, active: 'low' }],
  start_buttons: [{ device: 'due', input: 8, active: 'low' }],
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
    expect(laneStates(track, { due: io })).toEqual([
      { sensor: true, chaos: true, power: true },
      { sensor: true, chaos: null, power: null },
    ]);
    expect(laneStates(olderTrack, { due: io })).toEqual(laneStates(track, { due: io }));
  });

  it('tells a lane with several chaos buttons pressed while any is', () => {
    const two: TrackFile = {
      ...track,
      buttons: [
        ...(track.buttons ?? []),
        { device: 'due', input: 6, active: 'low', action: 'chaos', lane: 1 },
      ],
    };
    const levels = (low: number[]) => ({ due: { inputs: inputs(8, low), outputs: [] } });
    expect(laneStates(two, levels([6]))[0].chaos).toBe(true);
    expect(laneStates(two, levels([]))[0].chaos).toBe(false);
    expect(laneChaosButtons(two, 0).map((button) => button.input)).toEqual([5, 6]);
    expect(laneChaosButtons(two, 1)).toEqual([]);
  });

  it('knows nothing of pins the controller does not have', () => {
    const io = { inputs: inputs(1), outputs: [] };
    expect(laneStates(track, { due: io })).toEqual([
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
        timing_points: [{ sensor: { device: 'due', input: 10, active: 'low' } }, {}],
        speed_trap: {
          kind: 'sensors',
          entry: { device: 'due', input: 11, active: 'high' },
          exit: { device: 'due', input: 12, active: 'low' },
          distance_cm: 40,
        },
      },
      { ...track.lanes[1], speed_trap: { kind: 'sector', sector: 1, length_cm: 100 } },
    ],
  };

  it('name their inputs', () => {
    const labels = ioLabels(timed, 'due');
    expect(labels.inputs.get(10)).toEqual([{ kind: 'timing_point', lane: 0, point: 1 }]);
    expect(labels.inputs.get(11)).toEqual([{ kind: 'trap_entry', lane: 0 }]);
    expect(labels.inputs.get(12)).toEqual([{ kind: 'trap_exit', lane: 0 }]);
  });

  it('say which inputs are active', () => {
    const inputs = Array.from({ length: 16 }, () => true);
    inputs[9] = false;
    const states = timingStates(timed, { due: { inputs, outputs: [] } });
    expect(states[0]).toEqual([
      { kind: 'timing_point', point: 1, device: 'due', input: 10, active: true },
      { kind: 'trap_entry', point: null, device: 'due', input: 11, active: true },
      { kind: 'trap_exit', point: null, device: 'due', input: 12, active: false },
    ]);
    // A trap in a sector has no inputs of its own.
    expect(states[1]).toEqual([]);
  });
});

describe('ioLabels', () => {
  it('names what each input and output is for', () => {
    const labels = ioLabels(track, 'due');
    expect(labels.inputs.get(1)).toEqual([{ kind: 'sensor', lane: 0 }]);
    expect(labels.inputs.get(5)).toEqual([{ kind: 'chaos', lane: 0 }]);
    expect(labels.inputs.get(7)).toEqual([{ kind: 'chaos', lane: null }]);
    expect(labels.inputs.get(8)).toEqual([{ kind: 'start', button: 1, lane: null }]);
    expect(ioLabels(twoStartButtons, 'relays').inputs.get(2)).toEqual([
      { kind: 'start', button: 2, lane: null },
    ]);
    expect(labels.inputs.has(3)).toBe(false);
    expect(labels.outputs.get(3)).toEqual([{ kind: 'power', lane: 0 }]);
    expect(ioLabels(olderTrack, 'due')).toEqual(labels);
  });
});

describe('ready buttons', () => {
  const ready: TrackFile = {
    ...track,
    buttons: [
      ...(track.buttons ?? []),
      { device: 'due', input: 9, active: 'low', action: 'ready', lane: 2 },
      { device: 'due', input: 10, active: 'low', action: 'ready', lane: 2 },
    ],
  };
  const levels = (low: number[]) => ({ due: { inputs: inputs(16, low), outputs: [] } });

  it('belong to their lane', () => {
    expect(laneReadyButtons(ready, 1).map((button) => button.input)).toEqual([9, 10]);
    expect(laneReadyButtons(ready, 0)).toEqual([]);
    expect(ioLabels(ready, 'due').inputs.get(10)).toEqual([{ kind: 'ready', lane: 1 }]);
  });

  it('tell a lane pressed while any of its buttons is', () => {
    expect(laneReadyStates(ready, levels([10]))).toEqual([null, true]);
    expect(laneReadyStates(ready, levels([]))).toEqual([null, false]);
    expect(laneReadyStates(ready, {})).toEqual([null, null]);
  });
});

describe('relaySharers', () => {
  it('gives the other lanes on the relay of a lane', () => {
    const shared: TrackFile = {
      ...track,
      lanes: [
        track.lanes[0],
        { ...track.lanes[1], power: { device: 'due', output: 3, on: 'high' } },
        { ...track.lanes[1], power: { device: 'due', output: 4, on: 'high' } },
        { ...track.lanes[1], power: { device: 'due', output: 3, on: 'high' } },
        track.lanes[1],
      ],
    };
    expect(relaySharers(shared, 0)).toEqual([1, 3]);
    expect(relaySharers(shared, 3)).toEqual([0, 1]);
    expect(relaySharers(shared, 2)).toEqual([]);
    // Without a relay a lane shares none.
    expect(relaySharers(shared, 4)).toEqual([]);
    // The same number on another device is another relay.
    shared.lanes[1] = { ...shared.lanes[1], power: { device: 'relays', output: 3, on: 'high' } };
    expect(relaySharers(shared, 0)).toEqual([3]);
  });
});

const lit: TrackFile = {
  ...track,
  devices: [
    {
      ...track.devices[0],
      start_lights: [
        {
          kind: 'outputs',
          red: [
            { output: 1, on: 'high' },
            { output: 2, on: 'low' },
          ],
          yellow: { output: 4, on: 'high' },
        },
      ],
    },
  ],
};

describe('start lights on the controller', () => {
  it('name their outputs', () => {
    const labels = ioLabels(lit, 'due');
    expect(labels.outputs.get(1)).toEqual([{ kind: 'light_red', light: 1, lamp: 1, lane: null }]);
    expect(labels.outputs.get(2)).toEqual([{ kind: 'light_red', light: 1, lamp: 2, lane: null }]);
    expect(labels.outputs.get(4)).toEqual([
      { kind: 'light_yellow', light: 1, lamp: null, lane: null },
    ]);
  });

  it('say which lamps are on', () => {
    expect(lightStates(lit, 'due', { inputs: [], outputs: [true, true, false, false] })).toEqual([
      { kind: 'light_red', light: 1, lamp: 1, output: 1, on: true },
      { kind: 'light_red', light: 1, lamp: 2, output: 2, on: false },
      { kind: 'light_yellow', light: 1, lamp: null, output: 4, on: false },
    ]);
    // Unknown where the controller does not report the output.
    expect(lightStates(lit, 'due', { inputs: [], outputs: [] })[0].on).toBeNull();
    expect(lightStates(track, 'due', { inputs: [], outputs: [] })).toEqual([]);
  });
});

describe('start lights of other types on the controller', () => {
  const typed: TrackFile = {
    ...track,
    devices: [
      {
        ...track.devices[0],
        start_lights: [
          {
            kind: 'outputs',
            type: 'drag_tree',
            ambers: [
              { output: 1, on: 'high' },
              { output: 2, on: 'high' },
              { output: 3, on: 'high' },
            ],
            green: { output: 4, on: 'high' },
            red: [{ output: 5, on: 'high' }],
          },
          {
            kind: 'outputs',
            type: 'traffic_light',
            red: [{ output: 6, on: 'high' }],
            yellow: { output: 7, on: 'high' },
            green: { output: 8, on: 'high' },
          },
        ],
      },
    ],
  };

  it('list the ambers of a drag tree and its one red, in the order of their lamps', () => {
    expect(
      lightStates(typed, 'due', { inputs: [], outputs: [true, false, false, false, false] }).slice(
        0,
        5,
      ),
    ).toEqual([
      { kind: 'light_amber', light: 1, lamp: 1, output: 1, on: true },
      { kind: 'light_amber', light: 1, lamp: 2, output: 2, on: false },
      { kind: 'light_amber', light: 1, lamp: 3, output: 3, on: false },
      { kind: 'light_green', light: 1, lamp: null, output: 4, on: false },
      { kind: 'light_red', light: 1, lamp: null, output: 5, on: false },
    ]);
    expect(ioLabels(typed, 'due').outputs.get(2)).toEqual([
      { kind: 'light_amber', light: 1, lamp: 2, lane: null },
    ]);
  });

  it('list a traffic light red, yellow, green', () => {
    expect(
      lightStates(typed, 'due', { inputs: [], outputs: [] })
        .slice(5)
        .map(({ kind, lamp }) => [kind, lamp]),
    ).toEqual([
      ['light_red', null],
      ['light_yellow', null],
      ['light_green', null],
    ]);
  });

  it('name a lamp by its number only where the light has several of its colour', () => {
    expect(lampUseText({ kind: 'light_red', light: 1, lamp: 3 })).toEqual({
      key: 'profiles.occupancy.light_red',
      params: { light: 1, lamp: 3 },
    });
    expect(lampUseText({ kind: 'light_red', light: 2, lamp: null })).toEqual({
      key: 'profiles.occupancy.light_red_only',
      params: { light: 2 },
    });
    expect(lampUseText({ kind: 'light_amber', light: 1, lamp: 2 })).toEqual({
      key: 'profiles.occupancy.light_amber',
      params: { light: 1, lamp: 2 },
    });
    expect(lampUseText({ kind: 'light_green', light: 1, lamp: null })).toEqual({
      key: 'profiles.occupancy.light_green',
      params: { light: 1 },
    });
  });
});

describe('start lights on other devices', () => {
  const other: TrackFile = {
    ...lit,
    devices: [
      { ...lit.devices[0], main: false },
      {
        id: 'lights',
        name: 'Lights',
        main: true,
        connection: { kind: 'osrp_serial', port: 'COM4' },
        start_lights: [{ kind: 'outputs', green: { output: 1, on: 'high' } }],
      },
    ],
  };

  it('are labelled on their own device, numbered over all devices', () => {
    expect(ioLabels(other, 'lights').outputs.get(1)).toEqual([
      { kind: 'light_green', light: 2, lamp: null, lane: null },
    ]);
    expect(ioLabels(other, 'due').outputs.get(1)).toEqual([
      { kind: 'light_red', light: 1, lamp: 1, lane: null },
    ]);
  });

  it('show only the lamps of the device whose levels are given', () => {
    expect(lightStates(other, 'lights', { inputs: [], outputs: [true] })).toEqual([
      { kind: 'light_green', light: 2, lamp: null, output: 1, on: true },
    ]);
  });
});

describe('the start light plugged into a Bepfe-Impulselektronik', () => {
  it('has no outputs and counts among the start lights', () => {
    const beside: TrackFile = {
      ...track,
      devices: [
        {
          id: 'box',
          name: 'Box',
          connection: { kind: 'bepfe', port: 'COM3', start_light: 'five_reds' },
        },
        {
          ...track.devices[0],
          start_lights: [{ kind: 'outputs', green: { output: 1, on: 'high' } }],
        },
      ],
    };
    const io = { inputs: [], outputs: [true] };
    expect(lightStates(beside, 'box', io)).toEqual([]);
    expect(lightStates(beside, 'due', io)).toMatchObject([{ kind: 'light_green', light: 2 }]);
  });
});

describe('pins on several devices', () => {
  const split: TrackFile = {
    ...track,
    devices: [
      ...track.devices,
      { id: 'relays', name: 'Relays', connection: { kind: 'osrp_tcp', uid: 'F00D' } },
    ],
    lanes: [
      { ...track.lanes[0], power: { device: 'relays', output: 3, on: 'high' } },
      track.lanes[1],
    ],
  };

  it('are labelled only on their device', () => {
    expect(ioLabels(split, 'due').outputs.has(3)).toBe(false);
    expect(ioLabels(split, 'relays').outputs.get(3)).toEqual([{ kind: 'power', lane: 0 }]);
    expect(ioLabels(split, 'relays').inputs.size).toBe(0);
  });

  it('are unknown in the levels of another device', () => {
    const io = { inputs: inputs(32, [1]), outputs: [true, true, true] };
    expect(laneStates(split, { due: io })[0]).toEqual({ sensor: true, chaos: false, power: null });
    expect(laneStates(split, { relays: io })[0]).toEqual({
      sensor: null,
      chaos: null,
      power: true,
    });
  });

  it('are read from the levels of their own device', () => {
    const due = { inputs: inputs(32, [1]), outputs: [false, false, false] };
    const relays = { inputs: [], outputs: [false, false, true] };
    expect(laneStates(split, { due, relays })[0]).toEqual({
      sensor: true,
      chaos: false,
      power: true,
    });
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
      {
        ...track.lanes[0],
        refuel: { kind: 'sensor', sensor: { device: 'due', input: 9, active: 'low' } },
      },
      {
        ...track.lanes[1],
        refuel: {
          kind: 'zone',
          entry: { device: 'due', input: 10, active: 'low' },
          exit: { device: 'due', input: 11, active: 'high' },
        },
      },
    ],
  };

  it('names the inputs of refuel sensors and zones', () => {
    const labels = ioLabels(refuelling, 'due');
    expect(labels.inputs.get(9)).toEqual([{ kind: 'refuel', lane: 0 }]);
    expect(labels.inputs.get(10)).toEqual([{ kind: 'refuel_entry', lane: 1 }]);
    expect(labels.inputs.get(11)).toEqual([{ kind: 'refuel_exit', lane: 1 }]);
  });

  it('reads the refuel inputs of each lane', () => {
    const io = { inputs: inputs(32, [9, 11]), outputs: [] };
    expect(refuelStates(refuelling, { due: io })).toEqual([
      [{ kind: 'refuel', device: 'due', input: 9, active: true }],
      [
        { kind: 'refuel_entry', device: 'due', input: 10, active: false },
        { kind: 'refuel_exit', device: 'due', input: 11, active: false },
      ],
    ]);
    expect(refuelStates(track, { due: io })).toEqual([[], []]);
    expect(refuelStates(refuelling, { due: { inputs: [], outputs: [] } })[0]).toEqual([
      { kind: 'refuel', device: 'due', input: 9, active: null },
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

describe('named pins', () => {
  const pins: PinName[] = [
    { number: 4, label: 'DI1', input: true, output: false },
    { number: 5, label: 'DI2', input: true, output: false },
    { number: 49, label: 'RELAY1', input: false, output: true },
  ];

  it('shows every number when the controller names no pins', () => {
    expect(pinCells([true, false], [], 'input')).toEqual([
      { number: 1, high: true, label: null },
      { number: 2, high: false, label: null },
    ]);
  });

  it('shows only the pins the controller offers, with their names', () => {
    const inputs = Array.from({ length: 49 }, (_, index) => index === 3);
    expect(pinCells(inputs, pins, 'input')).toEqual([
      { number: 4, high: true, label: 'DI1' },
      { number: 5, high: false, label: 'DI2' },
    ]);
    expect(pinCells([], pins, 'output')).toEqual([{ number: 49, high: false, label: 'RELAY1' }]);
  });

  it('names a pin by its number', () => {
    expect(pinText(pins, 49, 'output')).toBe('49 (RELAY1)');
    expect(pinText(pins, 4, 'input')).toBe('4 (DI1)');
    expect(pinText(pins, 7, 'input')).toBe('7');
    expect(pinText([], 4, 'input')).toBe('4');
  });

  it('names an input and the output of the same number apart', () => {
    const due: PinName[] = [
      { number: 1, label: 'D3', output_label: 'D25', input: true, output: true },
      { number: 2, label: 'D9', input: true, output: false },
    ];
    expect(pinCells([true, false], due, 'input').map((cell) => cell.label)).toEqual(['D3', 'D9']);
    expect(pinCells([true], due, 'output')).toEqual([{ number: 1, high: true, label: 'D25' }]);
    expect(pinText(due, 1, 'input')).toBe('1 (D3)');
    expect(pinText(due, 1, 'output')).toBe('1 (D25)');
  });

  it('shows the numbered pins of a Cockpit-XP controller without names', () => {
    const cockpitXp: PinName[] = [
      { number: 1, label: '', input: true, output: true },
      { number: 2, label: '', input: true, output: false },
    ];
    expect(pinCells([false, true, true], cockpitXp, 'input')).toEqual([
      { number: 1, high: false, label: null },
      { number: 2, high: true, label: null },
    ]);
    expect(pinCells([true], cockpitXp, 'output')).toEqual([{ number: 1, high: true, label: null }]);
    expect(pinText(cockpitXp, 2, 'input')).toBe('2');
  });
});

describe('pins in the track profile editor', () => {
  const pins: PinName[] = [
    { number: 4, label: 'DI1', input: true, output: false },
    { number: 49, label: 'RELAY1', input: false, output: true },
  ];

  const form = (kind: DeviceForm['kind'], fields: Partial<DeviceForm> = {}): DeviceForm => ({
    ...newDeviceForm('dev', 'Device', kind),
    main: true,
    ...fields,
  });

  it('asks for a device by its uid, else for the device the track used last', () => {
    expect(pinsQuery(form('osrp_tcp', { uid: ' F00D ' }), 'club')).toEqual({ device: 'F00D' });
    expect(pinsQuery(form('osrp_tcp', { tcpBy: 'address', uid: 'F00D' }), 'club')).toEqual({
      track: 'club',
    });
    expect(pinsQuery(form('osrp_serial'), 'club')).toEqual({ track: 'club' });
    expect(pinsQuery(form('osrp_serial'), null)).toBeNull();
    expect(pinsQuery(form('osrp_ble', { tcpBy: 'address', uid: 'f00d' }), 'club')).toEqual({
      device: 'f00d',
    });
    expect(pinsQuery(form('osrp_ble'), 'club')).toEqual({ track: 'club' });
    expect(pinsQuery(form('simulator'), 'club')).toBeNull();
  });

  it('asks for a serial OSRP device by its port, also in a profile not saved yet', () => {
    const relays = form('osrp_serial', { port: ' /dev/ttyACM0 ' });
    expect(pinsQuery(relays, null)).toEqual({ port: '/dev/ttyACM0' });
    // The saved track stands in for a port nothing was seen on yet.
    for (const main of [true, false]) {
      expect(pinsQuery({ ...relays, main }, 'club')).toEqual({
        port: '/dev/ttyACM0',
        track: 'club',
        device: 'dev',
      });
    }
  });

  it('asks for a Cockpit-XP controller by its port or box number, else by the track', () => {
    expect(pinsQuery(form('cockpitxp_arduino_due', { port: ' COM3 ' }), null)).toEqual({
      device: 'cockpitxp-due:COM3',
    });
    expect(pinsQuery(form('cockpitxp_arduino_due'), 'club')).toEqual({ track: 'club' });
    expect(pinsQuery(form('cockpitxp_usb_box', { boxNumber: 2 }), 'club')).toEqual({
      device: 'cockpitxp-usb-box:2',
    });
    expect(pinsQuery(form('cockpitxp_usb_box'), 'club')).toEqual({ track: 'club' });
    expect(pinsQuery(form('cockpitxp_usb_box', { boxNumber: 0 }), null)).toBeNull();
  });

  it('asks for the pins of each device, by the saved track for the main device only', () => {
    const devices = [
      { ...newDeviceForm('due', 'Due', 'cockpitxp_arduino_due'), main: true },
      { ...newDeviceForm('relays', 'Relays', 'osrp_tcp'), uid: 'F00D' },
      newDeviceForm('lights', 'Lights', 'osrp_serial'),
      { ...newDeviceForm('chaos', 'Chaos', 'osrp_serial'), port: 'COM3' },
      newDeviceForm('sim', 'Simulator', 'simulator'),
    ];
    expect(pinQueries({ devices }, 'club')).toEqual({
      due: { track: 'club' },
      relays: { device: 'F00D' },
      chaos: { port: 'COM3', track: 'club', device: 'chaos' },
    });
    expect(pinQueries({ devices }, null)).toEqual({
      relays: { device: 'F00D' },
      chaos: { port: 'COM3' },
    });
  });

  it('names the pin typed, or says the device has no such pin', () => {
    expect(pinHint('osrp_serial', pins, 4, 'input')).toEqual({ label: 'DI1' });
    expect(pinHint('osrp_serial', pins, 49, 'input')).toEqual({ missing: true });
    expect(pinHint('osrp_serial', pins, 7, 'output')).toEqual({ missing: true });
    expect(pinHint('osrp_serial', pins, null, 'input')).toBeNull();
    expect(pinHint('osrp_serial', [], 4, 'input')).toBeNull();
    expect(pinHint('osrp_serial', pins, NaN, 'input')).toEqual({ missing: true });
    expect(pinHint('osrp_serial', [], NaN, 'input')).toEqual({ missing: true });
  });

  it('says nothing beside a Cockpit-XP pin the device has, only of one it lacks', () => {
    const cockpitXp: PinName[] = [
      { number: 1, label: '', input: true, output: true },
      { number: 2, label: '', input: true, output: false },
    ];
    expect(pinHint('cockpitxp_usb_box', cockpitXp, 1, 'output')).toBeNull();
    expect(pinHint('cockpitxp_usb_box', cockpitXp, 2, 'output')).toEqual({ missing: true });
    expect(pinHint('cockpitxp_usb_box', cockpitXp, 3, 'input')).toEqual({ missing: true });
  });

  it('names the pins of a Cockpit-XP Arduino Due by direction, as far as known', () => {
    const kind = 'cockpitxp_arduino_due';
    const due: PinName[] = [
      { number: 3, label: 'D8', output_label: 'D27', input: true, output: true },
    ];
    expect(pinHint(kind, due, 3, 'input')).toEqual({ label: 'D8' });
    expect(pinHint(kind, due, 3, 'output')).toEqual({ label: 'D27' });
    expect(pinHint(kind, due, 4, 'input')).toEqual({ missing: true });
    // Never connected: what every variant shares.
    expect(pinHint(kind, [], 3, 'input')).toEqual({ label: 'D8' });
    expect(pinHint(kind, [], 3, 'output')).toBeNull();
    expect(pinHint(kind, [], 40, 'input')).toBeNull();
  });
});

describe('startButtonStates', () => {
  it('tells each start button pressed by its level, unknown without its device', () => {
    const levels = { due: { inputs: inputs(8, [8]), outputs: [] } };
    expect(startButtonStates(twoStartButtons, levels)).toEqual([
      { button: 1, device: 'due', input: 8, pressed: true },
      { button: 2, device: 'relays', input: 2, pressed: null },
    ]);
    expect(startButtonStates({ ...track, buttons: undefined }, levels)).toEqual([]);
    expect(startButtonStates(olderTrack, levels)).toEqual([
      { button: 1, device: 'due', input: 8, pressed: true },
    ]);
  });
});
