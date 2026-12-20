import { describe, expect, it } from 'vitest';
import trackSchema from '../../../schemas/slotpilot.track.v2.schema.json';
import fullExample from '../../../schemas/examples/track.v2.full.json';
import minimalExample from '../../../schemas/examples/track.v2.minimal.json';
import {
  MAX_BOUNCE,
  MAX_DEVICES,
  MAX_INPUT,
  MAX_LANES,
  MAX_OUTPUT,
  MAX_START_LIGHTS,
  addChaosButton,
  addLane,
  addStartLight,
  addTimingPoint,
  chooseMeeting,
  chooseRaceClock,
  chooseRaceFormat,
  raceFormat,
  defaultDevice,
  hasClock,
  knocksOut,
  laneRows,
  mainDevice,
  newDeviceForm,
  RACE_TABS,
  fuelTireRows,
  styleShown,
  RED_LIGHTS,
  SIMULATOR_LANES,
  newRaceForm,
  newTrackForm,
  pausesCostLaps,
  PURSUIT_MAX_GAP_S,
  pursuitAllowed,
  raceFormFrom,
  raceFileFrom,
  raceProblems,
  rainTiresShown,
  remindersFromText,
  remindersText,
  removeChaosButton,
  removeLane,
  removeStartLight,
  removeTimingPoint,
  startModeChoices,
  trackFileFrom,
  trackFormFrom,
  trackLights,
  blocking,
  trackProblems,
  tidyReminders,
  trackTabs,
  type DeviceFile,
  type RaceFile,
  type RaceForm,
  type TrackFile,
  type TrackForm,
} from './profiles';
import { OSRP_TCP_PORT } from './osrp';

const simulator: DeviceFile = {
  id: 'sim',
  name: 'Simulator',
  main: true,
  connection: { kind: 'simulator' },
};

const trackFile: TrackFile = {
  format: 'slotpilot.track',
  version: 2,
  name: 'Home track',
  grid: 'past_line',
  devices: [simulator],
  lanes: [
    { name: 'Left', color: '#3b82f6', min_lap_s: 1.5 },
    { color: '#ef4444', min_lap_s: 2 },
  ],
};

const raceFile: RaceFile = {
  format: 'slotpilot.race',
  version: 1,
  name: '5 minutes',
  mode: { kind: 'time', duration_s: 300 },
  finish: 'after_leader',
  pause: { running_lap: 'restart', race_clock: 'stops' },
  practice: { ranking: 'laps', time_limit_s: 600 },
  qualifying: { length: { kind: 'laps', laps: 5 }, format: 'one_at_a_time', lane: 2 },
};

describe('track profiles', () => {
  it('survive the form unchanged', () => {
    const form = trackFormFrom(trackFile);
    expect(form.lanes[1].name).toBe('');
    expect(form.lanes[0].minLapS).toBe(1.5);
    expect(trackFileFrom(form)).toEqual(trackFile);
  });

  it('read and write both example files of format 2', () => {
    expect(trackFileFrom(trackFormFrom(minimalExample as TrackFile))).toEqual(minimalExample);
    // The form leaves out what is as by default: the usual TCP port of
    // the relay board.
    const full = structuredClone(fullExample) as TrackFile;
    const relays = full.devices[1].connection;
    if (relays.kind !== 'osrp_tcp' || !('host' in relays)) throw new Error('relays by address');
    delete relays.port;
    expect(trackFileFrom(trackFormFrom(fullExample as TrackFile))).toEqual(full);
    // The relay board switches lane power, so it must pause the run when
    // it fails, and inputs that time laps go on the main device.
    const fullForm = trackFormFrom(fullExample as TrackFile);
    fullForm.devices[1].onFailure = 'pause';
    fullForm.lanes[1].trapEntry = { device: 'due', number: 12, level: 'low' };
    fullForm.lanes[1].trapExit = { device: 'due', number: 13, level: 'low' };
    expect(blocking(trackProblems(fullForm))).toEqual([]);
    expect(trackProblems(trackFormFrom(minimalExample as TrackFile))).toEqual([]);
  });

  it('trim names and leave blank lane names out', () => {
    const form = trackFormFrom(trackFile);
    form.name = '  Club  ';
    form.lanes[0].name = '   ';
    form.devices[0].name = ' Simulator ';
    const file = trackFileFrom(form);
    expect(file.name).toBe('Club');
    expect(file.lanes[0]).toEqual({ color: '#3b82f6', min_lap_s: 1.5 });
    expect(file.devices[0].name).toBe('Simulator');
  });

  it('round times to milliseconds', () => {
    const form = trackFormFrom(trackFile);
    form.lanes[0].minLapS = 1.23456;
    expect(trackFileFrom(form).lanes[0].min_lap_s).toBe(1.235);
  });

  it('keep a lane length in whole centimetres, or none', () => {
    const file: TrackFile = {
      ...trackFile,
      lanes: [{ ...trackFile.lanes[0], length_cm: 1235 }, trackFile.lanes[1]],
    };
    const form = trackFormFrom(file);
    expect(form.lanes[0].lengthCm).toBe(1235);
    expect(form.lanes[1].lengthCm).toBeNull();
    expect(trackFileFrom(form)).toEqual(file);
    expect(trackProblems(form)).toEqual([]);

    for (const length of [0, -3, 12.5]) {
      form.lanes[1].lengthCm = length;
      expect(trackProblems(form)).toEqual([
        { key: 'profiles.problem.length', params: { number: 2 } },
      ]);
    }
  });

  it('keep whether the simulator halts every car at once', () => {
    const file: TrackFile = {
      ...trackFile,
      devices: [{ ...simulator, connection: { kind: 'simulator', halts: true } }],
    };
    const form = trackFormFrom(file);
    expect(form.devices[0].simHalts).toBe(true);
    expect(trackFileFrom(form)).toEqual(file);
    form.devices[0].simHalts = false;
    expect(trackFileFrom(form).devices[0].connection).toEqual({ kind: 'simulator' });
    expect(newTrackForm().devices[0].simHalts).toBe(false);
    form.devices[0].simOwnLights = true;
    expect(trackFileFrom(form).devices[0].connection).toEqual({
      kind: 'simulator',
      own_start_lights: true,
    });
    expect(trackFormFrom(trackFileFrom(form)).devices[0].simOwnLights).toBe(true);
  });

  it('start new lanes without a length but copy the last one', () => {
    let form = newTrackForm();
    expect(form.lanes[0].lengthCm).toBeNull();
    form.lanes[1].lengthCm = 980;
    form = addLane(form);
    expect(form.lanes[2].lengthCm).toBe(980);
  });

  it('start with two lanes in different colours and the simulator as main device', () => {
    const form = newTrackForm();
    expect(form.lanes).toHaveLength(2);
    expect(form.lanes[0].color).not.toBe(form.lanes[1].color);
    expect(form.devices).toEqual([
      { ...newDeviceForm('simulator', 'Simulator', 'simulator'), main: true },
    ]);
    expect(form.lanes[0].sensor.device).toBe('simulator');
    expect(trackProblems(form)).toEqual([{ key: 'profiles.problem.name' }]);
  });

  it('have 1 to 16 lanes', () => {
    let form = newTrackForm();
    for (let i = 0; i < MAX_LANES + 2; i++) form = addLane(form);
    expect(form.lanes).toHaveLength(MAX_LANES);
    expect(MAX_LANES).toBe(16);
    expect(new Set(form.lanes.map((l) => l.color)).size).toBe(MAX_LANES);
    for (let i = 0; i < MAX_LANES + 2; i++) form = removeLane(form, 0);
    expect(form.lanes).toHaveLength(1);
  });

  it('keep the first eight lane colours', () => {
    let form = newTrackForm();
    for (let i = 0; i < 6; i++) form = addLane(form);
    expect(form.lanes.map((lane) => lane.color)).toEqual([
      '#3b82f6',
      '#ef4444',
      '#22c55e',
      '#eab308',
      '#a855f7',
      '#f97316',
      '#06b6d4',
      '#ec4899',
    ]);
  });

  it('run at most as many lanes with the simulator as main device as it has', () => {
    let form = { ...newTrackForm(), name: 'Big' };
    for (let i = 0; i < SIMULATOR_LANES - 2; i++) form = addLane(form);
    expect(trackProblems(form)).toEqual([]);
    form = addLane(form);
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.problem.simulator_lanes', params: { max: SIMULATOR_LANES } },
    ]);
    // A simulator beside a real main device does not limit the lanes.
    form.devices[0].main = false;
    form.devices.push({ ...newDeviceForm('box', 'Box', 'legacy_usb_box'), main: true });
    expect(trackProblems(form)).not.toContainEqual({
      key: 'profiles.problem.simulator_lanes',
      params: { max: SIMULATOR_LANES },
    });
  });

  it('report every problem with the lane number', () => {
    const form = trackFormFrom(trackFile);
    form.name = ' ';
    form.lanes[0].color = 'blue';
    form.lanes[1].minLapS = 0;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.problem.name' },
      { key: 'profiles.problem.color', params: { number: 1 } },
      { key: 'profiles.problem.min_lap', params: { number: 2 } },
    ]);
    form.lanes[1].minLapS = null;
    form.lanes[0].color = '#ABCDEF';
    form.name = 'x';
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.problem.min_lap', params: { number: 2 } },
    ]);
    form.lanes[1].minLapS = 0.0004;
    expect(trackProblems(form)).toHaveLength(1);
    form.lanes[1].minLapS = 0.001;
    expect(trackProblems(form)).toEqual([]);
  });
});

const due: DeviceFile = {
  id: 'due',
  name: 'Due',
  main: true,
  connection: { kind: 'legacy_arduino_due', port: '/dev/ttyACM0' },
};

const wiredFile: TrackFile = {
  ...trackFile,
  devices: [due],
  lanes: [
    {
      ...trackFile.lanes[0],
      sensor: { device: 'due', input: 1, active: 'low' },
      power: { device: 'due', output: 1, on: 'high' },
      chaos_button: { device: 'due', input: 3, active: 'low' },
    },
    { ...trackFile.lanes[1], sensor: { device: 'due', input: 2, active: 'high' } },
  ],
  chaos_buttons: [
    { device: 'due', input: 7, active: 'low' },
    { device: 'due', input: 8, active: 'high', kind: 'switch' },
  ],
};

/** The wired track with its only device on another connection. */
const on = (connection: DeviceFile['connection']): TrackFile => ({
  ...wiredFile,
  devices: [{ ...due, connection }],
});

