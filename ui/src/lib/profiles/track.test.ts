import { describe, expect, it } from 'vitest';
import trackSchema from '../../../../schemas/slotpilot.track.v2.schema.json';
import fullExample from '../../../../schemas/examples/track.v2.full.json';
import minimalExample from '../../../../schemas/examples/track.v2.minimal.json';
import {
  addStartLight,
  buttonDevice,
  MAX_INPUT,
  MAX_OUTPUT,
  MAX_START_LIGHTS,
  newDeviceForm,
  RED_LIGHTS,
  trackLights,
  type DeviceFile,
} from './devices';
import { translate } from '../i18n';
import { newRaceForm, raceFileFrom, raceFormFrom } from './race';
import { blocking } from './shared';
import {
  addButton,
  addLane,
  addTimingPoint,
  CARRERA_CU_LANES,
  laneRows,
  MAX_BOUNCE,
  MAX_MARKS_PER_LAP,
  MAX_LANES,
  maxLanes,
  maxTimingPoints,
  newTrackForm,
  onControlUnit,
  pinHasLevel,
  refuelKinds,
  speedTrapKinds,
  removeButton,
  START_HOLD_DEFAULT_S,
  START_HOLD_MAX_S,
  START_HOLD_MIN_S,
  removeLane,
  removeTimingPoint,
  SIMULATOR_LANES,
  trackFileFrom,
  trackFormFrom,
  trackProblems,
  trackTabs,
  type TrackFile,
  type TrackForm,
} from './track';
import {
  chaosButton,
  simulator,
  trackFile,
  raceFile,
  due,
  olderWiredFile,
  wiredFile,
} from './testFiles';

/** The device and number of each input the form is warned of for having
 * several purposes. */
const shared = (form: TrackForm) =>
  trackProblems(form)
    .filter(({ key }) => key === 'profiles.occupancy.warning.input_shared')
    .map(({ params }) => [params?.device, params?.input]);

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
    form.devices.push({ ...newDeviceForm('box', 'Box', 'cockpitxp_usb_box'), main: true });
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

