import { describe, expect, it } from 'vitest';
import { occupancy, purposeText, purposeTexts, trackPins } from './occupancy';
import {
  addStartLight,
  newDeviceForm,
  newTrackForm,
  trackProblems,
  type ButtonForm,
  type TrackForm,
} from './profiles';

/** A chaos button on `number` of `device`, of `lane` or of none. */
function chaos(device: string, number: number, lane: number | null): ButtonForm {
  return { device, number, level: 'low', switch: false, action: 'chaos', lane };
}

/** The simulator and a relay board, the lanes' sensors on the simulator
 * and their power on the board, plus a start light on the board. */
function wired(): TrackForm {
  let form = newTrackForm();
  form.devices.push(newDeviceForm('relays', 'Relays', 'osrp_serial'));
  form.lanes[0].sensor = { device: 'simulator', number: 1, level: 'low' };
  form.lanes[1].sensor = { device: 'simulator', number: 2, level: 'low' };
  form.lanes[0].power = { device: 'relays', number: 1, level: 'high' };
  form.lanes[1].power = { device: 'relays', number: 2, level: 'high' };
  form.lanes[1].timingPoints = [{ device: 'simulator', number: 5, level: 'low' }];
  form.buttons = [chaos('relays', 3, null)];
  form = addStartLight(form, 'relays');
  form.devices[1].startLights[0].red[1].number = 4;
  form.devices[1].startLights[0].green.number = 5;
  return form;
}

describe('trackPins', () => {
  it('lists every pin field in use with its device and purpose', () => {
    const form = wired();
    form.buttons.push(
      { ...chaos('relays', 6, null), action: 'start' },
      chaos('relays', 7, 2),
      // A start button has no lane, whatever the form keeps.
      { ...chaos('relays', 8, 1), action: 'start', switch: true },
    );
    const pins = trackPins(form).filter((pin) => pin.number !== null);
    expect(pins).toEqual([
      { device: 'simulator', use: 'input', number: 1, purpose: { kind: 'sensor', lane: 1 } },
      { device: 'relays', use: 'output', number: 1, purpose: { kind: 'power', lane: 1 } },
      { device: 'simulator', use: 'input', number: 2, purpose: { kind: 'sensor', lane: 2 } },
      {
        device: 'simulator',
        use: 'input',
        number: 5,
        purpose: { kind: 'timing_point', lane: 2, point: 1 },
      },
      { device: 'relays', use: 'output', number: 2, purpose: { kind: 'power', lane: 2 } },
      {
        device: 'relays',
        use: 'input',
        number: 3,
        purpose: { kind: 'button', button: 1, action: 'chaos', lane: null },
      },
      {
        device: 'relays',
        use: 'input',
        number: 6,
        purpose: { kind: 'button', button: 2, action: 'start', lane: null },
      },
      {
        device: 'relays',
        use: 'input',
        number: 7,
        purpose: { kind: 'button', button: 3, action: 'chaos', lane: 2 },
      },
      {
        device: 'relays',
        use: 'input',
        number: 8,
        purpose: { kind: 'button', button: 4, action: 'start', lane: null },
      },
      {
        device: 'relays',
        use: 'output',
        number: 4,
        purpose: { kind: 'light_red', light: 1, lamp: 2 },
      },
      { device: 'relays', use: 'output', number: 5, purpose: { kind: 'light_green', light: 1 } },
    ]);
  });

  it('takes only the refuel inputs of the chosen kind and trap sensors of a trap of sensors', () => {
    const form = wired();
    form.lanes[0].refuelSensor.number = 9;
    form.lanes[0].trapEntry.number = 10;
    const kinds = () =>
      trackPins(form)
        .filter((pin) => pin.number !== null)
        .map((pin) => pin.purpose.kind);
    expect(kinds()).not.toContain('refuel_sensor');
    expect(kinds()).not.toContain('trap_entry');
    form.lanes[0].refuel = 'sensor';
    form.lanes[0].trap = 'sensors';
    expect(kinds()).toContain('refuel_sensor');
    expect(kinds()).toContain('trap_entry');
  });
});