describe('track devices', () => {
  const relays: DeviceFile = {
    id: 'relays',
    name: 'Relays',
    connection: { kind: 'osrp_serial', port: 'COM5' },
  };
  const twoDevices: TrackFile = {
    ...wiredFile,
    devices: [due, relays],
    lanes: [
      {
        ...wiredFile.lanes[0],
        power: { device: 'relays', output: 1, on: 'high' },
        chaos_button: { device: 'relays', input: 3, active: 'low' },
      },
      { ...wiredFile.lanes[1], power: { device: 'relays', output: 2, on: 'high' } },
    ],
  };

  it('survive the form unchanged, writing main and on_failure only where set', () => {
    const form = trackFormFrom(twoDevices);
    expect(form.devices.map((d) => [d.id, d.main, d.onFailure])).toEqual([
      ['due', true, 'pause'],
      ['relays', false, 'pause'],
    ]);
    expect(form.lanes[0].power.device).toBe('relays');
    expect(trackFileFrom(form)).toEqual(twoDevices);
    expect(trackProblems(form)).toEqual([]);
    form.devices[1].onFailure = 'warn';
    expect(trackFileFrom(form).devices[1].on_failure).toBe('warn');
  });

  it('put pins not wired on the main device, else the first', () => {
    const form = trackFormFrom({ ...twoDevices, devices: [relays, due] });
    expect(defaultDevice(form)).toBe('due');
    expect(form.lanes[1].chaos).toEqual({
      device: 'due',
      number: null,
      level: 'low',
      switch: false,
    });
    expect(addChaosButton(form).chaosButtons[2].device).toBe('due');
    expect(addTimingPoint(form, 0).lanes[0].timingPoints[0].device).toBe('due');
    expect(addLane(form).lanes[2].sensor.device).toBe('due');
    form.devices[1].main = false;
    expect(defaultDevice(form)).toBe('relays');
    expect(mainDevice(form)).toBeUndefined();
  });

  it('allow the same pin number on different devices, but each pin of a device once', () => {
    const form = trackFormFrom(twoDevices);
    form.lanes[1].power.device = 'due';
    form.lanes[1].power.number = 1;
    // Output 1 on the Due and on the relay board.
    expect(trackProblems(form)).toEqual([]);
    form.lanes[1].power.device = 'relays';
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.occupancy.problem.output_twice', params: { device: 'Relays', output: 1 } },
    ]);
  });

  it('check each pin against the range of its device', () => {
    const form = trackFormFrom(twoDevices);
    // The relay board speaks OSRP: up to 128; the Due has outputs up to 16.
    form.lanes[0].power.number = 100;
    expect(trackProblems(form)).toEqual([]);
    form.lanes[0].power.device = 'due';
    expect(blocking(trackProblems(form))).toEqual([
      {
        key: 'profiles.devices.problem.lane_output',
        params: { number: 1, device: 'Due', max: 16 },
      },
    ]);
  });

  it('need every pin to name a device of the track, reported once per device', () => {
    const form = trackFormFrom(twoDevices);
    form.lanes[0].power.device = 'gone';
    form.lanes[1].power.device = 'gone';
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.pin_device', params: { device: 'gone' } },
    ]);
    // A pin not wired names no device that counts.
    form.lanes[0].power.number = null;
    form.lanes[1].power.number = null;
    expect(trackProblems(form)).toEqual([]);
  });

  it('have 1 to 16 devices with valid, unique ids and names unique in any case', () => {
    const form = trackFormFrom(twoDevices);
    form.devices[1].id = 'Relays!';
    form.devices[1].name = ' due ';
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.id', params: { id: 'Relays!' } },
      { key: 'profiles.devices.problem.name_twice', params: { name: 'due' } },
      { key: 'profiles.devices.problem.pin_device', params: { device: 'relays' } },
    ]);
    form.devices[1].id = 'due';
    form.devices[1].name = '  ';
    expect(blocking(trackProblems(form))).toEqual([
      { key: 'profiles.devices.problem.id_twice', params: { id: 'due' } },
      { key: 'profiles.devices.problem.name', params: { number: 2 } },
      { key: 'profiles.devices.problem.pin_device', params: { device: 'relays' } },
    ]);
    form.devices = [];
    expect(trackProblems(form)).toContainEqual({
      key: 'profiles.devices.problem.count',
      params: { max: MAX_DEVICES },
    });
    expect(MAX_DEVICES).toBe(trackSchema.properties.devices.maxItems);
  });

  it('need exactly one main device, with a clock, and at most one simulator', () => {
    const form = trackFormFrom(twoDevices);
    form.devices[1].main = true;
    expect(trackProblems(form)).toEqual([{ key: 'profiles.devices.problem.main' }]);
    form.devices[0].main = false;
    form.devices[1].main = false;
    expect(trackProblems(form)).toEqual([{ key: 'profiles.devices.problem.main' }]);
    form.devices[0].main = true;
    form.devices[1].kind = 'simulator';
    form.devices.push(newDeviceForm('sim', 'Sim', 'simulator'));
    expect(trackProblems(form)).toEqual([{ key: 'profiles.devices.problem.simulators' }]);
    // Every kind so far has a clock of its own.
    expect(
      (
        [
          'simulator',
          'legacy_arduino_due',
          'legacy_usb_box',
          'osrp_serial',
          'osrp_tcp',
          'osrp_ble',
          'rpi_gpio',
        ] as const
      ).every(hasClock),
    ).toBe(true);
  });

  it('need sensors and inputs on every lane only with a real main device', () => {
    const form = trackFormFrom(twoDevices);
    form.lanes[1].sensor.number = null;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.problem.sensor', params: { number: 2 } },
    ]);
    // The simulator as main device beside the relay board needs none.
    form.devices[0].kind = 'simulator';
    expect(trackProblems(form)).toEqual([]);
  });

  it('check the connection fields of each device by its name', () => {
    const form = trackFormFrom(twoDevices);
    form.devices[0].port = ' ';
    form.devices[1].port = '';
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.port', params: { device: 'Due' } },
      { key: 'profiles.devices.problem.port', params: { device: 'Relays' } },
    ]);
  });

  it('warn of pins each device lacked when last seen, by device', () => {
    const form = trackFormFrom(twoDevices);
    const pins = [
      { number: 1, label: 'RO1', input: false, output: true },
      { number: 3, label: 'DI3', input: true, output: false },
    ];
    const problems = trackProblems(form, { relays: { pins, seen: '12/12/2026' } });
    expect(problems).toEqual([
      {
        key: 'profiles.occupancy.warning.output_missing',
        params: { device: 'Relays', output: 2, date: '12/12/2026' },
        warning: true,
      },
    ]);
    expect(blocking(problems)).toEqual([]);
  });
});

describe('devices connected side by side', () => {
  const relays: DeviceFile = {
    id: 'relays',
    name: 'Relays',
    connection: { kind: 'osrp_serial', port: 'COM5' },
  };
  /** The Due times the lanes, the relay board switches their power. */
  const twoDevices = (): TrackForm =>
    trackFormFrom({
      ...wiredFile,
      devices: [due, relays],
      lanes: [
        {
          ...wiredFile.lanes[0],
          power: { device: 'relays', output: 1, on: 'high' },
          chaos_button: { device: 'relays', input: 3, active: 'low' },
        },
        { ...wiredFile.lanes[1], power: { device: 'relays', output: 2, on: 'high' } },
      ],
    });

  it('need a device switching lane power to pause the run when it fails', () => {
    const form = twoDevices();
    form.lanes[0].chaos.number = null;
    expect(trackProblems(form)).toEqual([]);
    form.devices[1].onFailure = 'warn';
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.relay_warn', params: { device: 'Relays' } },
    ]);
    // Without power wired on it, it may only warn.
    form.lanes[0].power.number = null;
    form.lanes[1].power.number = null;
    expect(trackProblems(form)).toEqual([]);
    // The main device always pauses the run, whatever its form says.
    form.lanes[0].power = { device: 'due', number: 1, level: 'high' };
    form.devices[0].onFailure = 'warn';
    expect(trackProblems(form)).toEqual([]);
  });

  it('refuse two devices on the same serial port', () => {
    const form = twoDevices();
    form.devices[1].port = ' /dev/ttyACM0 ';
    expect(trackProblems(form)).toEqual([
      {
        key: 'profiles.devices.problem.same_connection',
        params: { device: 'Relays', other: 'Due' },
      },
    ]);
  });

  it('refuse two USB boxes with the same number or both without one', () => {
    const form = twoDevices();
    form.devices[0].kind = 'legacy_usb_box';
    form.devices[1].kind = 'legacy_usb_box';
    const clash = {
      key: 'profiles.devices.problem.same_connection',
      params: { device: 'Relays', other: 'Due' },
    };
    expect(trackProblems(form)).toEqual([clash]);
    form.devices[0].boxNumber = 2;
    expect(trackProblems(form)).toEqual([]);
    form.devices[1].boxNumber = 2;
    expect(trackProblems(form)).toEqual([clash]);
  });

  it("take the Raspberry Pi's own pins once, GPIO 2 to 27, each for one thing", () => {
    const form = twoDevices();
    form.devices[1].kind = 'rpi_gpio';
    form.lanes[0].chaos.number = null;
    form.chaosButtons = [];
    const power = form.lanes[0].power;
    const relays = (number: number) => ({ device: 'relays', number, level: 'high' as const });
    form.lanes[0].power = relays(17);
    form.lanes[1].power = relays(18);
    expect(trackProblems(form)).toEqual([]);
    // Pins that may have another job are a warning only.
    form.lanes[0].power = relays(2);
    form.lanes[1].power = relays(15);
    expect(trackProblems(form)).toEqual([
      {
        key: 'profiles.devices.warning.gpio_i2c',
        params: { device: 'Relays', pins: '2' },
        warning: true,
      },
      {
        key: 'profiles.devices.warning.gpio_serial',
        params: { device: 'Relays', pins: '15' },
        warning: true,
      },
    ]);
    form.lanes[0].power = relays(1);
    form.lanes[1].power = relays(28);
    const params = { device: 'Relays', min: 2, max: 27 };
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.gpio_pin', params: { ...params, pin: 1 } },
      { key: 'profiles.devices.problem.gpio_pin', params: { ...params, pin: 28 } },
    ]);
    form.lanes[0].power = relays(17);
    form.lanes[1].power = relays(18);
    form.chaosButtons = [{ device: 'relays', number: 17, level: 'low', switch: false }];
    expect(blocking(trackProblems(form))).toEqual([
      { key: 'profiles.occupancy.problem.both_ways', params: { device: 'Relays', pin: 17 } },
    ]);
    form.chaosButtons = [];
    form.lanes[0].power = power;
    form.devices[0].kind = 'rpi_gpio';
    expect(trackProblems(form)).toContainEqual({
      key: 'profiles.devices.problem.same_connection',
      params: { device: 'Relays', other: 'Due' },
    });
  });

  it('refuse the same OSRP device twice, by uid or by address', () => {
    const form = twoDevices();
    form.devices[1].kind = 'osrp_ble';
    form.devices[1].uid = 'a1b2';
    form.devices.push({ ...newDeviceForm('esp', 'ESP', 'osrp_tcp'), uid: 'A1B2' });
    const clash = (device: string, other: string) => ({
      key: 'profiles.devices.problem.same_connection',
      params: { device, other },
    });
    expect(trackProblems(form)).toEqual([clash('ESP', 'Relays')]);
    form.devices[2].tcpBy = 'address';
    form.devices[2].host = '192.168.1.20';
    form.devices.push({
      ...newDeviceForm('esp2', 'ESP 2', 'osrp_tcp'),
      tcpBy: 'address',
      host: '192.168.1.20',
      tcpPort: OSRP_TCP_PORT,
    });
    expect(trackProblems(form)).toEqual([clash('ESP 2', 'ESP')]);
    form.devices[3].tcpPort = 7351;
    expect(trackProblems(form)).toEqual([]);
  });

  it('allow inputs that time laps on any device', () => {
    const form = twoDevices();
    form.lanes[0].timingPoints = [{ device: 'relays', number: 1, level: 'low' }];
    form.lanes[1].sensor.device = 'relays';
    form.lanes[1].trap = 'sensors';
    form.lanes[1].trapDistanceCm = 50;
    form.lanes[1].trapEntry = { device: 'relays', number: 5, level: 'low' };
    form.lanes[1].trapExit = { device: 'relays', number: 6, level: 'low' };
    form.lanes[1].refuel = 'zone';
    form.lanes[1].refuelEntry = { device: 'due', number: 20, level: 'low' };
    form.lanes[1].refuelExit = { device: 'due', number: 21, level: 'low' };
    expect(trackProblems(form)).toEqual([]);
  });

  it("refuse a speed trap's or a refuel zone's sensors on two devices, naming the lane", () => {
    const form = twoDevices();
    form.lanes[1].trap = 'sensors';
    form.lanes[1].trapDistanceCm = 50;
    form.lanes[1].trapEntry = { device: 'due', number: 20, level: 'low' };
    form.lanes[1].trapExit = { device: 'relays', number: 6, level: 'low' };
    form.lanes[0].refuel = 'zone';
    form.lanes[0].refuelEntry = { device: 'relays', number: 7, level: 'low' };
    form.lanes[0].refuelExit = { device: 'due', number: 21, level: 'low' };
    const problems = trackProblems(form);
    expect(problems).toEqual([
      { key: 'profiles.devices.problem.zone_split', params: { lane: 1 } },
      { key: 'profiles.devices.problem.trap_split', params: { lane: 2 } },
    ]);
    expect(blocking(problems)).toEqual(problems);
    form.lanes[1].trapExit.device = 'due';
    form.lanes[0].refuelExit.device = 'relays';
    expect(trackProblems(form)).toEqual([]);
  });

  it('warn that a USB box times laps only roughly unless it is the main device', () => {
    const form = twoDevices();
    form.devices[1].kind = 'legacy_usb_box';
    form.lanes[0].timingPoints = [{ device: 'relays', number: 1, level: 'low' }];
    const problems = trackProblems(form);
    expect(problems).toEqual([
      {
        key: 'profiles.devices.warning.usb_box_timing',
        params: { device: 'Relays' },
        warning: true,
      },
    ]);
    expect(blocking(problems)).toEqual([]);
    // Lane power and chaos inputs on it are no timing.
    form.lanes[0].timingPoints = [];
    expect(trackProblems(form)).toEqual([]);
    // As the main device it is the race clock.
    form.lanes[0].timingPoints = [{ device: 'relays', number: 1, level: 'low' }];
    form.devices[0].main = false;
    form.devices[1].main = true;
    expect(trackProblems(form).map((problem) => problem.key)).not.toContain(
      'profiles.devices.warning.usb_box_timing',
    );
  });

  it('warn once that input 12 of a USB box may switch its relays off', () => {
    const key = 'profiles.devices.warning.usb_box_input_12';
    const keys = (form: TrackForm) => trackProblems(form).map((problem) => problem.key);
    const form = twoDevices();
    form.devices[1].kind = 'legacy_usb_box';
    form.lanes[1].sensor = { device: 'relays', number: 12, level: 'low' };
    const problems = trackProblems(form);
    expect(problems.filter((problem) => problem.key === key)).toEqual([
      { key, params: { device: 'Relays' }, warning: true },
    ]);
    expect(blocking(problems)).toEqual([]);
    // Once per device, however many inputs are wired to it.
    form.lanes[0].timingPoints = [{ device: 'relays', number: 12, level: 'low' }];
    expect(keys(form).filter((each) => each === key)).toHaveLength(1);
    form.lanes[0].timingPoints = [];
    // Another input, or another kind of device.
    form.lanes[1].sensor.number = 11;
    expect(keys(form)).not.toContain(key);
    form.lanes[1].sensor.number = 12;
    form.devices[1].kind = 'legacy_arduino_due';
    expect(keys(form)).not.toContain(key);
  });

  it('allow chaos inputs on input 12 and lane power on output 12 of a USB box', () => {
    const form = twoDevices();
    form.devices[1].kind = 'legacy_usb_box';
    form.lanes[1].power.number = 12;
    form.lanes[1].chaos = { device: 'relays', number: 12, level: 'low', switch: false };
    expect(trackProblems(form)).toEqual([]);
    form.lanes[1].chaos.number = null;
    form.chaosButtons = [{ device: 'relays', number: 12, level: 'low', switch: false }];
    expect(trackProblems(form)).toEqual([]);
  });

  it('allow lane power, start lights and chaos inputs on any device', () => {
    let form = twoDevices();
    form.lanes[1].chaos = { device: 'relays', number: 5, level: 'low', switch: false };
    form.chaosButtons = [{ device: 'relays', number: 4, level: 'low', switch: true }];
    form = addStartLight(addStartLight(form, 'relays'), 'relays');
    form.devices[1].startLights[0].green.number = 10;
    form.devices[1].startLights[1].green.number = 11;
    expect(trackProblems(form)).toEqual([]);
  });

  it('warn of chaos inputs on a device that only warns when it fails', () => {
    const form = twoDevices();
    form.lanes.forEach((lane) => (lane.power.device = 'due'));
    form.lanes[0].chaos.number = null;
    form.devices[1].onFailure = 'warn';
    form.chaosButtons = [{ device: 'relays', number: 4, level: 'low', switch: false }];
    const problems = trackProblems(form);
    expect(problems).toEqual([
      {
        key: 'profiles.devices.warning.chaos_warn',
        params: { device: 'Relays' },
        warning: true,
      },
    ]);
    expect(blocking(problems)).toEqual([]);
  });

  it('hint that chaos cuts power in hardware only on the same device', () => {
    const form = twoDevices();
    // Both lanes' chaos buttons are on the Due, their power on the relay
    // board.
    form.lanes[0].chaos.device = 'due';
    form.lanes[1].chaos = { device: 'due', number: 4, level: 'low', switch: false };
    const problems = trackProblems(form);
    expect(problems).toEqual([
      {
        key: 'profiles.devices.warning.chaos_relay',
        params: { lanes: '1, 2', count: 2 },
        warning: true,
      },
    ]);
    form.lanes[1].chaos.device = 'relays';
    form.lanes[0].power.number = null;
    expect(trackProblems(form)).toEqual([]);
  });
});

