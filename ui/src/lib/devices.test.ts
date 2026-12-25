import { describe, expect, it } from 'vitest';
import {
  addDevice,
  deviceChoices,
  deviceIdFrom,
  deviceName,
  devicesSummary,
  proposedMain,
  proposedOnFailure,
  removeDevice,
  setMainDevice,
} from './devices';
import trackSchema from '../../../schemas/slotpilot.track.v2.schema.json';
import {
  DEVICE_ID,
  MAX_DEVICES,
  addStartLight,
  newDeviceForm,
  newTrackForm,
  type TrackForm,
} from './profiles';

describe('deviceIdFrom', () => {
  it('makes a lower-case slug of the name', () => {
    expect(deviceIdFrom('Arduino Due')).toBe('arduino-due');
    expect(deviceIdFrom('  ESP32 Kurve #2 ')).toBe('esp32-kurve-2');
    expect(deviceIdFrom('relay_board')).toBe('relay_board');
  });

  it('spells out umlauts and drops other marks', () => {
    expect(deviceIdFrom('Relais Südkurve')).toBe('relais-suedkurve');
    expect(deviceIdFrom('Straße')).toBe('strasse');
    expect(deviceIdFrom('Pétanque')).toBe('petanque');
  });

  it('starts with a letter or digit and has at most 32 characters', () => {
    expect(deviceIdFrom('__-Start')).toBe('start');
    const long = deviceIdFrom('a'.repeat(31) + ' b');
    expect(long).toBe('a'.repeat(31));
    expect(deviceIdFrom('x'.repeat(40))).toHaveLength(32);
  });

  it('is device for a name with nothing left', () => {
    expect(deviceIdFrom('')).toBe('device');
    expect(deviceIdFrom('★★')).toBe('device');
  });

  it('is unique against the ids taken', () => {
    expect(deviceIdFrom('Due', ['due'])).toBe('due-2');
    expect(deviceIdFrom('Due', ['due', 'due-2'])).toBe('due-3');
    const long = 'y'.repeat(32);
    expect(deviceIdFrom(long, [long])).toBe('y'.repeat(30) + '-2');
  });

  it('always gives an id the schema takes', () => {
    for (const name of ['Due', 'ÄÖÜ', '', '  -- ', 'a'.repeat(50), 'Zentrale (links)']) {
      const id = deviceIdFrom(name, ['due']);
      expect(DEVICE_ID.test(id)).toBe(true);
    }
    expect(DEVICE_ID.source).toBe(trackSchema.$defs.deviceId.pattern);
    expect(DEVICE_ID.test('Due')).toBe(false);
    expect(DEVICE_ID.test('-due')).toBe(false);
    expect(DEVICE_ID.test('d'.repeat(33))).toBe(false);
  });
});

/** A track with the simulator as main device and a relay board. */
function twoDevices(): TrackForm {
  return addDevice(newTrackForm(), 'osrp_serial', 'Relay board');
}

describe('adding and removing devices', () => {
  it('makes the id from the name once and keeps it when the name changes', () => {
    const form = twoDevices();
    expect(form.devices.map((d) => [d.id, d.name, d.main, d.onFailure])).toEqual([
      ['simulator', 'Simulator', true, 'pause'],
      ['relay-board', 'Relay board', false, 'pause'],
    ]);
    form.devices[1].name = 'Relais';
    const again = addDevice(form, 'osrp_tcp', 'Relay board');
    expect(again.devices.map((d) => d.id)).toEqual(['simulator', 'relay-board', 'relay-board-2']);
  });

  it('makes the first device with a clock the main device if there is none', () => {
    const form = newTrackForm();
    form.devices[0].main = false;
    expect(addDevice(form, 'cockpitxp_usb_box', 'Box').devices.map((d) => d.main)).toEqual([
      true,
      false,
    ]);
  });

  it('has at most 16 devices', () => {
    let form = newTrackForm();
    for (let i = 0; i < MAX_DEVICES + 3; i++) form = addDevice(form, 'osrp_tcp', 'Node');
    expect(form.devices).toHaveLength(MAX_DEVICES);
  });

  it('removes a device with its start lights, keeps the last, and hands on the main role', () => {
    let form = addStartLight(twoDevices(), 'simulator');
    form = removeDevice(form, 'simulator');
    expect(form.devices.map((d) => [d.id, d.main, d.startLights.length])).toEqual([
      ['relay-board', true, 0],
    ]);
    expect(removeDevice(form, 'relay-board')).toBe(form);
    expect(removeDevice(twoDevices(), 'gone').devices).toHaveLength(2);
  });

  it('makes one device the main device', () => {
    const form = setMainDevice(twoDevices(), 'relay-board');
    expect(form.devices.map((d) => d.main)).toEqual([false, true]);
    expect(setMainDevice(form, 'gone')).toBe(form);
  });
});