describe('occupancy', () => {
  it('lists each device’s pins in use, inputs first, by number', () => {
    const [simulator, relays] = occupancy(wired());
    expect(simulator.device.id).toBe('simulator');
    expect(simulator.pins.map((pin) => [pin.use, pin.number])).toEqual([
      ['input', 1],
      ['input', 2],
      ['input', 5],
    ]);
    expect(relays.pins.map((pin) => [pin.use, pin.number, pin.purposes[0].kind])).toEqual([
      ['input', 3, 'button'],
      ['output', 1, 'power'],
      ['output', 2, 'power'],
      ['output', 4, 'light_red'],
      ['output', 5, 'light_green'],
    ]);
    expect(relays.twice).toBe(false);
  });

  it('flags an input used twice on the same device as shared, not the same number on another', () => {
    const form = wired();
    // Input 5 on the simulator is a timing point; output 5 on the relay board stays apart.
    form.buttons[0] = chaos('simulator', 5, 1);
    const [simulator, relays] = occupancy(form);
    const five = simulator.pins.find((pin) => pin.number === 5);
    expect(five?.shared).toBe(true);
    expect(five?.twice).toBe(false);
    expect(five?.purposes).toEqual([
      { kind: 'timing_point', lane: 2, point: 1 },
      { kind: 'button', button: 1, action: 'chaos', lane: 1 },
    ]);
    expect(simulator.twice).toBe(false);
    expect(relays.pins.some((pin) => pin.twice || pin.shared)).toBe(false);
  });

  it('counts the ambers of a drag tree, flagging one used twice', () => {
    const form = wired();
    const light = form.devices[1].startLights[0];
    light.type = 'drag_tree';
    light.ambers[0].number = 6;
    light.ambers[2].number = 2;
    // Red 2 is not a drag tree's: its output 4 is free.
    const relays = occupancy(form)[1];
    expect(relays.pins.map((pin) => [pin.number, pin.purposes.map((p) => p.kind)])).toEqual([
      [3, ['button']],
      [1, ['power']],
      [2, ['power', 'light_amber']],
      [5, ['light_green']],
      [6, ['light_amber']],
    ]);
    expect(relays.pins.find((pin) => pin.number === 6)?.purposes).toEqual([
      { kind: 'light_amber', light: 1, lamp: 1 },
    ]);
    expect(relays.twice).toBe(true);
    expect(trackProblems(form)).toContainEqual({
      key: 'profiles.occupancy.problem.output_twice',
      params: { device: 'Relays', output: 2 },
    });
  });

  it('names the one red of a traffic light without a number', () => {
    const form = wired();
    const light = form.devices[1].startLights[0];
    light.type = 'traffic_light';
    light.red[0].number = 7;
    expect(trackPins(form).filter((pin) => pin.purpose.kind === 'light_red')).toEqual([
      {
        device: 'relays',
        use: 'output',
        number: 7,
        purpose: { kind: 'light_red', light: 1, lamp: null },
      },
    ]);
  });

  it('leaves out pins not wired, text naming no pin and unknown devices', () => {
    const form = wired();
    form.lanes[0].sensor.number = NaN;
    form.lanes[1].sensor.device = 'gone';
    expect(occupancy(form)[0].pins.map((pin) => pin.number)).toEqual([5]);
  });

  it('lists a power relay lanes share once, not as used twice', () => {
    const form = wired();
    form.lanes[1].power.number = 1;
    const relays = occupancy(form)[1];
    const relay = relays.pins.find((pin) => pin.use === 'output' && pin.number === 1);
    expect(relay?.purposes).toEqual([
      { kind: 'power', lane: 1 },
      { kind: 'power', lane: 2 },
    ]);
    expect(relay?.twice).toBe(false);
    expect(relay?.sharedRelay).toBe(true);
    expect(relays.twice).toBe(false);
    expect(purposeTexts(relay!)).toEqual([
      { key: 'profiles.occupancy.power_shared', params: { lanes: '1, 2' } },
    ]);
    // A lamp on it is still a pin used twice.
    form.devices[1].startLights[0].green.number = 1;
    const lit = occupancy(form)[1].pins.find((pin) => pin.use === 'output' && pin.number === 1);
    expect(lit?.twice).toBe(true);
    expect(lit?.sharedRelay).toBe(false);
    expect(purposeTexts(lit!).map((text) => text.key)).toEqual([
      'profiles.occupancy.power',
      'profiles.occupancy.power',
      'profiles.occupancy.light_green',
    ]);
  });

  it('names the pins where the device’s pins are known', () => {
    const pins = [{ number: 1, label: 'RO1', input: false, output: true }];
    const relays = occupancy(wired(), { relays: { pins, seen: '' } })[1];
    expect(relays.pins.map((pin) => pin.label)).toEqual([null, 'RO1', null, null, null]);
  });

  it('names input and output of a Cockpit-XP Arduino Due by their own pins', () => {
    const form = newTrackForm();
    form.devices.push(newDeviceForm('due', 'Due', 'cockpitxp_arduino_due'));
    form.lanes[0].sensor = { device: 'due', number: 3, level: 'low' };
    form.lanes[0].power = { device: 'due', number: 3, level: 'high' };
    const labels = (seen = {}) =>
      occupancy(form, seen)
        .find((entry) => entry.device.id === 'due')
        ?.pins.map((pin) => [pin.use, pin.label]);
    const pins = [{ number: 3, label: 'D8', output_label: 'D27', input: true, output: true }];
    expect(labels({ due: { pins, seen: '' } })).toEqual([
      ['input', 'D8'],
      ['output', 'D27'],
    ]);
    expect(labels()).toEqual([
      ['input', 'D8'],
      ['output', null],
    ]);
  });
});