describe('track wiring', () => {
  it('is the simulator with a track of no wiring', () => {
    const form = trackFormFrom(trackFile);
    expect(form.devices[0].kind).toBe('simulator');
    expect(form.lanes[0].sensor.number).toBeNull();
    expect(newTrackForm().devices[0].kind).toBe('simulator');
  });

  it('survives the form unchanged', () => {
    expect(trackFileFrom(trackFormFrom(wiredFile))).toEqual(wiredFile);
  });

  it('keeps the wiring when the simulator is chosen, for switching back', () => {
    const form = trackFormFrom(wiredFile);
    form.devices[0].kind = 'simulator';
    const file = trackFileFrom(form);
    expect(file.devices[0].connection).toEqual({ kind: 'simulator' });
    expect(file.lanes[0].sensor).toEqual({ device: 'due', input: 1, active: 'low' });
  });

  it('needs a port and a sensor on every lane for the legacy controller', () => {
    const form = trackFormFrom(wiredFile);
    form.devices[0].port = '  ';
    form.lanes[1].sensor.number = null;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.port', params: { device: 'Due' } },
      { key: 'profiles.problem.sensor', params: { number: 2 } },
    ]);
    form.devices[0].kind = 'simulator';
    expect(trackProblems(form)).toEqual([]);
  });

  it('reports text in pin fields that names no pin once, not as out of range', () => {
    const form = trackFormFrom(wiredFile);
    form.lanes[0].sensor.number = NaN;
    form.chaosButtons[0].number = NaN;
    expect(trackProblems(form)).toEqual([{ key: 'profiles.problem.pin_name' }]);
    form.devices[0].kind = 'simulator';
    expect(trackProblems(form)).toEqual([{ key: 'profiles.problem.pin_name' }]);
  });

  it('warns of pins the device lacked when last seen, without keeping it from being saved', () => {
    const form = trackFormFrom(on({ kind: 'legacy_usb_box' }));
    // As a USB box with 16 inputs and no outputs, but only 1 to 3 given.
    const pins = [1, 2, 3].map((number) => ({ number, label: '', input: true, output: false }));
    const seen = { due: { pins, seen: '12/12/2026' } };
    const warning = (key: 'input' | 'output', number: number) => ({
      key: `profiles.occupancy.warning.${key}_missing`,
      params: { device: 'Due', [key]: number, date: '12/12/2026' },
      warning: true,
    });
    const warnings = [warning('input', 7), warning('input', 8), warning('output', 1)];
    expect(trackProblems(form, seen)).toEqual(warnings);
    expect(blocking(trackProblems(form, seen))).toEqual([]);
    // Unknown pins warn of nothing.
    expect(trackProblems(form)).toEqual([]);
    expect(trackProblems(form, { due: { pins: [], seen: '' } })).toEqual([]);
    // Pins of another device do not count for this one.
    expect(trackProblems(form, { other: { pins, seen: '' } })).toEqual([]);
    // A pin used twice warns once; one out of range is an error, not a warning.
    form.chaosButtons[1].number = 7;
    form.lanes[1].sensor.number = 40;
    const problems = trackProblems(form, seen);
    expect(blocking(problems)).toEqual([
      { key: 'profiles.devices.problem.lane_input', params: { number: 2, device: 'Due', max: 16 } },
      { key: 'profiles.occupancy.problem.input_twice', params: { device: 'Due', input: 7 } },
    ]);
    expect(problems.filter((problem) => problem.warning)).toEqual([warnings[0], warnings[2]]);
  });

  it('reads and writes the USB box with its box number', () => {
    const onBox = on({ kind: 'legacy_usb_box', box_number: 2 });
    const form = trackFormFrom(onBox);
    expect(form.devices[0].kind).toBe('legacy_usb_box');
    expect(form.devices[0].boxNumber).toBe(2);
    expect(trackFileFrom(form)).toEqual(onBox);
    // Without a box number: the only box plugged in, written without one.
    const any = on({ kind: 'legacy_usb_box' });
    expect(trackFormFrom(any).devices[0].boxNumber).toBeNull();
    expect(trackFileFrom(trackFormFrom(any))).toEqual(any);
    // The port is kept for switching back, and the box number the other way.
    const legacy = trackFormFrom(wiredFile);
    expect(legacy.devices[0].boxNumber).toBeNull();
    legacy.devices[0].kind = 'legacy_usb_box';
    expect(trackFileFrom(legacy).devices[0].connection).toEqual({ kind: 'legacy_usb_box' });
    legacy.devices[0].kind = 'legacy_arduino_due';
    expect(trackFileFrom(legacy).devices[0].connection).toEqual(due.connection);
  });

  it('needs a box number from 1 to 255 if any, a sensor on every lane and pins up to 16 for the USB box', () => {
    const form = trackFormFrom(on({ kind: 'legacy_usb_box', box_number: 1 }));
    const device = form.devices[0];
    expect(trackProblems(form)).toEqual([]);
    device.boxNumber = null;
    expect(trackProblems(form)).toEqual([]);
    device.boxNumber = 0;
    form.lanes[1].sensor.number = null;
    form.lanes[0].chaos.number = 17;
    form.lanes[0].power.number = 16;
    form.chaosButtons[0].number = 20;
    const params = { device: 'Due' };
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.box_number', params },
      { key: 'profiles.problem.sensor', params: { number: 2 } },
      { key: 'profiles.devices.problem.lane_input', params: { number: 1, device: 'Due', max: 16 } },
      { key: 'profiles.devices.problem.chaos_input', params: { device: 'Due', max: 16 } },
    ]);
    device.boxNumber = 256;
    expect(trackProblems(form)[0]).toEqual({ key: 'profiles.devices.problem.box_number', params });
    // The port does not matter for the box.
    device.boxNumber = 1;
    device.port = '';
    expect(trackProblems(form)).not.toContainEqual({
      key: 'profiles.devices.problem.port',
      params,
    });
  });

  it('reads and writes an OSRP device with its port and pins up to 128', () => {
    const osrp = on({ kind: 'osrp_serial', port: 'COM4' });
    const form = trackFormFrom(osrp);
    const device = form.devices[0];
    expect(device.kind).toBe('osrp_serial');
    expect(device.port).toBe('COM4');
    expect(trackFileFrom(form)).toEqual(osrp);
    form.lanes[0].power.number = 40;
    expect(trackProblems(form)).toEqual([]);
    form.lanes[0].sensor.number = 128;
    expect(trackProblems(form)).toEqual([]);
    form.lanes[0].sensor.number = 129;
    expect(trackProblems(form)).toHaveLength(1);
    form.lanes[0].sensor.number = 1;
    device.port = ' ';
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.port', params: { device: 'Due' } },
    ]);
    // The legacy Arduino Due has no output above 16 and no input above 64.
    device.port = 'COM4';
    device.kind = 'legacy_arduino_due';
    expect(trackProblems(form)).toHaveLength(1);
    form.lanes[0].power.number = 1;
    form.lanes[0].sensor.number = 65;
    expect(trackProblems(form)).toHaveLength(1);
  });

  it('takes the most lanes the track schema states, also with the simulator', () => {
    expect(trackSchema.properties.lanes.maxItems).toBe(MAX_LANES);
    expect(trackSchema.allOf[1].then.properties.lanes.maxItems).toBe(SIMULATOR_LANES);
  });

  it('takes the highest pin and the number of red lights the track schema states', () => {
    expect(trackSchema.$defs.input.properties.input.maximum).toBe(MAX_INPUT);
    expect(trackSchema.$defs.chaosInput.properties.input.maximum).toBe(MAX_INPUT);
    expect(trackSchema.$defs.output.properties.output.maximum).toBe(MAX_OUTPUT);
    expect(trackSchema.$defs.lampOutput.properties.output.maximum).toBe(MAX_OUTPUT);
    expect(trackSchema.$defs.startLightOutputs.properties.red.maxItems).toBe(RED_LIGHTS);
  });

  it('leaves out the watchdog time an older profile gives an OSRP device', () => {
    const osrp = on({ kind: 'osrp_tcp', uid: '7C1F', watchdog_s: 3.25 });
    const form = trackFormFrom(osrp);
    expect(trackProblems(form)).toEqual([]);
    expect(trackFileFrom(form).devices[0].connection).toEqual({ kind: 'osrp_tcp', uid: '7C1F' });
  });

  it('reads and writes an OSRP device over Bluetooth LE by its uid', () => {
    const ble = on({ kind: 'osrp_ble', uid: '7C1F', watchdog_s: 3 });
    const form = trackFormFrom(ble);
    const device = form.devices[0];
    expect([device.kind, device.uid]).toEqual(['osrp_ble', '7C1F']);
    expect(trackFileFrom(form).devices[0].connection).toEqual({ kind: 'osrp_ble', uid: '7C1F' });
    expect(trackProblems(form)).toEqual([]);
    device.uid = ' 7c1f ';
    expect(trackFileFrom(form).devices[0].connection).toEqual({ kind: 'osrp_ble', uid: '7C1F' });
    device.uid = '';
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.uid', params: { device: 'Due' } },
    ]);
  });

  it('reads and writes an OSRP device on the network by uid or address', () => {
    const byUid = on({ kind: 'osrp_tcp', uid: '7C1F' });
    const form = trackFormFrom(byUid);
    const device = form.devices[0];
    expect([device.kind, device.tcpBy, device.uid]).toEqual(['osrp_tcp', 'uid', '7C1F']);
    expect(trackFileFrom(form)).toEqual(byUid);
    expect(trackProblems(form)).toEqual([]);
    device.uid = 'nope';
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.uid', params: { device: 'Due' } },
    ]);

    const at = on({ kind: 'osrp_tcp', host: 'osc.local', port: 9000 });
    const atForm = trackFormFrom(at);
    const atDevice = atForm.devices[0];
    expect([atDevice.tcpBy, atDevice.host, atDevice.tcpPort]).toEqual([
      'address',
      'osc.local',
      9000,
    ]);
    expect(trackFileFrom(atForm)).toEqual(at);
    atDevice.tcpPort = null;
    expect(trackFileFrom(atForm).devices[0].connection).toEqual({
      kind: 'osrp_tcp',
      host: 'osc.local',
    });
    atDevice.host = ' ';
    atDevice.tcpPort = 70000;
    expect(trackProblems(atForm)).toEqual([
      { key: 'profiles.devices.problem.host', params: { device: 'Due' } },
      { key: 'profiles.devices.problem.tcp_port', params: { device: 'Due' } },
    ]);
  });

  it('keeps whether a chaos input is a button or a switch', () => {
    const form = trackFormFrom(wiredFile);
    expect(form.lanes[0].chaos.switch).toBe(false);
    expect(form.chaosButtons.map((button) => button.switch)).toEqual([false, true]);
    form.lanes[0].chaos.switch = true;
    expect(trackFileFrom(form).lanes[0].chaos_button).toEqual({
      device: 'due',
      input: 3,
      active: 'low',
      kind: 'switch',
    });
  });

  it('adds and removes chaos buttons without a lane, leaving empty ones out', () => {
    let form = trackFormFrom(trackFile);
    expect(form.chaosButtons).toEqual([]);
    form = addChaosButton(form);
    form = addChaosButton(form);
    form.chaosButtons[0].number = 5;
    expect(trackFileFrom(form).chaos_buttons).toEqual([{ device: 'sim', input: 5, active: 'low' }]);
    form = removeChaosButton(form, 0);
    form = removeChaosButton(form, 0);
    expect(trackFileFrom(form).chaos_buttons).toBeUndefined();
  });

  it('checks the inputs of chaos buttons without a lane too', () => {
    const form = trackFormFrom(wiredFile);
    form.chaosButtons[0].number = 2;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.occupancy.problem.input_twice', params: { device: 'Due', input: 2 } },
    ]);
    form.chaosButtons[0].number = 99;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.chaos_input', params: { device: 'Due', max: 64 } },
    ]);
  });

  it('checks the numbers and that none is used twice', () => {
    const form = trackFormFrom(wiredFile);
    form.lanes[0].sensor.number = 0;
    form.lanes[0].power.number = 17;
    form.lanes[1].chaos.number = 3;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.lane_input', params: { number: 1, device: 'Due', max: 64 } },
      {
        key: 'profiles.devices.problem.lane_output',
        params: { number: 1, device: 'Due', max: 16 },
      },
      { key: 'profiles.occupancy.problem.input_twice', params: { device: 'Due', input: 3 } },
    ]);
  });
});