const on = (connection: DeviceFile['connection']): TrackFile => ({
  ...wiredFile,
  devices: [{ ...due, connection }],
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

  it('needs a port and a sensor on every lane for the Cockpit-XP controller', () => {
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
    form.buttons[1].number = NaN;
    expect(trackProblems(form)).toEqual([{ key: 'profiles.problem.pin_name' }]);
    form.devices[0].kind = 'simulator';
    expect(trackProblems(form)).toEqual([{ key: 'profiles.problem.pin_name' }]);
  });

  it('says what to do about a pin name while the pins of its OSRP device are unknown', () => {
    const form = trackFormFrom(on({ kind: 'osrp_serial', port: '/dev/ttyACM0' }));
    form.lanes[0].sensor.number = NaN;
    form.lanes[1].sensor.number = NaN;
    const device = form.devices[0];
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.problem.pin_names_unknown', params: { device: device.name } },
    ]);
    // Once they are known, the name is wrong.
    const pins = [{ number: 4, label: 'DI1', input: true, output: true }];
    expect(blocking(trackProblems(form, { [device.id]: { pins, seen: 'today' } }))).toEqual([
      { key: 'profiles.problem.pin_name' },
    ]);
  });

  it('warns of pins the device lacked when last seen, without keeping it from being saved', () => {
    const form = trackFormFrom(on({ kind: 'cockpitxp_usb_box' }));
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
    // A pin missing that is used twice is missing once; one out of range is
    // an error, not a warning.
    form.buttons[2].number = 7;
    form.lanes[1].sensor.number = 40;
    const problems = trackProblems(form, seen);
    expect(blocking(problems)).toEqual([
      { key: 'profiles.devices.problem.lane_input', params: { number: 2, device: 'Due', max: 16 } },
    ]);
    expect(problems.filter((problem) => problem.warning)).toEqual([
      expect.objectContaining({ key: 'profiles.occupancy.warning.input_shared' }),
      warnings[0],
      warnings[2],
    ]);
  });

  it('reads and writes the USB box with its box number', () => {
    const onBox = on({ kind: 'cockpitxp_usb_box', box_number: 2 });
    const form = trackFormFrom(onBox);
    expect(form.devices[0].kind).toBe('cockpitxp_usb_box');
    expect(form.devices[0].boxNumber).toBe(2);
    expect(trackFileFrom(form)).toEqual(onBox);
    // Without a box number: the only box plugged in, written without one.
    const any = on({ kind: 'cockpitxp_usb_box' });
    expect(trackFormFrom(any).devices[0].boxNumber).toBeNull();
    expect(trackFileFrom(trackFormFrom(any))).toEqual(any);
    // The port is kept for switching back, and the box number the other way.
    const cockpitXp = trackFormFrom(wiredFile);
    expect(cockpitXp.devices[0].boxNumber).toBeNull();
    cockpitXp.devices[0].kind = 'cockpitxp_usb_box';
    expect(trackFileFrom(cockpitXp).devices[0].connection).toEqual({ kind: 'cockpitxp_usb_box' });
    cockpitXp.devices[0].kind = 'cockpitxp_arduino_due';
    expect(trackFileFrom(cockpitXp).devices[0].connection).toEqual(due.connection);
  });

  it('needs a box number from 1 to 255 if any, a sensor on every lane and pins up to 16 for the USB box', () => {
    const form = trackFormFrom(on({ kind: 'cockpitxp_usb_box', box_number: 1 }));
    const device = form.devices[0];
    expect(trackProblems(form)).toEqual([]);
    device.boxNumber = null;
    expect(trackProblems(form)).toEqual([]);
    device.boxNumber = 0;
    form.lanes[1].sensor.number = null;
    form.lanes[0].sensor.number = 17;
    form.lanes[0].power.number = 16;
    form.buttons[1].number = 20;
    const params = { device: 'Due' };
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.box_number', params },
      { key: 'profiles.problem.sensor', params: { number: 2 } },
      { key: 'profiles.devices.problem.lane_input', params: { number: 1, device: 'Due', max: 16 } },
      {
        key: 'profiles.devices.problem.button_input',
        params: { number: 2, device: 'Due', max: 16 },
      },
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
    // The Cockpit-XP Arduino Due has no output above 16 and no input above 64.
    device.port = 'COM4';
    device.kind = 'cockpitxp_arduino_due';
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
    expect(trackSchema.$defs.button.properties.input.maximum).toBe(MAX_INPUT);
    expect(trackSchema.$defs.button.properties.lane.maximum).toBe(MAX_LANES);
    expect(trackSchema.$defs.output.properties.output.maximum).toBe(MAX_OUTPUT);
    expect(trackSchema.$defs.lampOutput.properties.output.maximum).toBe(MAX_OUTPUT);
    expect(trackSchema.$defs.startLightOutputs.properties.red.maxItems).toBe(RED_LIGHTS);
  });

  it('reads and writes an OSRP device over Bluetooth LE by its uid', () => {
    const ble = on({ kind: 'osrp_ble', uid: '7C1F' });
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

  it('reads the buttons of older files into the one list and writes it', () => {
    const form = trackFormFrom(olderWiredFile);
    expect(form.buttons.map((b) => [b.number, b.action, b.lane, b.switch])).toEqual([
      [3, 'chaos', 1, false],
      [7, 'chaos', null, false],
      [8, 'chaos', null, true],
    ]);
    const written = trackFileFrom(form);
    expect(written).toEqual(wiredFile);
    expect(written.lanes[0]).not.toHaveProperty('chaos_button');
    expect(written).not.toHaveProperty('chaos_buttons');
    // Start buttons of before, too, after the chaos buttons.
    const starts = trackFormFrom({
      ...olderWiredFile,
      start_buttons: [{ device: 'due', input: 14, active: 'low' }],
    });
    expect(trackFileFrom(starts).buttons?.[3]).toEqual({
      device: 'due',
      input: 14,
      active: 'low',
      action: 'start',
    });
    expect(trackFileFrom(starts)).not.toHaveProperty('start_buttons');
  });

  it('keeps whether a chaos input is a button or a switch, and its lane', () => {
    const form = trackFormFrom(wiredFile);
    expect(form.buttons.map((button) => button.switch)).toEqual([false, false, true]);
    form.buttons[0].switch = true;
    form.buttons[1].lane = 2;
    expect(trackFileFrom(form).buttons?.slice(0, 2)).toEqual([
      { device: 'due', input: 3, active: 'low', kind: 'switch', action: 'chaos', lane: 1 },
      { device: 'due', input: 7, active: 'low', action: 'chaos', lane: 2 },
    ]);
  });

  it('adds and removes buttons, leaving those not wired out', () => {
    let form = trackFormFrom(trackFile);
    expect(form.buttons).toEqual([]);
    form = addButton(form);
    form = addButton(form);
    expect(form.buttons[0]).toEqual({ ...chaosButton('sim', 0, null), number: null });
    form.buttons[0].number = 5;
    expect(trackFileFrom(form).buttons).toEqual([
      { device: 'sim', input: 5, active: 'low', action: 'chaos' },
    ]);
    form = removeButton(form, 0);
    form = removeButton(form, 0);
    expect(form.buttons).toEqual([]);
    expect(trackFileFrom(form)).not.toHaveProperty('buttons');
  });

  it('writes a start button as a button of no lane', () => {
    let form = addButton(trackFormFrom(wiredFile));
    const start = form.buttons[3];
    start.number = 14;
    // Kept from when it was a chaos switch of lane 2, for switching back.
    start.switch = true;
    start.lane = 2;
    start.action = 'start';
    expect(trackFileFrom(form).buttons?.[3]).toEqual({
      device: 'due',
      input: 14,
      active: 'low',
      action: 'start',
    });
    expect(trackProblems(form)).toEqual([]);
    start.action = 'chaos';
    expect(trackFileFrom(form).buttons?.[3]).toMatchObject({ kind: 'switch', lane: 2 });
    form = removeButton(form, 3);
    expect(form.buttons).toHaveLength(3);
  });

  it('writes a ready button as a button of its lane, which it needs', () => {
    let form = addButton(trackFormFrom(wiredFile));
    const ready = form.buttons[3];
    ready.number = 14;
    // Kept from when it was a chaos switch, for switching back.
    ready.switch = true;
    ready.lane = 2;
    ready.action = 'ready';
    expect(trackFileFrom(form).buttons?.[3]).toEqual({
      device: 'due',
      input: 14,
      active: 'low',
      action: 'ready',
      lane: 2,
    });
    expect(trackFormFrom(trackFileFrom(form)).buttons[3]).toMatchObject({
      action: 'ready',
      lane: 2,
    });
    expect(trackProblems(form)).toEqual([]);
    ready.lane = null;
    expect(trackProblems(form)).toContainEqual({
      key: 'profiles.problem.ready_lane',
      params: { number: 4 },
    });
    ready.lane = 2;
    form = removeLane(form, 1);
    expect(form.buttons.map((button) => button.action)).toEqual(['chaos', 'chaos', 'chaos']);
  });

  it('warns of a start button on the input of another and keeps it in its device', () => {
    const form = addButton(trackFormFrom(wiredFile));
    form.buttons[3].action = 'start';
    form.buttons[3].number = 7;
    expect(shared(form)).toEqual([['Due', 7]]);
    expect(blocking(trackProblems(form))).toEqual([]);
    form.buttons[3].number = MAX_INPUT + 1;
    expect(trackProblems(form)).toContainEqual({
      key: 'profiles.devices.problem.button_input',
      params: { number: 4, device: 'Due', max: 64 },
    });
  });

  it('takes a removed lane’s chaos buttons with it and keeps the others’ lanes', () => {
    let form = addLane(trackFormFrom(wiredFile));
    form.buttons.push(chaosButton('due', 9, 2), chaosButton('due', 10, 3));
    form = removeLane(form, 1);
    expect(form.buttons.map((b) => [b.number, b.lane])).toEqual([
      [3, 1],
      [7, null],
      [8, null],
      [10, 2],
    ]);
    form = removeLane(form, 0);
    expect(form.buttons.map((b) => [b.number, b.lane])).toEqual([
      [7, null],
      [8, null],
      [10, 1],
    ]);
  });

  it('keeps the hold of the start buttons within the limits, leaving out the default', () => {
    expect(START_HOLD_DEFAULT_S).toBe(1);
    const form = trackFormFrom(wiredFile);
    expect(form.startHoldS).toBe(START_HOLD_DEFAULT_S);
    expect(trackFileFrom(form).start_button_hold_s).toBeUndefined();
    form.startHoldS = 2.5;
    expect(trackFileFrom(form).start_button_hold_s).toBe(2.5);
    expect(trackFormFrom(trackFileFrom(form)).startHoldS).toBe(2.5);
    expect(trackProblems(form)).toEqual([]);
    for (const wrong of [null, START_HOLD_MIN_S - 0.1, START_HOLD_MAX_S + 0.1]) {
      form.startHoldS = wrong;
      expect(trackProblems(form).map((p) => p.key)).toContain('profiles.problem.start_hold');
    }
  });

  it('checks the inputs of chaos buttons too', () => {
    const form = trackFormFrom(wiredFile);
    form.buttons[1].number = 2;
    expect(shared(form)).toEqual([['Due', 2]]);
    expect(blocking(trackProblems(form))).toEqual([]);
    form.buttons[1].number = 99;
    expect(trackProblems(form)).toEqual([
      {
        key: 'profiles.devices.problem.button_input',
        params: { number: 2, device: 'Due', max: 64 },
      },
    ]);
  });

  it('warns of an input with several purposes, naming them, and lets it be saved', () => {
    const form = trackFormFrom(wiredFile);
    form.lanes[0].refuel = 'zone';
    form.lanes[0].refuelEntry = { device: 'due', number: 9, level: 'low' };
    form.lanes[0].refuelExit = { ...form.lanes[0].sensor };
    form.lanes[0].timingPoints = [{ ...form.lanes[0].sensor }];
    const problems = trackProblems(form);
    expect(blocking(problems)).toEqual([]);
    expect(problems.map(({ key, params }) => translate('en', key, params))).toEqual([
      'Due: input 1 is used for several things (Lane 1: start/finish sensor, ' +
        'Lane 1: refuel zone exit, Lane 1: timing point 1). ' +
        'That is allowed; check that it is meant.',
    ]);
    expect(trackFormFrom(trackFileFrom(form)).lanes[0].refuelExit.number).toBe(1);
  });

  it('checks the numbers', () => {
    const form = trackFormFrom(wiredFile);
    form.lanes[0].sensor.number = 0;
    form.lanes[0].power.number = 17;
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.devices.problem.lane_input', params: { number: 1, device: 'Due', max: 64 } },
      {
        key: 'profiles.devices.problem.lane_output',
        params: { number: 1, device: 'Due', max: 16 },
      },
    ]);
  });
});

