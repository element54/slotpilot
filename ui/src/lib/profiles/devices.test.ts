import { describe, expect, it } from 'vitest';
import trackSchema from '../../../../schemas/slotpilot.track.v2.schema.json';
import { TextList } from '../i18n';
import { limitParams } from '../limits';
import { OSRP_TCP_PORT } from '../osrp';
import {
  addStartLight,
  defaultDevice,
  hasClock,
  mainDevice,
  MAX_DEVICES,
  MAX_START_LIGHTS,
  newDeviceForm,
  RED_LIGHTS,
  removeStartLight,
  trackLights,
  type DeviceFile,
} from './devices';
import { blocking } from './shared';
import {
  addButton,
  addLane,
  addTimingPoint,
  newTrackForm,
  trackFileFrom,
  trackFormFrom,
  trackProblems,
  trackTabs,
  type TrackFile,
  type TrackForm,
} from './track';
import { chaosButton, due, wiredButtons, wiredFile } from './testFiles';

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
      { ...wiredFile.lanes[0], power: { device: 'relays', output: 1, on: 'high' } },
      { ...wiredFile.lanes[1], power: { device: 'relays', output: 2, on: 'high' } },
    ],
    buttons: [{ ...wiredButtons[0], device: 'relays' }, ...wiredButtons.slice(1)],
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

  it('take a file with the kind of before Cockpit-XP and write the new one', () => {
    const [first, ...others] = twoDevices.devices;
    const connection = { kind: 'legacy_arduino_due' as const, port: 'COM3' };
    const form = trackFormFrom({ ...twoDevices, devices: [{ ...first, connection }, ...others] });
    expect(form.devices[0]).toMatchObject({ kind: 'cockpitxp_arduino_due', port: 'COM3' });
    expect(trackProblems(form)).toEqual([]);
    expect(trackFileFrom(form).devices[0].connection).toEqual({
      kind: 'cockpitxp_arduino_due',
      port: 'COM3',
    });
  });

  it('put pins not wired on the main device, else the first', () => {
    const form = trackFormFrom({ ...twoDevices, devices: [relays, due] });
    expect(defaultDevice(form)).toBe('due');
    expect(form.lanes[1].sensor.device).toBe('due');
    expect(addButton(form).buttons[3]).toEqual({ ...chaosButton('due', 0, null), number: null });
    expect(addTimingPoint(form, 0).lanes[0].timingPoints[0].device).toBe('due');
    expect(addLane(form).lanes[2].sensor.device).toBe('due');
    form.devices[1].main = false;
    expect(defaultDevice(form)).toBe('relays');
    expect(mainDevice(form)).toBeUndefined();
  });

  it('allow the same pin number on different devices, and warn of an input used twice', () => {
    const form = trackFormFrom(twoDevices);
    form.lanes[1].power.device = 'due';
    form.lanes[1].power.number = 1;
    // Output 1 on the Due and on the relay board.
    expect(trackProblems(form)).toEqual([]);
    // Input 1 of the Due twice.
    form.lanes[1].sensor.number = 1;
    expect(trackProblems(form)).toEqual([
      {
        key: 'profiles.occupancy.warning.input_shared',
        params: {
          device: 'Due',
          input: 1,
          uses: new TextList([
            { key: 'profiles.occupancy.sensor', params: { lane: 1 } },
            { key: 'profiles.occupancy.sensor', params: { lane: 2 } },
          ]),
        },
        warning: true,
      },
    ]);
  });

  it('let lanes share a power relay, at one level and for nothing else', () => {
    const form = trackFormFrom(twoDevices);
    form.lanes[1].power.number = 1;
    expect(trackProblems(form)).toEqual([]);
    form.lanes[1].power.level = 'low';
    expect(trackProblems(form)).toEqual([
      { key: 'profiles.occupancy.problem.relay_levels', params: { device: 'Relays', output: 1 } },
    ]);
    form.lanes[1].power.level = 'high';
    const lit = addStartLight(form, 'relays');
    lit.devices[1].startLights[0].green.number = 1;
    expect(trackProblems(lit)).toContainEqual({
      key: 'profiles.occupancy.problem.output_twice',
      params: { device: 'Relays', output: 1 },
    });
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
      {
        key: 'profiles.devices.problem.id',
        params: { id: 'Relays!', device_id_chars: limitParams.device_id_chars },
      },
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
          'cockpitxp_arduino_due',
          'cockpitxp_usb_box',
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
        { ...wiredFile.lanes[0], power: { device: 'relays', output: 1, on: 'high' } },
        { ...wiredFile.lanes[1], power: { device: 'relays', output: 2, on: 'high' } },
      ],
      buttons: [{ ...wiredButtons[0], device: 'relays' }, ...wiredButtons.slice(1)],
    });

  it('need a device switching lane power to pause the run when it fails', () => {
    const form = twoDevices();
    form.buttons[0].number = null;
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
    form.devices[0].kind = 'cockpitxp_usb_box';
    form.devices[1].kind = 'cockpitxp_usb_box';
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
    form.buttons = [];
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
    form.buttons = [chaosButton('relays', 17, null)];
    expect(blocking(trackProblems(form))).toEqual([
      { key: 'profiles.occupancy.problem.both_ways', params: { device: 'Relays', pin: 17 } },
    ]);
    form.buttons = [];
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
    form.devices[1].kind = 'cockpitxp_usb_box';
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
    form.devices[1].kind = 'cockpitxp_usb_box';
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
    form.devices[1].kind = 'cockpitxp_arduino_due';
    expect(keys(form)).not.toContain(key);
  });

  it('allow chaos inputs on input 12 and lane power on output 12 of a USB box', () => {
    const form = twoDevices();
    form.devices[1].kind = 'cockpitxp_usb_box';
    form.lanes[1].power.number = 12;
    form.buttons = [chaosButton('relays', 12, 2)];
    expect(trackProblems(form)).toEqual([]);
    form.buttons = [chaosButton('relays', 12, null)];
    expect(trackProblems(form)).toEqual([]);
    // Not a start button.
    form.buttons[0].action = 'start';
    expect(trackProblems(form).map((problem) => problem.key)).toContain(
      'profiles.devices.warning.usb_box_input_12',
    );
  });

  it('allow lane power, start lights and chaos inputs on any device', () => {
    let form = twoDevices();
    form.buttons = [
      form.buttons[0],
      chaosButton('relays', 5, 2),
      { ...chaosButton('relays', 4, null), switch: true },
    ];
    form = addStartLight(addStartLight(form, 'relays'), 'relays');
    form.devices[1].startLights[0].green.number = 10;
    form.devices[1].startLights[1].green.number = 11;
    expect(trackProblems(form)).toEqual([]);
  });

  it('warn of chaos inputs on a device that only warns when it fails', () => {
    const form = twoDevices();
    form.lanes.forEach((lane) => (lane.power.device = 'due'));
    form.devices[1].onFailure = 'warn';
    form.buttons = [
      chaosButton('relays', 4, null),
      { ...chaosButton('relays', 5, null), action: 'start' },
    ];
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
    form.buttons[0].device = 'due';
    form.buttons.push(chaosButton('due', 4, 2));
    const problems = trackProblems(form);
    expect(problems).toEqual([
      {
        key: 'profiles.devices.warning.chaos_relay',
        params: { lanes: '1, 2', count: 2 },
        warning: true,
      },
    ]);
    form.buttons[3].device = 'relays';
    form.lanes[0].power.number = null;
    expect(trackProblems(form)).toEqual([]);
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