describe('start lights on devices', () => {
  const lit: TrackFile = {
    ...wiredFile,
    devices: [
      {
        ...due,
        start_lights: [
          {
            kind: 'outputs',
            red: [
              { output: 3, on: 'high' },
              { output: 4, on: 'high' },
            ],
            green: { output: 5, on: 'low' },
            yellow: { output: 6, on: 'high' },
            yellow_blinks: false,
          },
        ],
      },
    ],
  };

  it('are none without start_lights', () => {
    const form = trackFormFrom(wiredFile);
    expect(form.devices[0].startLights).toEqual([]);
    expect(trackFileFrom(form).devices[0].start_lights).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const form = trackFormFrom(lit);
    expect(form.devices[0].startLights[0].red).toHaveLength(RED_LIGHTS);
    expect(trackFileFrom(form)).toEqual(lit);
  });

  it('write the reds in order, leaving empty ones out, and blinking only when off', () => {
    let form = newTrackForm();
    form = addStartLight(form, 'simulator');
    const light = form.devices[0].startLights[0];
    expect(light.yellowBlinks).toBe(true);
    light.red[1].number = 7;
    light.red[3].number = 8;
    light.red[3].level = 'high';
    expect(trackFileFrom(form).devices[0].start_lights).toEqual([
      {
        kind: 'outputs',
        red: [
          { output: 7, on: 'low' },
          { output: 8, on: 'high' },
        ],
      },
    ]);
  });

  it('are five-light start lights without a type, and so written back', () => {
    const form = trackFormFrom(lit);
    expect(form.devices[0].startLights[0].type).toBe('f1');
    expect(trackFileFrom(form).devices[0].start_lights?.[0]).not.toHaveProperty('type');
  });

  it('survive the form with each type, writing only the lamps it has', () => {
    const typed = (light: Record<string, unknown>): TrackFile => ({
      ...wiredFile,
      devices: [{ ...due, start_lights: [{ kind: 'outputs', ...light }] as never }],
    });
    const traffic = typed({
      type: 'traffic_light',
      red: [{ output: 3, on: 'high' }],
      yellow: { output: 4, on: 'high' },
      green: { output: 5, on: 'low' },
      yellow_blinks: false,
    });
    const drag = typed({
      type: 'drag_tree',
      red: [{ output: 6, on: 'high' }],
      ambers: [
        { output: 7, on: 'high' },
        { output: 8, on: 'high' },
        { output: 9, on: 'low' },
      ],
      green: { output: 10, on: 'high' },
    });
    for (const file of [traffic, drag]) expect(trackFileFrom(trackFormFrom(file))).toEqual(file);
    const form = trackFormFrom(drag);
    expect(form.devices[0].startLights[0]).toMatchObject({ type: 'drag_tree' });
    expect(form.devices[0].startLights[0].ambers.map((lamp) => lamp.number)).toEqual([7, 8, 9]);
    // Lamps a type does not have are not written, even if the form held them.
    const light = form.devices[0].startLights[0];
    light.yellow.number = 11;
    light.red[1].number = 12;
    expect(trackFileFrom(form)).toEqual(drag);
  });

  it('leave out ambers without an output', () => {
    const form = trackFormFrom(lit);
    const light = form.devices[0].startLights[0];
    light.type = 'drag_tree';
    light.ambers[1].number = 20;
    expect(trackFileFrom(form).devices[0].start_lights?.[0]).toEqual({
      kind: 'outputs',
      type: 'drag_tree',
      red: [{ output: 3, on: 'high' }],
      ambers: [{ output: 20, on: 'low' }],
      green: { output: 5, on: 'low' },
      yellow_blinks: false,
    });
  });

  it('need at least one lamp each', () => {
    let form = { ...trackFormFrom(lit), name: 'Lit' };
    form = addStartLight(form, 'due');
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.lights.problem.no_lamp', params: { number: 2 } },
    ]);
    form.devices[0].startLights[1].yellow.number = 9;
    expect(trackProblems(form)).toEqual([]);
    form = removeStartLight(form, 'due', 0);
    expect(trackLights(form).map((light) => light.light?.yellow.number)).toEqual([9]);
  });

  it('are listed together over all devices, at most 16', () => {
    let form = trackFormFrom(lit);
    form.devices.push(newDeviceForm('relays', 'Relays', 'osrp_serial'));
    form = addStartLight(form, 'relays');
    expect(
      trackLights(form).map(({ device, index, number }) => [device.id, index, number]),
    ).toEqual([
      ['due', 0, 1],
      ['relays', 0, 2],
    ]);
    for (let i = 0; i < 20; i++) form = addStartLight(form, 'relays');
    expect(trackLights(form)).toHaveLength(MAX_START_LIGHTS);
    // One more in the form, as from a file, is a problem.
    form.devices[1].startLights.push(form.devices[1].startLights[0]);
    expect(trackProblems(form)).toContainEqual({
      key: 'profiles.lights.problem.count',
      params: { max: MAX_START_LIGHTS },
    });
  });

  it('need outputs in the range of their device, none used twice there', () => {
    const form = trackFormFrom(lit);
    expect(trackProblems(form)).toEqual([]);
    const light = form.devices[0].startLights[0];
    light.green.number = 1;
    light.yellow.number = 17;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.occupancy.problem.output_twice', params: { device: 'Due', output: 1 } },
      { key: 'profiles.lights.problem.output', params: { number: 1, device: 'Due', max: 16 } },
    ]);
  });
});

describe('race profiles', () => {
  it('survive the form unchanged', () => {
    const form = raceFormFrom(raceFile);
    expect(form.mode).toBe('time');
    expect(form.durationMin).toBe(5);
    expect(form.practiceLimitMin).toBe(10);
    expect(form.qualifyingLane).toBe(2);
    expect(raceFileFrom(form)).toEqual(raceFile);
  });

  it('keep the scale of every car only if one is given', () => {
    expect(raceFormFrom(raceFile).scale).toBeNull();
    expect(raceFileFrom(raceFormFrom(raceFile))).not.toHaveProperty('scale');
    const scaled = { ...raceFile, scale: 32 };
    expect(raceFormFrom(scaled).scale).toBe(32);
    expect(raceFileFrom(raceFormFrom(scaled))).toEqual(scaled);
  });

  it('need a whole scale from 1 to 1000', () => {
    const form = raceFormFrom(raceFile);
    for (const scale of [0, 1001, 24.5, Number.NaN]) {
      form.scale = scale;
      expect(raceProblems(form)).toEqual([{ key: 'scale.invalid', params: { max: 1000 } }]);
    }
    form.scale = 43;
    expect(raceProblems(form)).toEqual([]);
  });

  it('fill in the defaults of missing practice and qualifying', () => {
    const { practice: _, qualifying: __, ...minimal } = raceFile;
    const form = raceFormFrom(minimal);
    expect(form.practiceRanking).toBe('best_lap');
    expect(form.practiceLimited).toBe(false);
    expect(form.qualifyingMode).toBe('time');
    expect(form.qualifyingDurationMin).toBe(2);
    expect(form.qualifyingFormat).toBe('simultaneous');
    expect(raceFileFrom(form)).toEqual({
      ...minimal,
      practice: { ranking: 'best_lap' },
      qualifying: { length: { kind: 'time', duration_s: 120 }, format: 'simultaneous' },
    });
  });

  it('write only what the chosen mode needs', () => {
    const form = raceFormFrom(raceFile);
    form.mode = 'laps';
    form.laps = 20;
    form.practiceLimited = false;
    form.qualifyingFormat = 'simultaneous';
    const file = raceFileFrom(form);
    expect(file.mode).toEqual({ kind: 'laps', laps: 20 });
    expect(file.practice).toEqual({ ranking: 'laps' });
    expect(file.qualifying).toEqual({ length: { kind: 'laps', laps: 5 }, format: 'simultaneous' });
  });

  it('give minutes in seconds, rounded to milliseconds', () => {
    const form = raceFormFrom(raceFile);
    form.durationMin = 1.5;
    form.qualifyingMode = 'time';
    form.qualifyingDurationMin = 0.33333333;
    const file = raceFileFrom(form);
    expect(file.mode).toEqual({ kind: 'time', duration_s: 90 });
    expect(file.qualifying?.length).toEqual({ kind: 'time', duration_s: 20 });
  });

  it('start as a valid lap race once named', () => {
    const form = newRaceForm();
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.name' }]);
    form.name = '10 laps';
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).mode).toEqual({ kind: 'laps', laps: 10 });
  });

  it('report problems of the parts in use only', () => {
    const form = raceFormFrom(raceFile);
    form.laps = 0;
    form.practiceLimited = false;
    form.practiceLimitMin = -1;
    expect(raceProblems(form)).toEqual([]);

    form.mode = 'laps';
    form.practiceLimited = true;
    form.qualifyingLaps = 2.5;
    form.qualifyingLane = MAX_LANES + 1;
    expect(raceProblems(form)).toEqual([
      { key: 'profiles.problem.laps' },
      { key: 'profiles.problem.practice_limit' },
      { key: 'profiles.problem.qualifying_length' },
      { key: 'profiles.problem.qualifying_lane', params: { max: MAX_LANES } },
    ]);

    form.mode = 'time';
    form.durationMin = null;
    expect(raceProblems(form)[0]).toEqual({ key: 'profiles.problem.duration' });
  });
});

describe('the clock during pauses', () => {
  it('stops in a new profile with heats and runs on in one without', () => {
    const form = newRaceForm();
    expect(form.raceClock).toBe('runs');
    for (const format of ['rotation', 'heats_and_final'] as const) {
      chooseMeeting(form, format);
      expect(form.meeting).toBe(format);
      expect(raceFileFrom(form).pause.race_clock).toBe('stops');
      chooseMeeting(form, 'none');
      expect(raceFileFrom(form).pause.race_clock).toBe('runs');
    }
  });

  it('stays as the user set it, whatever the format', () => {
    for (const clock of ['runs', 'stops'] as const) {
      for (const before of ['none', 'rotation'] as const) {
        const form = newRaceForm();
        chooseMeeting(form, before);
        chooseRaceClock(form, clock);
        for (const format of ['rotation', 'none', 'heats_and_final'] as const) {
          chooseMeeting(form, format);
          expect(form.raceClock).toBe(clock);
        }
      }
    }
  });

  it('stays as stored in an existing profile, whatever the format', () => {
    for (const race_clock of ['runs', 'stops'] as const) {
      for (const meeting of [null, { format: 'rotation', rotation: 'sequential' }] as const) {
        const pause = { ...raceFile.pause, race_clock };
        const form = raceFormFrom({ ...raceFile, pause, meeting });
        expect(form.raceClock).toBe(race_clock);
        for (const format of ['heats_and_final', 'none', 'rotation'] as const) {
          chooseMeeting(form, format);
          expect(form.raceClock).toBe(race_clock);
        }
      }
    }
  });

  it('costs laps only in a time race in heats whose clock runs on', () => {
    const form = newRaceForm();
    form.mode = 'time';
    chooseRaceClock(form, 'runs');
    expect(pausesCostLaps(form)).toBe(false);
    chooseMeeting(form, 'rotation');
    expect(pausesCostLaps(form)).toBe(true);
    form.mode = 'laps';
    expect(pausesCostLaps(form)).toBe(false);
    form.mode = 'time';
    chooseRaceClock(form, 'stops');
    expect(pausesCostLaps(form)).toBe(false);
  });
});