describe("the Raspberry Pi's pins", () => {
  it('have their names, and are used twice as input and output', () => {
    const form = wired();
    form.devices[1].kind = 'rpi_gpio';
    form.lanes[0].power.number = 3;
    const entry = occupancy(form)[1];
    expect(entry.pins.map((pin) => [pin.use, pin.label, pin.twice])).toEqual([
      ['input', 'GPIO3', true],
      ['output', 'GPIO2', false],
      ['output', 'GPIO3', true],
      ['output', 'GPIO4', false],
      ['output', 'GPIO5', false],
    ]);
    expect(entry.twice).toBe(true);
  });
});

describe('purposeText', () => {
  it('names each purpose with its lane, button or light', () => {
    expect(purposeText({ kind: 'sensor', lane: 2 })).toEqual({
      key: 'profiles.occupancy.sensor',
      params: { lane: 2 },
    });
    expect(purposeText({ kind: 'timing_point', lane: 1, point: 3 })).toEqual({
      key: 'profiles.occupancy.timing_point',
      params: { lane: 1, point: 3 },
    });
    expect(purposeText({ kind: 'button', button: 2, action: 'chaos', lane: null })).toEqual({
      key: 'profiles.occupancy.button_chaos',
      params: { button: 2 },
    });
    expect(purposeText({ kind: 'button', button: 1, action: 'chaos', lane: 3 })).toEqual({
      key: 'profiles.occupancy.button_chaos_lane',
      params: { button: 1, lane: 3 },
    });
    expect(purposeText({ kind: 'button', button: 3, action: 'start', lane: null })).toEqual({
      key: 'profiles.occupancy.button_start',
      params: { button: 3 },
    });
    expect(purposeText({ kind: 'button', button: 4, action: 'ready', lane: 2 })).toEqual({
      key: 'profiles.occupancy.button_ready',
      params: { button: 4, lane: 2 },
    });
    expect(purposeText({ kind: 'light_red', light: 1, lamp: 4 })).toEqual({
      key: 'profiles.occupancy.light_red',
      params: { light: 1, lamp: 4 },
    });
    expect(purposeText({ kind: 'light_red', light: 1, lamp: null })).toEqual({
      key: 'profiles.occupancy.light_red_only',
      params: { light: 1 },
    });
    expect(purposeText({ kind: 'light_amber', light: 3, lamp: 2 })).toEqual({
      key: 'profiles.occupancy.light_amber',
      params: { light: 3, lamp: 2 },
    });
    expect(purposeText({ kind: 'light_yellow', light: 2 })).toEqual({
      key: 'profiles.occupancy.light_yellow',
      params: { light: 2 },
    });
  });
});
