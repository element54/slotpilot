import { describe, expect, it } from 'vitest';
import { addDevice } from './devices';
import {
  MAX_START_LIGHTS,
  addStartLight,
  newDeviceForm,
  newTrackForm,
  trackLights,
  trackProblems,
  type Problem,
  type TrackForm,
} from './profiles';
import {
  LAMP_SLOTS,
  canAddStartLight,
  lampDevices,
  lampOf,
  isLightProblem,
  lightProblems,
  proposedLightDevice,
  setLamp,
  setYellowBlinks,
  testLamp,
  updateLedLight,
} from './startLightList';

/** A track whose main device is a Due, with a USB box beside it. */
function dueAndBox(): TrackForm {
  const due = { ...newDeviceForm('due', 'Due', 'legacy_arduino_due'), main: true };
  const box = newDeviceForm('box', 'Box', 'legacy_usb_box');
  return { ...newTrackForm(), devices: [due, box] };
}

describe('LAMP_SLOTS', () => {
  it('lists five reds, then green and yellow', () => {
    expect(LAMP_SLOTS).toEqual([
      { color: 'red', index: 0 },
      { color: 'red', index: 1 },
      { color: 'red', index: 2 },
      { color: 'red', index: 3 },
      { color: 'red', index: 4 },
      { color: 'green' },
      { color: 'yellow' },
    ]);
  });
});

describe('lampDevices', () => {
  it('offers the devices with outputs, not the simulator', () => {
    const form = addDevice(newTrackForm(), 'legacy_arduino_due', 'Due');
    expect(lampDevices(form)).toEqual([{ id: 'due', name: 'Due', main: false }]);
    expect(lampDevices(newTrackForm())).toEqual([]);
  });
});

describe('proposedLightDevice', () => {
  it('proposes the main device if it can have lamps, else the first that can', () => {
    expect(proposedLightDevice(dueAndBox())).toBe('due');
    const form = addDevice(newTrackForm(), 'legacy_usb_box', 'Box');
    expect(proposedLightDevice(form)).toBe('box');
    expect(proposedLightDevice(newTrackForm())).toBeNull();
  });
});

describe('canAddStartLight', () => {
  it('needs a device for lamps and room below the most start lights', () => {
    expect(canAddStartLight(newTrackForm())).toBe(false);
    let form = dueAndBox();
    expect(canAddStartLight(form)).toBe(true);
    for (let i = 0; i < MAX_START_LIGHTS; i++) form = addStartLight(form, i % 2 ? 'box' : 'due');
    expect(trackLights(form)).toHaveLength(MAX_START_LIGHTS);
    expect(canAddStartLight(form)).toBe(false);
  });
});

describe('setLamp', () => {
  it('changes one lamp of one light and leaves the rest', () => {
    let form = addStartLight(addStartLight(dueAndBox(), 'due'), 'box');
    form = setLamp(form, 'box', 0, { color: 'red', index: 2 }, { number: 7 });
    form = setLamp(form, 'box', 0, { color: 'green' }, { number: 8, level: 'high' });
    const [due, box] = trackLights(form);
    expect(lampOf(box.light!, { color: 'red', index: 2 })).toEqual({ number: 7, level: 'low' });
    expect(lampOf(box.light!, { color: 'green' })).toEqual({ number: 8, level: 'high' });
    expect(lampOf(box.light!, { color: 'red', index: 1 }).number).toBeNull();
    expect(lampOf(box.light!, { color: 'yellow' }).number).toBeNull();
    expect(LAMP_SLOTS.every((slot) => lampOf(due.light!, slot).number === null)).toBe(true);
  });

  it('changes nothing for a light that does not exist', () => {
    const form = addStartLight(dueAndBox(), 'due');
    expect(setLamp(form, 'due', 1, { color: 'green' }, { number: 3 })).toEqual(form);
  });
});

describe('setYellowBlinks', () => {
  it('sets whether yellow flashes for one light', () => {
    let form = addStartLight(addStartLight(dueAndBox(), 'due'), 'due');
    form = setYellowBlinks(form, 'due', 1, false);
    expect(trackLights(form).map((l) => l.light?.yellowBlinks)).toEqual([true, false]);
  });
});

describe('isLightProblem', () => {
  it('tells problems of start lights from the rest', () => {
    expect(isLightProblem({ key: 'profiles.lights.problem.no_lamp', params: { number: 1 } })).toBe(
      true,
    );
    expect(isLightProblem({ key: 'profiles.problem.name' })).toBe(false);
  });
});

describe('lightProblems', () => {
  it('picks the problems of one light by its number, or those of all lights', () => {
    let form = addStartLight(addStartLight(dueAndBox(), 'due'), 'box');
    form = setLamp(form, 'box', 0, { color: 'green' }, { number: 40 });
    const problems = trackProblems(form);
    expect(lightProblems(problems, 1)).toEqual([
      { key: 'profiles.lights.problem.no_lamp', params: { number: 1 } },
    ]);
    expect(lightProblems(problems, 2)).toEqual([
      { key: 'profiles.lights.problem.output', params: { number: 2, device: 'Box', max: 16 } },
    ]);
    const all: Problem[] = [
      { key: 'profiles.lights.problem.count', params: { max: MAX_START_LIGHTS } },
      { key: 'profiles.problem.name' },
    ];
    expect(lightProblems(all, null)).toEqual([all[0]]);
    expect(lightProblems(all, 1)).toEqual([]);
  });
});

describe('an LED light', () => {
  function withLeds(): TrackForm {
    const form = dueAndBox();
    return { ...form, devices: [...form.devices, newDeviceForm('leds', 'LEDs', 'adalight')] };
  }

  it('is listed with the others, but takes no further light', () => {
    const form = addStartLight(withLeds(), 'due');
    expect(trackLights(form).map(({ device, number }) => [device.id, number])).toEqual([
      ['due', 1],
      ['leds', 2],
    ]);
    expect(lampDevices(form).map((device) => device.id)).not.toContain('leds');
  });

  it('is changed at its device', () => {
    let form = withLeds();
    form = setYellowBlinks(form, 'leds', 0, false);
    form = updateLedLight(form, 'leds', (light) => ({ ...light, brightness: 10 }));
    expect(form.devices.find((device) => device.id === 'leds')?.ledLight).toMatchObject({
      yellowBlinks: false,
      brightness: 10,
    });
  });

  it('names its lamps for a test as the service does', () => {
    expect(LAMP_SLOTS.map(testLamp)).toEqual([
      'red_1',
      'red_2',
      'red_3',
      'red_4',
      'red_5',
      'green',
      'yellow',
    ]);
  });
});