describe('races in heats', () => {
  it('are off without a meeting section', () => {
    const form = raceFormFrom(raceFile);
    expect(form.meeting).toBe('none');
    expect(raceFileFrom(form).meeting).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const rotation: RaceFile = {
      ...raceFile,
      meeting: { format: 'rotation', rotation: 'alternating' },
    };
    expect(raceFileFrom(raceFormFrom(rotation))).toEqual(rotation);
    const final: RaceFile = {
      ...raceFile,
      meeting: {
        format: 'heats_and_final',
        seeding: 'spread',
        heat_rotation: 'sequential',
        finalists: 3,
        final_rotation: 'alternating',
      },
    };
    expect(raceFileFrom(raceFormFrom(final))).toEqual(final);
  });

  it('write only what the format needs', () => {
    const form = raceFormFrom(raceFile);
    form.meeting = 'heats_and_final';
    expect(raceFileFrom(form).meeting).toEqual({
      format: 'heats_and_final',
      seeding: 'consecutive',
    });
    form.meeting = 'rotation';
    expect(raceFileFrom(form).meeting).toEqual({ format: 'rotation', rotation: 'sequential' });
  });

  it('read missing or null fields as their defaults', () => {
    const form = raceFormFrom({
      ...raceFile,
      meeting: {
        format: 'heats_and_final',
        seeding: 'spread',
        heat_rotation: null,
        finalists: null,
      },
    });
    expect(form.meetingHeatRotation).toBe('none');
    expect(form.meetingFinalistsLimited).toBe(false);
    expect(form.meetingFinalRotation).toBe('none');
    expect(raceFormFrom({ ...raceFile, meeting: null }).meeting).toBe('none');
  });

  it('need a whole number of finalists up to the lane count', () => {
    const form = raceFormFrom(raceFile);
    form.meeting = 'heats_and_final';
    form.meetingFinalistsLimited = true;
    for (const finalists of [0, 2.5, MAX_LANES + 1, null]) {
      form.meetingFinalists = finalists;
      expect(raceProblems(form)).toEqual([
        { key: 'profiles.problem.finalists', params: { max: MAX_LANES } },
      ]);
    }
    form.meetingFinalists = MAX_LANES;
    expect(raceProblems(form)).toEqual([]);
    form.meeting = 'rotation';
    form.meetingFinalists = 0;
    expect(raceProblems(form)).toEqual([]);
  });
});

describe('tires and rain', () => {
  it('are off without their sections, also in a new profile', () => {
    const file = raceFileFrom(raceFormFrom(raceFile));
    expect(file.tires).toBeUndefined();
    expect(file.rain).toBeUndefined();
    expect(raceFileFrom(newRaceForm()).tires).toBeUndefined();
    expect(raceFileFrom(newRaceForm()).rain).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const sections: Pick<RaceFile, 'tires' | 'rain'>[] = [
      {
        tires: {
          wear_per_lap: 2,
          worn_level: 20,
          reminders: [30, 20, 10],
          change_s: 5,
          worn: { mode: 'rising_penalty', at_level_s: 0.2, at_zero_s: 1 },
          wrong_type_penalty_s: 1,
          rain_tires_dry_factor: 3,
          carry_between_heats: true,
        },
        rain: {
          random: { every_s: 300, chance: 20, shortest_s: 120, longest_s: 300 },
          warning_s: 30,
        },
      },
      {
        tires: {
          wear_per_lap: 3.5,
          worn_level: 0,
          reminders: [],
          change_s: 7.5,
          worn: { mode: 'penalty', penalty_s: 2 },
          wrong_type_penalty_s: 0,
          rain_tires_dry_factor: 1,
          carry_between_heats: false,
        },
        rain: { random: null, warning_s: 0 },
      },
      {
        tires: {
          wear_per_lap: 1,
          worn_level: 10,
          reminders: [15],
          change_s: 4,
          worn: { mode: 'laps_do_not_count' },
          wrong_type_penalty_s: 1,
          rain_tires_dry_factor: 3,
          carry_between_heats: true,
        },
      },
    ];
    for (const section of sections) {
      const file = raceFileFrom(raceFormFrom({ ...raceFile, ...section }));
      expect(file.tires).toEqual(section.tires);
      expect(file.rain).toEqual(section.rain);
    }
  });

  it('fill in the defaults of missing fields', () => {
    const file = raceFileFrom(raceFormFrom({ ...raceFile, tires: {}, rain: {} }));
    expect(file.tires?.wear_per_lap).toBe(2);
    expect(file.tires?.worn).toEqual({ mode: 'rising_penalty', at_level_s: 0.2, at_zero_s: 1 });
    expect(file.rain?.random).toEqual({
      every_s: 300,
      chance: 20,
      shortest_s: 120,
      longest_s: 300,
    });
  });

  it('report values out of range', () => {
    const form = raceFormFrom({ ...raceFile, tires: {}, rain: {} });
    form.tireWear = 0;
    form.tireRainDryFactor = 0.5;
    form.rainShortestMin = 6;
    const keys = raceProblems(form).map((problem) => problem.key);
    expect(keys).toEqual(
      expect.arrayContaining([
        'profiles.problem.tire_wear',
        'profiles.problem.tire_factor',
        'profiles.problem.rain_length',
      ]),
    );
  });
});

describe('tires in the rain tab', () => {
  it('are shown while tires and rain are both on', () => {
    const form = raceFormFrom(raceFile);
    expect(rainTiresShown(form)).toBe(false);
    form.rain = true;
    expect(rainTiresShown(form)).toBe(false);
    form.tires = true;
    expect(rainTiresShown(form)).toBe(true);
    form.rain = false;
    expect(rainTiresShown(form)).toBe(false);
  });

  it('are shown without rain while they have a problem, which would keep the form from saving', () => {
    const form = raceFormFrom({ ...raceFile, tires: {} });
    form.tireWrongTypeS = -1;
    expect(rainTiresShown(form)).toBe(true);
    form.tireWrongTypeS = 1;
    form.tireRainDryFactor = 0.5;
    expect(rainTiresShown(form)).toBe(true);
    form.tires = false;
    expect(rainTiresShown(form)).toBe(false);
  });
});

describe('driving style', () => {
  it('is off without its section, also in a new profile', () => {
    const form = raceFormFrom(raceFile);
    expect(form.styleFuel).toBe(false);
    expect(form.styleTires).toBe(false);
    expect(raceFileFrom(form).driving_style).toBeUndefined();
    expect(raceFileFrom(newRaceForm()).driving_style).toBeUndefined();
  });

  it('survives the form unchanged', () => {
    const styles: RaceFile['driving_style'][] = [
      {
        fuel: true,
        tires: false,
        reference: 'own_best',
        fast_factor: 1.5,
        slow_factor: 0.7,
        slow_percent: 20,
      },
      {
        fuel: false,
        tires: true,
        reference: 'fastest_of_all',
        fast_factor: 2,
        slow_factor: 0.5,
        slow_percent: 35,
      },
    ];
    for (const driving_style of styles) {
      const file = raceFileFrom(raceFormFrom({ ...raceFile, driving_style }));
      expect(file.driving_style).toEqual(driving_style);
    }
  });

  it('fills in the defaults of missing fields', () => {
    const file = raceFileFrom(raceFormFrom({ ...raceFile, driving_style: {} }));
    expect(file.driving_style).toEqual({
      fuel: true,
      tires: true,
      reference: 'own_best',
      fast_factor: 1.5,
      slow_factor: 0.7,
      slow_percent: 20,
    });
  });

  it('is left out when neither fuel nor tires follow it', () => {
    const form = raceFormFrom({ ...raceFile, driving_style: {} });
    form.styleFuel = false;
    form.styleTires = false;
    expect(raceFileFrom(form).driving_style).toBeUndefined();
  });

  it('reports values out of range only while on', () => {
    const form = raceFormFrom({ ...raceFile, driving_style: {} });
    form.styleFastFactor = 0;
    form.styleSlowFactor = 11;
    form.styleSlowPercent = 0;
    const keys = raceProblems(form).map((problem) => problem.key);
    expect(keys).toEqual(
      expect.arrayContaining([
        'profiles.problem.style_factor',
        'profiles.problem.style_slow_percent',
      ]),
    );
    form.styleFuel = false;
    form.styleTires = false;
    expect(raceProblems(form).map((problem) => problem.key)).not.toContain(
      'profiles.problem.style_factor',
    );
  });
});

describe('fuel', () => {
  it('is off without a fuel section', () => {
    const form = raceFormFrom(raceFile);
    expect(form.fuel).toBe(false);
    expect(raceFileFrom(form).fuel).toBeUndefined();
  });

  it('survives the form unchanged', () => {
    const fuels: RaceFile['fuel'][] = [
      {
        consumption_per_lap: 4.5,
        low_level: 15,
        reminders: [30, 7],
        refuel: { mode: 'rate', per_second: 12 },
        delay_s: 1.5,
        empty_tank: { mode: 'laps_do_not_count' },
        carry_between_heats: true,
      },
      {
        consumption_per_lap: 10,
        low_level: 20,
        reminders: [20, 10, 5],
        refuel: { mode: 'amount', amount: 40 },
        delay_s: 0,
        empty_tank: { mode: 'penalty', penalty_s: 3 },
        carry_between_heats: false,
      },
      {
        consumption_per_lap: 5,
        low_level: 0,
        reminders: [],
        refuel: { mode: 'full' },
        delay_s: 2,
        empty_tank: { mode: 'laps_do_not_count' },
        carry_between_heats: true,
      },
    ];
    for (const fuel of fuels) {
      const file = { ...raceFile, fuel };
      expect(raceFileFrom(raceFormFrom(file))).toEqual(raceFileFrom(raceFormFrom(file)));
      expect(raceFileFrom(raceFormFrom(file)).fuel).toEqual(fuel);
    }
  });

  it('fills in the defaults of missing fields', () => {
    const form = raceFormFrom({ ...raceFile, fuel: { consumption_per_lap: 5 } });
    expect(raceFileFrom(form).fuel).toEqual({
      consumption_per_lap: 5,
      low_level: 20,
      reminders: [20, 10, 5],
      refuel: { mode: 'rate', per_second: 15 },
      delay_s: 2,
      empty_tank: { mode: 'laps_do_not_count' },
      carry_between_heats: true,
    });
  });

  it('is on in a new profile', () => {
    expect(raceFileFrom(newRaceForm()).fuel).toEqual({
      consumption_per_lap: 2.5,
      low_level: 20,
      reminders: [20, 10, 5],
      refuel: { mode: 'rate', per_second: 15 },
      delay_s: 2,
      empty_tank: { mode: 'laps_do_not_count' },
      carry_between_heats: true,
    });
  });

  it('writes the reminders from the highest down and checks them', () => {
    const form = newRaceForm();
    form.name = 'fuel';
    expect(form.fuelReminders).toBe('20, 10, 5');
    form.fuelReminders = '5, 30';
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).fuel?.reminders).toEqual([30, 5]);
    form.fuelReminders = ' ';
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).fuel?.reminders).toEqual([]);
    for (const wrong of ['x', '0', '100', '7.5', '10, 10']) {
      form.fuelReminders = wrong;
      expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.fuel_reminders' }]);
    }
    form.fuel = false;
    expect(raceProblems(form)).toEqual([]);
  });

  it('shows the reminders of the file as a list', () => {
    const fuel = { consumption_per_lap: 3, reminders: [50, 25, 10] };
    expect(raceFormFrom({ ...raceFile, fuel }).fuelReminders).toBe('50, 25, 10');
    expect(raceFormFrom({ ...raceFile, fuel: { ...fuel, reminders: [] } }).fuelReminders).toBe('');
  });

  it('checks the numbers when switched on', () => {
    const form = raceFormFrom(raceFile);
    form.fuelConsumption = 0;
    expect(raceProblems(form)).toEqual([]);
    form.fuel = true;
    form.fuelLow = 101;
    form.fuelRate = 0;
    form.fuelDelayS = -1;
    form.fuelEmpty = 'penalty';
    form.fuelPenaltyS = null;
    expect(raceProblems(form).map((p) => p.key)).toEqual([
      'profiles.problem.fuel_consumption',
      'profiles.problem.fuel_low',
      'profiles.problem.fuel_refuel',
      'profiles.problem.fuel_delay',
      'profiles.problem.fuel_penalty',
    ]);
    form.fuelRefuel = 'amount';
    form.fuelAmount = 101;
    expect(raceProblems(form).map((p) => p.key)).toContain('profiles.problem.fuel_refuel');
  });
});