describe('proposedMain', () => {
  it('is the first device with a clock', () => {
    expect(proposedMain(twoDevices().devices)).toBe('simulator');
    expect(proposedMain([])).toBeNull();
  });
});

describe('proposedOnFailure', () => {
  it('only warns for an LED light', () => {
    const form = newTrackForm();
    form.devices.push(newDeviceForm('leds', 'LEDs', 'adalight'));
    expect(proposedOnFailure(form, 'leds')).toBe('warn');
  });

  it('pauses for a device with start/finish sensors, refuel inputs or lane power', () => {
    const form = twoDevices();
    expect(proposedOnFailure(form, 'relay-board')).toBe('pause');
    form.lanes[0].power = { device: 'relay-board', number: 1, level: 'high' };
    expect(proposedOnFailure(form, 'relay-board')).toBe('pause');
    form.lanes[0].power.number = null;
    form.lanes[1].refuel = 'sensor';
    form.lanes[1].refuelSensor = { device: 'relay-board', number: 2, level: 'low' };
    expect(proposedOnFailure(form, 'relay-board')).toBe('pause');
  });

  it('pauses for a device with chaos inputs, so a race on chaos never goes on', () => {
    const form = twoDevices();
    const chaos = (lane: number | null) => ({
      device: 'relay-board',
      number: 2,
      level: 'low' as const,
      switch: false,
      action: 'chaos' as const,
      lane,
    });
    form.buttons = [chaos(null)];
    expect(proposedOnFailure(form, 'relay-board')).toBe('pause');
    form.buttons = [{ ...chaos(2), switch: true }];
    expect(proposedOnFailure(form, 'relay-board')).toBe('pause');
    // A start button is no reason to pause.
    form.buttons = [{ ...chaos(null), action: 'start' }];
    expect(proposedOnFailure(form, 'relay-board')).toBe('warn');
  });

  it('only warns for a device with nothing but timing points, traps or lights', () => {
    let form = twoDevices();
    form.lanes[0].timingPoints = [{ device: 'relay-board', number: 1, level: 'low' }];
    expect(proposedOnFailure(form, 'relay-board')).toBe('warn');
    form = addStartLight(form, 'relay-board');
    form.devices[1].startLights[0].green.number = 3;
    expect(proposedOnFailure(form, 'relay-board')).toBe('warn');
    // Pins of the lane's refuel kind not chosen do not count.
    form.lanes[0].refuelSensor = { device: 'relay-board', number: 4, level: 'low' };
    expect(proposedOnFailure(form, 'relay-board')).toBe('warn');
    form.lanes[0].sensor = { device: 'relay-board', number: 5, level: 'low' };
    expect(proposedOnFailure(form, 'relay-board')).toBe('pause');
  });
});

describe('deviceChoices', () => {
  it('lists the devices by id with their names, the id for a blank name', () => {
    const form = twoDevices();
    form.devices.push(newDeviceForm('spare', ' ', 'osrp_ble'));
    expect(deviceChoices(form)).toEqual([
      { id: 'simulator', name: 'Simulator', main: true },
      { id: 'relay-board', name: 'Relay board', main: false },
      { id: 'spare', name: 'spare', main: false },
    ]);
    expect(deviceName(form, 'relay-board')).toBe('Relay board');
    expect(deviceName(form, 'gone')).toBe('gone');
  });
});

describe('devicesSummary', () => {
  it('names the main device and counts the others', () => {
    const due = {
      id: 'due',
      name: 'Due',
      connection: { kind: 'cockpitxp_arduino_due' as const, port: 'COM3' },
    };
    const relays = {
      id: 'relays',
      name: ' ',
      main: true,
      connection: { kind: 'osrp_tcp' as const, uid: 'F00D' },
    };
    expect(devicesSummary({ devices: [due, relays] })).toEqual({
      name: 'relays',
      kind: 'osrp_tcp',
      others: 1,
    });
    expect(devicesSummary({ devices: [due] })).toEqual({
      name: 'Due',
      kind: 'cockpitxp_arduino_due',
      others: 0,
    });
    expect(devicesSummary({ devices: [] })).toBeNull();
  });

  it('names an older kind as it is called today', () => {
    const connection = { kind: 'legacy_usb_box' as const };
    expect(devicesSummary({ devices: [{ id: 'box', name: 'Box', connection }] })?.kind).toBe(
      'cockpitxp_usb_box',
    );
  });
});