describe('the marks per lap', () => {
  it('are left out unless the track profile says how many there are', () => {
    const form = trackFormFrom(trackFile);
    expect(form.marksPerLap).toBeNull();
    expect(newTrackForm().marksPerLap).toBeNull();
    expect(trackProblems(form)).toEqual([]);
    expect(trackFileFrom(form)).not.toHaveProperty('marks_per_lap');
    form.marksPerLap = 120;
    expect(trackFileFrom(form).marks_per_lap).toBe(120);
    expect(trackFormFrom(trackFileFrom(form)).marksPerLap).toBe(120);
  });

  it('are a whole number in the range of the schema', () => {
    const { minimum, maximum } = trackSchema.properties.marks_per_lap;
    expect([minimum, maximum]).toEqual([1, MAX_MARKS_PER_LAP]);
    const form = trackFormFrom(trackFile);
    for (const wrong of [0, -5, 12.5, maximum + 1, Number.NaN]) {
      form.marksPerLap = wrong;
      expect(trackProblems(form).map((problem) => problem.key)).toEqual([
        'profiles.problem.marks_per_lap',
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

describe('starting when everyone is ready', () => {
  it('is off unless the race profile turns it on', () => {
    const form = raceFormFrom(raceFile);
    expect(form.startWhenReady).toBe(false);
    expect(newRaceForm().startWhenReady).toBe(false);
    expect(raceFileFrom(form)).not.toHaveProperty('start_when_ready');
    form.startWhenReady = true;
    expect(raceFileFrom(form).start_when_ready).toBe(true);
    expect(raceFormFrom(raceFileFrom(form)).startWhenReady).toBe(true);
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

  it('need their inputs with the Cockpit-XP controller', () => {
    const form = trackFormFrom(refuelFile);
    form.lanes[0].refuelSensor.number = null;
    form.lanes[1].refuelExit.number = 10;
    expect(blocking(trackProblems(form))).toEqual([
      { key: 'profiles.problem.refuel_inputs', params: { number: 1 } },
    ]);
    expect(shared(form)).toEqual([['Due', 10]]);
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

  it('need their inputs with the Cockpit-XP controller and sensible numbers', () => {
    const form = trackFormFrom(timedFile);
    form.lanes[0].timingPoints[0].number = null;
    form.lanes[0].trapExit.number = 12;
    form.lanes[0].trapDistanceCm = 0;
    form.lanes[1].trapSector = 3;
    form.lanes[1].trapLengthCm = null;
    expect(shared(form)).toEqual([['Due', 12]]);
    expect(blocking(trackProblems(form))).toEqual([
      { key: 'profiles.problem.timing_inputs', params: { number: 1 } },
      { key: 'profiles.problem.trap_distance', params: { number: 1 } },
      { key: 'profiles.problem.trap_sector', params: { number: 2, max: 2 } },
      { key: 'profiles.problem.trap_length', params: { number: 2 } },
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
      'buttons',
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

describe('a Carrera Control Unit as the main device', () => {
  /** The wired track with its main device switched to a Control Unit on
   * `connection`, keeping its pins in the form. */
  const controlUnit = (connection: DeviceFile['connection']) => {
    const form = trackFormFrom(wiredFile);
    const main = form.devices[0];
    Object.assign(main, trackFormFrom(on(connection)).devices[0], { id: main.id, main: true });
    return form;
  };

  it('reads and writes the Control Unit on its cable and over Bluetooth LE', () => {
    const serial = trackFormFrom(on({ kind: 'carrera_cu_serial', port: 'COM3' }));
    expect([serial.devices[0].kind, serial.devices[0].port]).toEqual(['carrera_cu_serial', 'COM3']);
    expect(trackFileFrom(serial).devices[0].connection).toEqual({
      kind: 'carrera_cu_serial',
      port: 'COM3',
    });
    // The editor once dropped the Bluetooth address on saving.
    const at = { kind: 'carrera_cu_ble', address: 'C0:FF:EE:00:00:01' } as const;
    const ble = trackFormFrom(on(at));
    expect(ble.devices[0].address).toBe('C0:FF:EE:00:00:01');
    expect(trackFileFrom(ble).devices[0].connection).toEqual(at);
    const first = trackFormFrom(on({ kind: 'carrera_cu_ble' }));
    expect(trackFileFrom(first).devices[0].connection).toEqual({ kind: 'carrera_cu_ble' });
  });

  it('times the lanes itself: no pins written, the start key first among the buttons', () => {
    const form = controlUnit({ kind: 'carrera_cu_serial', port: 'COM3' });
    form.buttons = [];
    expect(onControlUnit(form)).toBe(true);
    expect(trackProblems(form)).toEqual([]);
    const file = trackFileFrom(form);
    expect(file.lanes.every((lane) => !lane.sensor && !lane.power)).toBe(true);
    expect(file.buttons).toEqual([{ device: form.devices[0].id, key: 'start', action: 'chaos' }]);
    form.startKey = 'start';
    const read = trackFormFrom(trackFileFrom(form));
    expect(read.startKey).toBe('start');
    expect(read.buttons).toEqual([]);
    expect(trackTabs(form)).toContain('buttons');
  });

  it('has at most six lanes and two timing points without inputs', () => {
    let form = controlUnit({ kind: 'carrera_cu_ble' });
    form.buttons = [];
    expect(maxLanes(form)).toBe(CARRERA_CU_LANES);
    expect(maxTimingPoints(form)).toBe(2);
    for (let i = 0; i < 10; i++) form = addLane(form);
    expect(form.lanes).toHaveLength(CARRERA_CU_LANES);
    for (let i = 0; i < 4; i++) form = addTimingPoint(form, 0);
    expect(form.lanes[0].timingPoints).toHaveLength(2);
    expect(trackFileFrom(form).lanes[0].timing_points).toEqual([{}, {}]);
    expect(refuelKinds(form)).toEqual(['start_finish', 'none']);
    expect(speedTrapKinds(form)).toEqual(['none', 'sector']);
    form.lanes[1].refuel = 'zone';
    expect(trackProblems(form)).toContainEqual(
      expect.objectContaining({ key: 'profiles.problem.carrera_cu_sensors' }),
    );
  });

  it('is only ever the main device', () => {
    const form = trackFormFrom(wiredFile);
    form.devices.push({ ...newDeviceForm('cu', 'CU', 'carrera_cu_serial'), port: 'COM9' });
    expect(trackProblems(form)).toContainEqual({
      key: 'profiles.devices.problem.carrera_cu_main',
      params: { device: 'CU' },
    });
  });
});

describe('a Bepfe-Impulselektronik', () => {
  /** The box as the main device, timing and switching both lanes. */
  function boxTrack() {
    const box = {
      ...newDeviceForm('box', 'Box', 'bepfe'),
      main: true,
      port: 'COM3',
    };
    const form = { ...newTrackForm(), name: 'Club', devices: [box] };
    form.lanes.forEach((lane, index) => {
      lane.sensor = { device: 'box', number: index + 1, level: 'low' };
      lane.power = { device: 'box', number: index + 1, level: 'low' };
      lane.refuel = 'none';
    });
    return form;
  }

  /** The box beside a Due as the main device. */
  function besideDue() {
    const form = boxTrack();
    const due = { ...newDeviceForm('due', 'Due', 'cockpitxp_arduino_due'), main: true };
    form.devices[0].main = false;
    return { ...form, devices: [{ ...due, port: 'COM4' }, form.devices[0]] };
  }

  const keys = (form: ReturnType<typeof boxTrack>) =>
    trackProblems(form).map((problem) => problem.key);

  it('reads and writes its relays and start light, leaving out the defaults', () => {
    const form = boxTrack();
    expect(trackProblems(form)).toEqual([]);
    expect(trackFileFrom(form).devices[0].connection).toEqual({ kind: 'bepfe', port: 'COM3' });
    form.devices[0].bepfeRelays = 'classic';
    form.devices[0].bepfeLight = 'red_green';
    const file = trackFileFrom(form);
    expect(file.devices[0].connection).toEqual({
      kind: 'bepfe',
      port: 'COM3',
      relays: 'classic',
      start_light: 'red_green',
    });
    expect(trackFileFrom(trackFormFrom(file))).toEqual(file);
  });

  it('has 8 inputs and 8 outputs', () => {
    const form = boxTrack();
    form.lanes[0].sensor.number = 9;
    form.lanes[1].power.number = 9;
    expect(trackProblems(form)).toEqual([
      {
        key: 'profiles.devices.problem.lane_input',
        params: { number: 1, device: 'Box', max: 8 },
      },
      {
        key: 'profiles.devices.problem.lane_output',
        params: { number: 2, device: 'Box', max: 8 },
      },
    ]);
  });

  it('has no refuel sensor, but a refuel zone', () => {
    const form = boxTrack();
    form.lanes[1].refuel = 'sensor';
    form.lanes[1].refuelSensor = { device: 'box', number: 8, level: 'low' };
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.problem.bepfe_refuel_sensor', params: { number: 2, device: 'Box' } },
    ]);
    // Nothing of it is lost while it is refused.
    expect(trackFileFrom(form).lanes[1].refuel).toMatchObject({ sensor: { input: 8 } });
    form.lanes[1].refuel = 'zone';
    form.lanes[1].refuelEntry = { device: 'box', number: 7, level: 'low' };
    form.lanes[1].refuelExit = { device: 'box', number: 8, level: 'low' };
    expect(trackProblems(form)).toEqual([]);
  });

  it('takes no button of any kind', () => {
    for (const action of ['chaos', 'start', 'ready'] as const) {
      const form = addButton(boxTrack());
      Object.assign(form.buttons[0], { device: 'box', number: 8, action, lane: 1 });
      expect(trackProblems(form)).toEqual([
        { key: 'profiles.problem.bepfe_button', params: { number: 1, device: 'Box' } },
      ]);
    }
  });

  it('has no start lights at its relays, and says so rather than dropping them', () => {
    const form = addStartLight(boxTrack(), 'box');
    form.devices[0].startLights[0].green = { number: 5, level: 'high' };
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.lights.problem.bepfe', params: { number: 1, device: 'Box' } },
    ]);
    expect(trackFileFrom(form).devices[0].start_lights).toHaveLength(1);
    expect(trackTabs(form)).toContain('lights');
  });

  it('has a start light of its own that counts among all of them', () => {
    let form = besideDue();
    form.devices[1].bepfeLight = 'five_reds';
    expect(trackLights(form)).toMatchObject([
      { device: { id: 'box' }, number: 1, light: null, own: 'five_reds' },
    ]);
    for (let i = 0; i < MAX_START_LIGHTS; i++) form = addStartLight(form, 'due');
    form.devices[0].startLights.forEach((light, index) => {
      light.green = { number: index + 1, level: 'high' };
    });
    expect(form.devices[0].startLights).toHaveLength(MAX_START_LIGHTS - 1);
    expect(keys(form)).not.toContain('profiles.lights.problem.count');
    // The one plugged in last, with the others there already.
    form.devices[1].bepfeLight = null;
    form = addStartLight(form, 'due');
    form.devices[1].bepfeLight = 'five_reds';
    expect(keys(form)).toContain('profiles.lights.problem.count');
  });

  it('pauses the run when it fails if it switches power beside the main device', () => {
    const form = besideDue();
    form.devices[1].onFailure = 'warn';
    expect(keys(form)).toContain('profiles.devices.problem.relay_warn');
  });

  it('shares its port with no other device, however it is written', () => {
    const form = besideDue();
    for (const [box, due, same] of [
      ['COM3', '\\\\.\\com3', true],
      ['/dev/tty.usbserial-1', '/dev/cu.usbserial-1', true],
      ['COM3', 'COM4', false],
      ['/dev/ttyS0', '/dev/ttys0', false],
    ] as const) {
      form.devices[1].port = box;
      form.devices[0].port = due;
      expect(keys(form).includes('profiles.devices.problem.same_connection')).toBe(same);
    }
  });

  it('has pins without levels, so lanes may share a relay whatever the form keeps', () => {
    const form = boxTrack();
    form.lanes[1].power = { device: 'box', number: 1, level: 'high' };
    expect(trackProblems(form)).toEqual([]);
    expect(pinHasLevel(form, form.lanes[0].sensor)).toBe(false);
    expect(pinHasLevel(besideDue(), { device: 'due' })).toBe(true);
  });

  it('warns that refuelling at start/finish does not work on it', () => {
    const form = boxTrack();
    form.lanes[0].refuel = 'start_finish';
    expect(trackProblems(form)).toEqual([
      {
        key: 'profiles.devices.warning.bepfe_refuel',
        params: { lanes: '1', count: 1, device: 'Box' },
        warning: true,
      },
    ]);
    form.lanes[0].sensor.number = null;
    expect(keys(form)).not.toContain('profiles.devices.warning.bepfe_refuel');
  });

  it('warns of times taken as they arrive when it is not the main device', () => {
    const form = besideDue();
    const warning = {
      key: 'profiles.devices.warning.bepfe_timing',
      params: { device: 'Box' },
      warning: true,
    };
    expect(trackProblems(form)).toEqual([warning]);
    form.lanes.forEach((lane, index) => {
      lane.sensor = { device: 'due', number: index + 1, level: 'low' };
    });
    expect(trackProblems(form)).toEqual([]);
  });

  it('is not offered for refuel sensors, buttons and lamps', () => {
    const alone = boxTrack();
    expect(refuelKinds(alone)).toEqual(['start_finish', 'zone', 'none']);
    // A lane that has one shows it, to be changed.
    expect(refuelKinds(alone, 'sensor')).toContain('sensor');
    expect(trackTabs(alone)).toEqual(['general', 'devices', 'lanes']);
    expect(trackTabs(addButton(alone))).toContain('buttons');
    alone.devices[0].bepfeLight = 'five_reds';
    expect(trackTabs(alone)).toContain('lights');
    const both = besideDue();
    expect(refuelKinds(both)).toContain('sensor');
    expect(trackTabs(both)).toEqual(['general', 'devices', 'lanes', 'buttons', 'lights']);
    both.devices.forEach((device) => (device.main = device.id === 'box'));
    expect(buttonDevice(both)).toBe('due');
    expect(addButton(both).buttons[0].device).toBe('due');
    expect(addLane(both).lanes[2].refuelSensor.device).toBe('due');
    expect(addLane(both).lanes[2].sensor.device).toBe('box');
    expect(buttonDevice(alone)).toBe('box');
  });
});