describe('reminder fields', () => {
  it('read whole percents separated by commas, spaces or semicolons', () => {
    expect(remindersFromText('50, 25, 10')).toEqual([50, 25, 10]);
    expect(remindersFromText('50,25,10')).toEqual([50, 25, 10]);
    expect(remindersFromText(' 50 25;10 ')).toEqual([50, 25, 10]);
    expect(remindersFromText('50 %, 25%')).toEqual([50, 25]);
    expect(remindersFromText('10, 30')).toEqual([10, 30]);
    expect(remindersFromText('1, 99')).toEqual([1, 99]);
  });

  it('read nothing as no reminders', () => {
    expect(remindersFromText('')).toEqual([]);
    expect(remindersFromText(' , ; ')).toEqual([]);
  });

  it('refuse text, levels out of 1 to 99, fractions and duplicates', () => {
    for (const wrong of ['x', '50, ab', '0', '100', '-5', '7.5', '10, 10', '1e1', '0x10']) {
      expect(remindersFromText(wrong)).toBeNull();
    }
  });

  it('write the levels as a list', () => {
    expect(remindersText([50, 25, 10])).toBe('50, 25, 10');
    expect(remindersText([])).toBe('');
  });

  it('tidy valid text, highest first, and leave other text alone', () => {
    expect(tidyReminders('10;50 25')).toBe('50, 25, 10');
    expect(tidyReminders(' ')).toBe('');
    expect(tidyReminders('10, x')).toBe('10, x');
  });

  it('report invalid tire reminders while tires are on', () => {
    const form = raceFormFrom({ ...raceFile, tires: {} });
    expect(form.tireReminders).toBe('30, 20, 10');
    form.tireReminders = '30, 30';
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.tire_reminders' }]);
    form.tireReminders = '15 30';
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).tires?.reminders).toEqual([30, 15]);
    form.tireReminders = 'x';
    form.tires = false;
    expect(raceProblems(form)).toEqual([]);
  });
});

describe('the fuel and tires table', () => {
  it('shows only the first row while fuel and tires are off', () => {
    const form = raceFormFrom(raceFile);
    expect(fuelTireRows(form)).toEqual(['consumption']);
  });

  it('shows every row while either is on, the carried row only in heats', () => {
    const form = raceFormFrom(raceFile);
    form.tires = true;
    const rows = ['consumption', 'reminders', 'level', 'pit', 'consequence', 'style'];
    expect(fuelTireRows(form)).toEqual(rows);
    form.tires = false;
    form.fuel = true;
    expect(fuelTireRows(form)).toEqual(rows);
    chooseMeeting(form, 'rotation');
    expect(fuelTireRows(form)).toEqual([
      'consumption',
      'reminders',
      'level',
      'pit',
      'consequence',
      'carried',
      'style',
    ]);
  });

  it('shows the driving style only when ticked in a column that is on', () => {
    const form = raceFormFrom(raceFile);
    expect(styleShown(form)).toBe(false);
    form.styleFuel = true;
    expect(styleShown(form)).toBe(false);
    form.fuel = true;
    expect(styleShown(form)).toBe(true);
    form.styleFuel = false;
    form.styleTires = true;
    expect(styleShown(form)).toBe(false);
    form.tires = true;
    expect(styleShown(form)).toBe(true);
  });

  it('shows the driving style while it has a problem, which would keep the form from saving', () => {
    const form = raceFormFrom(raceFile);
    form.styleFuel = true;
    form.styleFastFactor = 0;
    expect(styleShown(form)).toBe(true);
  });

  it('keeps every fuel, tire, driving style and pit stop field through the form', () => {
    const file: RaceFile = {
      ...raceFile,
      fuel: {
        consumption_per_lap: 3,
        low_level: 25,
        reminders: [50, 25, 10],
        refuel: { mode: 'amount', amount: 40 },
        delay_s: 1.5,
        empty_tank: { mode: 'penalty', penalty_s: 4 },
        carry_between_heats: false,
      },
      tires: {
        wear_per_lap: 2.5,
        worn_level: 10,
        reminders: [30, 15],
        change_s: 4,
        worn: { mode: 'rising_penalty', at_level_s: 0.5, at_zero_s: 2 },
        wrong_type_penalty_s: 1.5,
        rain_tires_dry_factor: 4,
        carry_between_heats: false,
      },
      driving_style: {
        fuel: true,
        tires: false,
        reference: 'fastest_of_all',
        fast_factor: 1.8,
        slow_factor: 0.6,
        slow_percent: 25,
      },
      pit_stops: {
        min_stand_s: 1.5,
        max: { stops: 3, then: { kind: 'penalty', penalty: { kind: 'laps', laps: 1 } } },
        min: { stops: 1, penalty: { kind: 'time', time_s: 10 } },
      },
    };
    const form = raceFormFrom(file);
    expect(form.fuelReminders).toBe('50, 25, 10');
    expect(form.tireReminders).toBe('30, 15');
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form)).toEqual(file);
  });
});

describe('start lights', () => {
  it('are on in a new profile, but not before resuming', () => {
    const form = newRaceForm();
    expect([form.lightsRace, form.lightsQualifying, form.lightsResume]).toEqual([
      'f1',
      'f1',
      'none',
    ]);
    expect(raceFileFrom(form).start_lights).toEqual({
      race: 'f1',
      qualifying: 'f1',
      resume: false,
      power: true,
      roll_out_s: 2,
      false_start: 'abort',
    });
  });

  it('are off without a start_lights section', () => {
    const form = raceFormFrom(raceFile);
    expect(form.startLights).toBe(false);
    expect(raceFileFrom(form).start_lights).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const lights: RaceFile['start_lights'][] = [
      {
        race: 'f1',
        qualifying: 'f1',
        resume: 'f1',
        power: true,
        roll_out_s: 2,
        false_start: 'abort',
      },
      {
        race: 'f1',
        qualifying: false,
        resume: false,
        power: false,
        roll_out_s: 0,
        false_start: 'report',
      },
      {
        race: 'le_mans',
        qualifying: 'drag_sportsman',
        resume: 'traffic_light',
        power: true,
        roll_out_s: 2,
        false_start: 'abort',
      },
      {
        race: 'race_control',
        qualifying: 'drag_pro',
        resume: false,
        power: true,
        roll_out_s: 1.5,
        false_start: 'report',
      },
    ];
    for (const start_lights of lights) {
      const file = { ...raceFile, start_lights };
      expect(raceFileFrom(raceFormFrom(file)).start_lights).toEqual(start_lights);
    }
  });

  it('read on and off as written before start modes as the five-light start and none', () => {
    const form = raceFormFrom({
      ...raceFile,
      start_lights: { race: true, qualifying: false, resume: true },
    });
    expect([form.lightsRace, form.lightsQualifying, form.lightsResume]).toEqual([
      'f1',
      'none',
      'f1',
    ]);
    expect(raceFileFrom(form).start_lights).toMatchObject({
      race: 'f1',
      qualifying: false,
      resume: 'f1',
    });
  });

  it('offer a Le Mans start only before a race', () => {
    expect(startModeChoices('race')).toEqual([
      'none',
      'f1',
      'traffic_light',
      'drag_sportsman',
      'drag_pro',
      'race_control',
      'le_mans',
    ]);
    for (const occasion of ['qualifying', 'resume'] as const) {
      expect(startModeChoices(occasion)).not.toContain('le_mans');
      expect(startModeChoices(occasion)).toHaveLength(6);
    }
  });

  it('fill in the defaults of missing fields', () => {
    const form = raceFormFrom({ ...raceFile, start_lights: {} });
    expect(raceFileFrom(form).start_lights).toEqual({
      race: 'f1',
      qualifying: 'f1',
      resume: 'f1',
      power: true,
      roll_out_s: 2,
      false_start: 'abort',
    });
  });

  it('refuse a grace time that is missing or negative', () => {
    const form = raceFormFrom({ ...raceFile, start_lights: {} });
    const keys = () => raceProblems(form).map((p) => p.key);
    expect(keys()).not.toContain('profiles.problem.lights_roll_out');
    for (const wrong of [null, -1]) {
      form.lightsRollOutS = wrong;
      expect(keys()).toContain('profiles.problem.lights_roll_out');
    }
  });
});

describe('penalties', () => {
  it('are left out while everything is as by default', () => {
    const form = raceFormFrom(raceFile);
    expect(form.penaltyCatalog).toEqual([]);
    expect(form.penaltyFalseStart).toBe('none');
    expect(raceFileFrom(form).penalties).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const penalties: RaceFile['penalties'] = {
      stop_and_go: { stand_s: 3, within_laps: 2, replacement_s: 15 },
      catalog: [
        { name: 'Pushing', penalty: { kind: 'time', time_s: 5 } },
        { name: 'Cutting', penalty: { kind: 'laps', laps: 1 } },
        { name: 'Unsafe release', penalty: { kind: 'stop_and_go' } },
        { name: 'Violence', penalty: { kind: 'disqualified' } },
      ],
      false_start: { kind: 'time', time_s: 10 },
      chaos: { kind: 'stop_and_go' },
    };
    expect(raceFileFrom(raceFormFrom({ ...raceFile, penalties })).penalties).toEqual(penalties);
  });

  it('fill in the stop-and-go defaults', () => {
    const form = raceFormFrom({ ...raceFile, penalties: { chaos: { kind: 'laps', laps: 1 } } });
    expect(raceFileFrom(form).penalties).toEqual({
      stop_and_go: { stand_s: 5, within_laps: 3, replacement_s: 20 },
      catalog: [],
      false_start: null,
      chaos: { kind: 'laps', laps: 1 },
    });
  });

  it('need names and amounts that take something', () => {
    const form = raceFormFrom(raceFile);
    form.penaltyCatalog = [
      { name: ' ', kind: 'stop_and_go', amount: null },
      { name: 'Cutting', kind: 'laps', amount: 0 },
    ];
    form.penaltyFalseStart = 'time';
    form.penaltyFalseStartAmount = 0;
    form.penaltyStandS = 0;
    form.penaltyWithinLaps = 1.5;
    expect(raceProblems(form).map((p) => p.key)).toEqual([
      'profiles.problem.penalty_stand',
      'profiles.problem.penalty_within',
      'profiles.problem.penalty_name',
      'profiles.problem.penalty_amount',
      'profiles.problem.penalty_amount',
    ]);
  });
});

describe('the ranking of a race', () => {
  it('is by distance unless the profile makes it a consistency race', () => {
    const form = raceFormFrom(raceFile);
    expect(form.ranking).toBe('distance');
    expect(newRaceForm().ranking).toBe('distance');
    expect(raceFileFrom(form)).not.toHaveProperty('ranking');
    form.ranking = 'consistency';
    expect(raceFileFrom(form).ranking).toBe('consistency');
    expect(raceFormFrom({ ...raceFile, ranking: 'consistency' }).ranking).toBe('consistency');
  });
});

describe('a knock-out race', () => {
  it('is a race format of its own without heats', () => {
    const form = raceFormFrom(raceFile);
    expect(raceFormat(form)).toBe(raceFile.mode.kind);
    expect(raceFileFrom(form)).not.toHaveProperty('knockout');
    form.ranking = 'consistency';
    chooseRaceFormat(form, 'knockout');
    expect(raceFormat(form)).toBe('knockout');
    const file = raceFileFrom(form);
    expect(file.knockout).toEqual({ every: { kind: 'laps', laps: 5 }, warn_laps: 1, warn_s: 30 });
    // It places by going out.
    expect(file).not.toHaveProperty('ranking');
    const again = raceFormFrom(file);
    expect(raceFormat(again)).toBe('knockout');
    chooseRaceFormat(again, 'time');
    expect(again.mode).toBe('time');
    expect(raceFileFrom(again)).not.toHaveProperty('knockout');
  });

  it('knocks out by time with its warning', () => {
    const form = raceFormFrom(raceFile);
    chooseRaceFormat(form, 'knockout');
    form.knockoutEvery = 'time';
    form.knockoutMin = 1.5;
    form.knockoutWarnS = 10;
    const file = raceFileFrom(form);
    expect(file.knockout).toEqual({
      every: { kind: 'time', duration_s: 90 },
      warn_laps: 1,
      warn_s: 10,
    });
    const again = raceFormFrom(file);
    expect([again.knockoutEvery, again.knockoutMin, again.knockoutWarnS]).toEqual([
      'time',
      1.5,
      10,
    ]);
  });

  it('needs no length of its own but sections and warnings that make sense', () => {
    const form = raceFormFrom(raceFile);
    chooseRaceFormat(form, 'knockout');
    form.laps = null;
    expect(raceProblems(form)).toEqual([]);
    form.knockoutLaps = 0;
    form.knockoutWarnLaps = 1.5;
    expect(raceProblems(form).map((p) => p.key)).toEqual([
      'profiles.problem.knockout_laps',
      'profiles.problem.knockout_warning',
    ]);
    form.knockoutEvery = 'time';
    form.knockoutMin = 0;
    form.knockoutWarnS = -1;
    expect(raceProblems(form).map((p) => p.key)).toEqual([
      'profiles.problem.knockout_time',
      'profiles.problem.knockout_warning',
    ]);
  });

  it('writes a length the service takes when the one hidden is empty', () => {
    const form = raceFormFrom(raceFile);
    form.mode = 'laps';
    form.laps = null;
    chooseRaceFormat(form, 'knockout');
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).mode).toEqual({ kind: 'laps', laps: 10 });
    form.mode = 'time';
    form.durationMin = 0;
    expect(raceFileFrom(form).mode).toEqual({ kind: 'time', duration_s: 300 });
    // One that is there stays.
    form.durationMin = 3;
    expect(raceFileFrom(form).mode).toEqual({ kind: 'time', duration_s: 180 });
  });

  it('writes a warning the service takes when the one hidden is not', () => {
    const form = raceFormFrom(raceFile);
    chooseRaceFormat(form, 'knockout');
    form.knockoutEvery = 'laps';
    form.knockoutWarnLaps = 2;
    form.knockoutWarnS = null;
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).knockout).toEqual({
      every: { kind: 'laps', laps: 5 },
      warn_laps: 2,
      warn_s: 30,
    });
    form.knockoutEvery = 'time';
    form.knockoutWarnLaps = 1.5;
    form.knockoutWarnS = 10;
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).knockout).toEqual({
      every: { kind: 'time', duration_s: 120 },
      warn_laps: 1,
      warn_s: 10,
    });
  });

  it('may be the final of a race in heats, which is then one heat', () => {
    const form = raceFormFrom(raceFile);
    chooseMeeting(form, 'heats_and_final');
    form.knockout = true;
    // The heats keep their length.
    expect(raceFormat(form)).toBe(raceFile.mode.kind);
    const file = raceFileFrom(form);
    expect(file.knockout?.every).toEqual({ kind: 'laps', laps: 5 });
    expect(file.mode).toEqual(raceFileFrom(raceFormFrom(raceFile)).mode);
    form.meetingFinalRotation = 'sequential';
    expect(raceProblems(form).map((p) => p.key)).toEqual([
      'profiles.problem.knockout_final_rotation',
    ]);
    // A rotation never knocks out.
    chooseMeeting(form, 'rotation');
    expect(raceFileFrom(form)).not.toHaveProperty('knockout');
    expect(raceProblems(form)).toEqual([]);
  });
});

describe('a pursuit start', () => {
  const lapRace: RaceFile = { ...raceFile, mode: { kind: 'laps', laps: 20 } };

  it('is left out unless chosen, and survives the form with its order and cap', () => {
    const form = raceFormFrom(lapRace);
    expect(form.pursuit).toBe(false);
    expect(newRaceForm().pursuit).toBe(false);
    expect(raceFileFrom(form)).not.toHaveProperty('pursuit');
    form.pursuit = true;
    expect(raceFileFrom(form).pursuit).toEqual({ order: 'pursuit', max_gap_s: 30 });
    form.pursuitOrder = 'handicap';
    form.pursuitMaxGapS = 12.5;
    const file = raceFileFrom(form);
    expect(file.pursuit).toEqual({ order: 'handicap', max_gap_s: 12.5 });
    const again = raceFormFrom(file);
    expect([again.pursuit, again.pursuitOrder, again.pursuitMaxGapS]).toEqual([
      true,
      'handicap',
      12.5,
    ]);
    expect(raceFileFrom(again)).toEqual(file);
    // The service's default cap when the file has none.
    const bare = raceFormFrom({ ...lapRace, pursuit: { order: 'pursuit' } });
    expect(bare.pursuitMaxGapS).toBe(30);
  });

  it('is only for a lap race of one run by distance, and kept for when it fits again', () => {
    const form = raceFormFrom(lapRace);
    form.pursuit = true;
    expect(pursuitAllowed(form)).toBe(true);
    const unfit: ((form: RaceForm) => void)[] = [
      (form) => chooseRaceFormat(form, 'time'),
      (form) => chooseRaceFormat(form, 'knockout'),
      (form) => (form.ranking = 'consistency'),
      (form) => chooseMeeting(form, 'rotation'),
      (form) => chooseMeeting(form, 'heats_and_final'),
      (form) => chooseMeeting(form, 'bracket'),
    ];
    for (const change of unfit) {
      const changed = raceFormFrom(raceFileFrom(form));
      change(changed);
      expect(pursuitAllowed(changed)).toBe(false);
      expect(raceFileFrom(changed)).not.toHaveProperty('pursuit');
      changed.pursuitMaxGapS = 0;
      expect(raceProblems(changed)).toEqual([]);
      expect(changed.pursuit).toBe(true);
    }
    const back = raceFormFrom(raceFileFrom(form));
    chooseRaceFormat(back, 'time');
    chooseRaceFormat(back, 'laps');
    expect(raceFileFrom(back).pursuit).toEqual({ order: 'pursuit', max_gap_s: 30 });
  });

  it('needs a cap above 0 and not too long', () => {
    const form = raceFormFrom(lapRace);
    form.pursuit = true;
    expect(raceProblems(form)).toEqual([]);
    for (const wrong of [null, 0, -1, PURSUIT_MAX_GAP_S + 0.1]) {
      form.pursuitMaxGapS = wrong;
      expect(raceProblems(form)).toEqual([
        { key: 'profiles.pursuit.problem.max_gap', params: { max: PURSUIT_MAX_GAP_S } },
      ]);
    }
    form.pursuitMaxGapS = PURSUIT_MAX_GAP_S;
    expect(raceProblems(form)).toEqual([]);
  });
});

describe('a tournament bracket', () => {
  it('is a format for more drivers than lanes, raced by distance without knock-outs', () => {
    const form = raceFormFrom(raceFile);
    form.ranking = 'consistency';
    form.knockout = true;
    chooseMeeting(form, 'bracket');
    expect(knocksOut(form)).toBe(false);
    const file = raceFileFrom(form);
    expect(file.meeting).toEqual({ format: 'bracket' });
    expect(file).not.toHaveProperty('knockout');
    expect(file).not.toHaveProperty('ranking');
    expect(raceFormFrom(file).meeting).toBe('bracket');
    expect(raceProblems(form)).toEqual([]);
  });
});

describe('a lane off at the finish', () => {
  it('is left out unless chosen', () => {
    const form = raceFormFrom(raceFile);
    expect(form.laneOffOn).toBe(false);
    expect(form.laneOffDelayS).toBe(2);
    expect(raceFileFrom(form)).not.toHaveProperty('lane_off_at_finish');
    form.laneOffOn = true;
    expect(raceFileFrom(form).lane_off_at_finish).toEqual({ delay_s: 2 });
  });

  it('survives the form unchanged', () => {
    for (const delay_s of [0, 2.5, 60]) {
      const form = raceFormFrom({ ...raceFile, lane_off_at_finish: { delay_s } });
      expect(form.laneOffOn).toBe(true);
      expect(raceProblems(form)).toEqual([]);
      expect(raceFileFrom(form).lane_off_at_finish).toEqual({ delay_s });
    }
    const byDefault = raceFormFrom({ ...raceFile, lane_off_at_finish: {} });
    expect(raceFileFrom(byDefault).lane_off_at_finish).toEqual({ delay_s: 2 });
  });

  it('needs a delay from 0 to 60 seconds', () => {
    const form = raceFormFrom(raceFile);
    form.laneOffDelayS = null;
    expect(raceProblems(form)).toEqual([]);
    form.laneOffOn = true;
    for (const wrong of [null, -1, 60.1, Number.NaN]) {
      form.laneOffDelayS = wrong;
      expect(raceProblems(form)).toEqual([
        { key: 'profiles.problem.lane_off_delay', params: { max: 60 } },
      ]);
    }
  });
});

describe('bouncing sensors', () => {
  it('are watched by the default rule unless the track profile says otherwise', () => {
    const form = trackFormFrom(trackFile);
    expect([form.bounceRejections, form.bounceLaps]).toEqual([2, 5]);
    expect(trackFileFrom(form)).not.toHaveProperty('sensor_bounce');
    expect(trackFileFrom(newTrackForm())).not.toHaveProperty('sensor_bounce');
    form.bounceLaps = 8;
    expect(trackFileFrom(form).sensor_bounce).toEqual({ rejections: 2, laps: 8 });
  });

  it('survive the form unchanged', () => {
    const file = { ...trackFile, sensor_bounce: { rejections: 0, laps: 100 } };
    const form = trackFormFrom(file);
    expect(trackProblems(form)).toEqual([]);
    expect(trackFileFrom(form).sensor_bounce).toEqual({ rejections: 0, laps: 100 });
    const partly = trackFormFrom({ ...trackFile, sensor_bounce: { laps: 3 } });
    expect(trackFileFrom(partly).sensor_bounce).toEqual({ rejections: 2, laps: 3 });
    expect(trackFormFrom({ ...trackFile, sensor_bounce: null }).bounceLaps).toBe(5);
  });

  it('need whole numbers in the range of the schema', () => {
    const props = trackSchema.properties.sensor_bounce.oneOf[1].properties!;
    expect([props.rejections.maximum, props.laps.maximum]).toEqual([MAX_BOUNCE, MAX_BOUNCE]);
    const form = trackFormFrom(trackFile);
    for (const wrong of [null, -1, 1.5, 101, Number.NaN]) {
      form.bounceRejections = wrong;
      expect(trackProblems(form)).toEqual([
        { key: 'profiles.problem.bounce_rejections', params: { max: MAX_BOUNCE } },
      ]);
    }
    form.bounceRejections = 0;
    for (const wrong of [null, 0, 2.5, 101]) {
      form.bounceLaps = wrong;
      expect(trackProblems(form)).toEqual([
        { key: 'profiles.problem.bounce_laps', params: { max: MAX_BOUNCE } },
      ]);
    }
  });

  it('are noticed unless the race profile turns it off', () => {
    const form = raceFormFrom(raceFile);
    expect(form.bounceNotice).toBe(true);
    expect(newRaceForm().bounceNotice).toBe(true);
    expect(raceFileFrom(form)).not.toHaveProperty('sensor_bounce_notice');
    form.bounceNotice = false;
    expect(raceFileFrom(form).sensor_bounce_notice).toBe(false);
    const off = raceFormFrom({ ...raceFile, sensor_bounce_notice: false });
    expect(off.bounceNotice).toBe(false);
  });
});

describe('driver changes', () => {
  it('are left out while nothing is planned', () => {
    const form = raceFormFrom(raceFile);
    expect(form.changePlanOn).toBe(false);
    expect(raceFileFrom(form).driver_changes).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const driver_changes: RaceFile['driver_changes'] = { plan: { every_s: 900, warn_s: 30 } };
    const form = raceFormFrom({ ...raceFile, driver_changes });
    expect(form.changeEveryMin).toBe(15);
    expect(raceFileFrom(form).driver_changes).toEqual(driver_changes);
    const warnDefault = raceFormFrom({ ...raceFile, driver_changes: { plan: { every_s: 600 } } });
    expect(raceFileFrom(warnDefault).driver_changes).toEqual({
      plan: { every_s: 600, warn_s: 60 },
    });
  });

  it('keep the procedure and the rules', () => {
    const driver_changes: RaceFile['driver_changes'] = {
      procedure: { kind: 'power_off', off_s: 4 },
      min_changes: { changes: 2, then: { kind: 'warn' } },
      max_stint: {
        stint_s: 1_200,
        then: { kind: 'penalty', penalty: { kind: 'time', time_s: 30 } },
      },
      min_share: { percent: 25, then: { kind: 'penalty', penalty: { kind: 'disqualified' } } },
    };
    const form = raceFormFrom({ ...raceFile, driver_changes });
    expect(form.changeMaxStint).toEqual({ on: true, limit: 20, then: 'time', amount: 30 });
    expect(raceProblems(form)).toEqual([]);
    expect(raceFileFrom(form).driver_changes).toEqual(driver_changes);
    const pit: RaceFile['driver_changes'] = {
      plan: { every_s: 600, warn_s: 60 },
      procedure: { kind: 'pit' },
    };
    expect(raceFileFrom(raceFormFrom({ ...raceFile, driver_changes: pit })).driver_changes).toEqual(
      pit,
    );
  });

  it('need valid limits for the rules', () => {
    const form = raceFormFrom(raceFile);
    form.changeMinShare = { on: true, limit: 101, then: 'warn', amount: null };
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.change_rules' }]);
    form.changeMinShare.limit = 50;
    form.changeProcedure = 'power_off';
    form.changeOffS = 0;
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.change_rules' }]);
    form.changeOffS = 3;
    form.changeMinChanges = { on: true, limit: 2, then: 'laps', amount: 0 };
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.change_rules' }]);
    form.changeMinChanges.amount = 1;
    expect(raceProblems(form)).toEqual([]);
  });

  it('need an interval longer than the warning', () => {
    const form = raceFormFrom(raceFile);
    form.changePlanOn = true;
    expect(raceProblems(form)).toEqual([]);
    form.changeEveryMin = 1;
    form.changeWarnS = 60;
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.change_plan' }]);
    form.changeWarnS = 0;
    expect(raceProblems(form)).toEqual([]);
    form.changeEveryMin = 0;
    expect(raceProblems(form)).toEqual([{ key: 'profiles.problem.change_plan' }]);
  });
});

describe('pit stops', () => {
  it('are left out while everything is as by default', () => {
    const form = raceFormFrom(raceFile);
    expect(form.pitMinStandS).toBe(1);
    expect(form.pitMaxOn).toBe(false);
    expect(form.pitMinOn).toBe(false);
    expect(raceFileFrom(form).pit_stops).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    const pit_stops: RaceFile['pit_stops'] = {
      min_stand_s: 2.5,
      max: { stops: 3, then: { kind: 'penalty', penalty: { kind: 'time', time_s: 10 } } },
      min: { stops: 1, penalty: { kind: 'disqualified' } },
    };
    expect(raceFileFrom(raceFormFrom({ ...raceFile, pit_stops })).pit_stops).toEqual(pit_stops);
    const noRefuel: RaceFile['pit_stops'] = {
      min_stand_s: 1,
      max: { stops: 2, then: { kind: 'no_refuel' } },
    };
    expect(raceFileFrom(raceFormFrom({ ...raceFile, pit_stops: noRefuel })).pit_stops).toEqual(
      noRefuel,
    );
  });

  it('need whole numbers, a minimum stand and no more required than allowed', () => {
    const form = raceFormFrom(raceFile);
    form.pitMinStandS = 0;
    form.pitMaxOn = true;
    form.pitMax = 1;
    form.pitMaxThen = 'laps';
    form.pitMaxAmount = 0;
    form.pitMinOn = true;
    form.pitMin = 2;
    expect(raceProblems(form).map((p) => p.key)).toEqual([
      'profiles.problem.pit_stand',
      'profiles.problem.penalty_amount',
      'profiles.problem.pit_min_above_max',
    ]);
    form.pitMinStandS = 1;
    form.pitMaxAmount = 1;
    form.pitMin = 0.5;
    expect(raceProblems(form).map((p) => p.key)).toEqual(['profiles.problem.pit_count']);
  });
});

describe('refuel points', () => {
  const refuelFile: TrackFile = {
    ...wiredFile,
    lanes: [
      {
        ...wiredFile.lanes[0],
        refuel: { kind: 'sensor', sensor: { device: 'due', input: 9, active: 'low' } },
      },
      {
        ...wiredFile.lanes[1],
        refuel: {
          kind: 'zone',
          entry: { device: 'due', input: 10, active: 'low' },
          exit: { device: 'due', input: 11, active: 'high' },
        },
      },
    ],
  };

  it('are start/finish without a refuel section', () => {
    const form = trackFormFrom(wiredFile);
    expect(form.lanes[0].refuel).toBe('start_finish');
    expect(trackFileFrom(form).lanes[0].refuel).toBeUndefined();
    expect(
      trackFormFrom({
        ...wiredFile,
        lanes: [{ ...wiredFile.lanes[0], refuel: { kind: 'start_finish' } }],
      }).lanes[0].refuel,
    ).toBe('start_finish');
  });

  it('survive the form unchanged', () => {
    expect(trackFileFrom(trackFormFrom(refuelFile))).toEqual(refuelFile);
    const none: TrackFile = {
      ...wiredFile,
      lanes: [{ ...wiredFile.lanes[0], refuel: { kind: 'none' } }],
    };
    expect(trackFileFrom(trackFormFrom(none))).toEqual(none);
  });

  it('write only the inputs of the chosen kind, keeping the others for switching back', () => {
    const form = trackFormFrom(refuelFile);
    form.lanes[1].refuel = 'sensor';
    form.lanes[1].refuelSensor.number = 12;
    expect(trackFileFrom(form).lanes[1].refuel).toEqual({
      kind: 'sensor',
      sensor: { device: 'due', input: 12, active: 'low' },
    });
    form.lanes[1].refuel = 'zone';
    expect(trackFileFrom(form).lanes[1].refuel).toEqual(refuelFile.lanes[1].refuel);
  });

  it('need their inputs with the legacy controller, each used once', () => {
    const form = trackFormFrom(refuelFile);
    form.lanes[0].refuelSensor.number = null;
    form.lanes[1].refuelExit.number = 10;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.problem.refuel_inputs', params: { number: 1 } },
      { key: 'profiles.occupancy.problem.input_twice', params: { device: 'Due', input: 10 } },
    ]);
    form.devices[0].kind = 'simulator';
    form.lanes[1].refuelExit.number = null;
    expect(trackProblems(form)).toEqual([]);
  });
});

describe('timing points and speed traps', () => {
  const timedFile: TrackFile = {
    ...wiredFile,
    lanes: [
      {
        ...wiredFile.lanes[0],
        timing_points: [{ sensor: { device: 'due', input: 9, active: 'low' } }],
        speed_trap: {
          kind: 'sensors',
          entry: { device: 'due', input: 10, active: 'low' },
          exit: { device: 'due', input: 11, active: 'high' },
          distance_cm: 40,
        },
      },
      {
        ...wiredFile.lanes[1],
        timing_points: [{ sensor: { device: 'due', input: 12, active: 'low' } }],
        speed_trap: { kind: 'sector', sector: 2, length_cm: 350 },
      },
    ],
  };

  it('are none without their sections', () => {
    const form = trackFormFrom(wiredFile);
    expect(form.lanes[0].timingPoints).toEqual([]);
    expect(form.lanes[0].trap).toBe('none');
    const lane = trackFileFrom(form).lanes[0];
    expect(lane.timing_points).toBeUndefined();
    expect(lane.speed_trap).toBeUndefined();
  });

  it('survive the form unchanged', () => {
    expect(trackFileFrom(trackFormFrom(timedFile))).toEqual(timedFile);
  });

  it('write only the trap of the chosen kind, keeping the other for switching back', () => {
    const form = trackFormFrom(timedFile);
    form.lanes[0].trap = 'sector';
    form.lanes[0].trapSector = 1;
    form.lanes[0].trapLengthCm = 120;
    expect(trackFileFrom(form).lanes[0].speed_trap).toEqual({
      kind: 'sector',
      sector: 1,
      length_cm: 120,
    });
    form.lanes[0].trap = 'sensors';
    expect(trackFileFrom(form).lanes[0].speed_trap).toEqual(timedFile.lanes[0].speed_trap);
    form.lanes[0].trap = 'none';
    expect(trackFileFrom(form).lanes[0].speed_trap).toBeUndefined();
  });

  it('add and remove timing points, at most 8 per lane', () => {
    let form = trackFormFrom(wiredFile);
    for (let i = 0; i < 10; i++) form = addTimingPoint(form, 1);
    expect(form.lanes[1].timingPoints).toHaveLength(8);
    expect(form.lanes[0].timingPoints).toHaveLength(0);
    form = removeTimingPoint(form, 1, 0);
    expect(form.lanes[1].timingPoints).toHaveLength(7);
  });

  it('need their inputs with the legacy controller, each used once, and sensible numbers', () => {
    const form = trackFormFrom(timedFile);
    form.lanes[0].timingPoints[0].number = null;
    form.lanes[0].trapExit.number = 12;
    form.lanes[0].trapDistanceCm = 0;
    form.lanes[1].trapSector = 3;
    form.lanes[1].trapLengthCm = null;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.problem.timing_inputs', params: { number: 1 } },
      { key: 'profiles.problem.trap_distance', params: { number: 1 } },
      { key: 'profiles.problem.trap_sector', params: { number: 2, max: 2 } },
      { key: 'profiles.problem.trap_length', params: { number: 2 } },
      { key: 'profiles.occupancy.problem.input_twice', params: { device: 'Due', input: 12 } },
    ]);
    form.devices[0].kind = 'simulator';
    form.lanes[0].timingPoints[0].number = 9;
    form.lanes[0].trapExit.number = null;
    form.lanes[0].trapDistanceCm = 40;
    form.lanes[1].trapSector = 2;
    form.lanes[1].trapLengthCm = 350;
    expect(trackProblems(form)).toEqual([]);
  });

  it('time a sector only on a lane with timing points', () => {
    const form = trackFormFrom(timedFile);
    form.lanes[1].timingPoints = [];
    form.lanes[1].trapSector = 1;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.problem.trap_points', params: { number: 2 } },
    ]);
  });
});

describe('an LED light', () => {
  function withLeds(): TrackForm {
    const form = { ...newTrackForm(), name: 'Lit' };
    const leds = { ...newDeviceForm('leds', 'LED bar', 'adalight'), port: 'COM3' };
    return { ...form, devices: [...form.devices, { ...leds, onFailure: 'warn' }] };
  }

  it('is a device with one start light, written and read back', () => {
    const form = withLeds();
    expect(trackProblems(form)).toEqual([]);
    expect(trackLights(form)).toMatchObject([{ number: 1, index: 0, light: null }]);
    const file = trackFileFrom(form);
    expect(file.devices[1]).toMatchObject({
      on_failure: 'warn',
      connection: { kind: 'adalight', port: 'COM3' },
      start_lights: [{ kind: 'leds', shape: { kind: 'strip', leds: 50 }, brightness: 50 }],
    });
    expect(file.devices[1].connection).toEqual({ kind: 'adalight', port: 'COM3' });
    expect(trackFormFrom(file)).toEqual(form);
    form.devices[1].baud = 921600;
    form.devices[1].switchWled = true;
    const fast = trackFileFrom(form);
    expect(fast.devices[1].connection).toMatchObject({ baud: 921600, switch_wled: true });
    expect(trackFormFrom(fast)).toEqual(form);
  });

  it('is no main device and has no pins', () => {
    const form = withLeds();
    form.lanes[0].power = { device: 'leds', number: 1, level: 'high' };
    form.lanes[1].sensor = { device: 'leds', number: 1, level: 'low' };
    form.devices[0].main = false;
    form.devices[1].main = true;
    expect(trackProblems(form).map((problem) => problem.key)).toEqual(
      expect.arrayContaining([
        'profiles.devices.problem.main_clock',
        'profiles.devices.problem.no_pins',
      ]),
    );
    expect(
      trackProblems(form).filter((p) => p.key === 'profiles.devices.problem.no_pins'),
    ).toHaveLength(1);
  });

  it('needs a port, a size, an LED, a brightness and a speed WLED knows', () => {
    const keys = (change: (device: TrackForm['devices'][number]) => void) => {
      const form = withLeds();
      change(form.devices[1]);
      return trackProblems(form).map((problem) => problem.key);
    };
    expect(keys((device) => (device.port = ' '))).toEqual(['profiles.devices.problem.port']);
    expect(keys((device) => (device.ledLight.leds = 1025))).toEqual([
      'profiles.lights.problem.leds',
    ]);
    expect(
      keys(
        (device) => (device.ledLight.lamps = { red: [[], []], ambers: [], green: [], yellow: [] }),
      ),
    ).toEqual(['profiles.lights.problem.no_led']);
    expect(keys((device) => (device.ledLight.brightness = 0))).toEqual([
      'profiles.lights.problem.brightness',
    ]);
    expect(
      keys((device) => {
        device.baud = 2000000;
        device.switchWled = true;
      }),
    ).toEqual(['profiles.devices.problem.wled_baud']);
  });

  it('has the start lights tab, but no chaos buttons', () => {
    expect(trackTabs(withLeds())).toEqual(['general', 'devices', 'lanes', 'lights']);
  });
});

describe('trackTabs', () => {
  it('leaves out chaos buttons and start lights with only the simulator', () => {
    expect(trackTabs(newTrackForm())).toEqual(['general', 'devices', 'lanes']);
  });

  it('has every tab once any device has pins to wire', () => {
    const form = newTrackForm();
    const relays = newDeviceForm('relays', 'Relays', 'osrp_tcp');
    expect(trackTabs({ devices: [...form.devices, relays] })).toEqual([
      'general',
      'devices',
      'lanes',
      'chaos',
      'lights',
    ]);
  });
});

describe('laneRows', () => {
  it('shows only the rows some lane needs', () => {
    const form = newTrackForm();
    expect(laneRows(form.lanes)).toEqual({
      refuelSensor: false,
      refuelZone: false,
      trapSensors: false,
      trapSector: false,
      timingPoints: 0,
    });
  });

  it('shows a row as soon as one lane needs it', () => {
    let form = addTimingPoint(addTimingPoint(newTrackForm(), 1), 1);
    form.lanes[0].refuel = 'zone';
    form.lanes[1].refuel = 'sensor';
    form.lanes[0].trap = 'sector';
    form.lanes[1].trap = 'sensors';
    expect(laneRows(form.lanes)).toEqual({
      refuelSensor: true,
      refuelZone: true,
      trapSensors: true,
      trapSector: true,
      timingPoints: 2,
    });
  });
});

describe('RACE_TABS', () => {
  it('has nine tabs in order', () => {
    expect(RACE_TABS).toEqual([
      'general',
      'race',
      'practice',
      'meeting',
      'fuel',
      'rain',
      'lights',
      'penalties',
      'changes',
    ]);
  });
});
