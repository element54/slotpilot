import { describe, expect, it } from 'vitest';
import trackSchema from '../../../schemas/slotpilot.track.v2.schema.json';
import { addDevice } from './devices';
import { distributedLamps } from './ledLight';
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
  AMBER_LIGHTS,
  LAMP_SLOTS,
  LIGHT_TYPES,
  canAddStartLight,
  lampDevices,
  lampOf,
  lampSlots,
  lampText,
  isLightProblem,
  lightProblems,
  proposedLightDevice,
  setLamp,
  setLightType,
  setYellowBlinks,
  testLamp,
  testLamps,
  updateLedLight,
} from './startLightList';

/** A track whose main device is a Due, with a USB box beside it. */
function dueAndBox(): TrackForm {
  const due = { ...newDeviceForm('due', 'Due', 'cockpitxp_arduino_due'), main: true };
  const box = newDeviceForm('box', 'Box', 'cockpitxp_usb_box');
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

describe('lampSlots', () => {
  it('are the lamps of each type: five-light start lights, traffic light and drag tree', () => {
    expect(lampSlots('f1')).toEqual(LAMP_SLOTS);
    expect(lampSlots('traffic_light')).toEqual([
      { color: 'red', index: 0 },
      { color: 'yellow' },
      { color: 'green' },
    ]);
    expect(lampSlots('drag_tree')).toEqual([
      { color: 'amber', index: 0 },
      { color: 'amber', index: 1 },
      { color: 'amber', index: 2 },
      { color: 'green' },
      { color: 'red', index: 0 },
    ]);
  });

  it('hold the limits of the track schema', () => {
    const { startLightType, startLightOutputs, startLightLeds } = trackSchema.$defs;
    expect(startLightType.enum).toEqual(LIGHT_TYPES);
    expect(startLightOutputs.properties.ambers.maxItems).toBe(AMBER_LIGHTS);
    expect(startLightLeds.properties.ambers.maxItems).toBe(AMBER_LIGHTS);
    const count = (type: (typeof LIGHT_TYPES)[number], color: string) =>
      lampSlots(type).filter((slot) => slot.color === color).length;
    // The schema's rules per type: one red for a traffic light and a drag
    // tree, ambers only for a drag tree, no yellow for it.
    for (const defs of [startLightOutputs, startLightLeds]) {
      const [drag, traffic] = defs.allOf.filter((rule) => 'if' in rule);
      expect(drag.if?.properties.type.const).toBe('drag_tree');
      expect(drag.then?.properties.red.maxItems).toBe(count('drag_tree', 'red'));
      expect(drag.else?.properties.ambers.maxItems).toBe(count('traffic_light', 'amber'));
      expect(traffic.then?.properties.red.maxItems).toBe(count('traffic_light', 'red'));
    }
    expect(count('drag_tree', 'yellow')).toBe(0);
    expect(count('f1', 'amber')).toBe(0);
  });

  it('are named by their type: one red is just red', () => {
    expect(lampText({ color: 'red', index: 1 }, 'f1')).toEqual({
      key: 'profiles.light_red',
      params: { number: 2 },
    });
    expect(lampText({ color: 'red', index: 0 }, 'traffic_light')).toEqual({
      key: 'profiles.light_type.red',
      params: {},
    });
    expect(lampText({ color: 'amber', index: 2 }, 'drag_tree')).toEqual({
      key: 'profiles.light_type.amber',
      params: { number: 3 },
    });
    expect(lampText({ color: 'green' }, 'drag_tree').key).toBe('profiles.light_green');
    expect(lampText({ color: 'yellow' }, 'f1').key).toBe('profiles.light_yellow');
  });
});

describe('lampDevices', () => {
  it('offers the devices with outputs, not the simulator', () => {
    const form = addDevice(newTrackForm(), 'cockpitxp_arduino_due', 'Due');
    expect(lampDevices(form)).toEqual([{ id: 'due', name: 'Due', main: false }]);
    expect(lampDevices(newTrackForm())).toEqual([]);
  });
});

describe('proposedLightDevice', () => {
  it('proposes the main device if it can have lamps, else the first that can', () => {
    expect(proposedLightDevice(dueAndBox())).toBe('due');
    const form = addDevice(newTrackForm(), 'cockpitxp_usb_box', 'Box');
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

describe('setLightType', () => {
  /** A Due with a five-light start light whose every lamp is wired. */
  function allWired(): TrackForm {
    let form = addStartLight(dueAndBox(), 'due');
    LAMP_SLOTS.forEach((slot, index) => {
      form = setLamp(form, 'due', 0, slot, { number: index + 1, level: 'high' });
    });
    return form;
  }
  const numbers = (form: TrackForm) => {
    const light = trackLights(form)[0].light!;
    return lampSlots(light.type).map((slot) => lampOf(light, slot).number);
  };

  it('keeps the lamps the new type has and drops the rest', () => {
    const traffic = setLightType(allWired(), 'due', 0, 'traffic_light');
    expect(trackLights(traffic)[0].light?.type).toBe('traffic_light');
    // Red 1, yellow, green.
    expect(numbers(traffic)).toEqual([1, 7, 6]);
    const back = setLightType(traffic, 'due', 0, 'f1');
    expect(numbers(back)).toEqual([1, null, null, null, null, 6, 7]);
    const drag = setLightType(allWired(), 'due', 0, 'drag_tree');
    // Ambers 1 to 3, green, red.
    expect(numbers(drag)).toEqual([null, null, null, 6, 1]);
    expect(lampOf(trackLights(drag)[0].light!, { color: 'yellow' }).number).toBeNull();
  });

  it('drops the ambers of a drag tree', () => {
    let form = setLightType(addStartLight(dueAndBox(), 'due'), 'due', 0, 'drag_tree');
    form = setLamp(form, 'due', 0, { color: 'amber', index: 1 }, { number: 9 });
    expect(numbers(form)).toEqual([null, 9, null, null, null]);
    expect(lightProblems(trackProblems(form), 1)).toEqual([]);
    const f1 = setLightType(form, 'due', 0, 'f1');
    expect(lampOf(trackLights(f1)[0].light!, { color: 'amber', index: 1 }).number).toBeNull();
    expect(lightProblems(trackProblems(f1), 1)).toEqual([
      { key: 'profiles.lights.problem.no_lamp', params: { number: 1 } },
    ]);
  });

  it('lays out an LED light as its type when it was as spread', () => {
    const withLeds = {
      ...dueAndBox(),
      devices: [...dueAndBox().devices, newDeviceForm('leds', 'LEDs', 'adalight')],
    };
    const form = setLightType(withLeds, 'leds', 0, 'drag_tree');
    const light = form.devices[2].ledLight;
    expect(light.type).toBe('drag_tree');
    expect(light.lamps).toEqual(distributedLamps({ rows: 1, columns: 50 }, 'drag_tree'));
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

  it('offers a test of every lamp of its type', () => {
    expect(testLamps('f1').map(({ lamp }) => lamp)).toEqual([
      'red_1',
      'red_2',
      'red_3',
      'red_4',
      'red_5',
      'green',
      'yellow',
    ]);
    expect(testLamps('traffic_light').map(({ lamp }) => lamp)).toEqual([
      'red_1',
      'yellow',
      'green',
    ]);
    expect(testLamps('drag_tree')).toEqual([
      { slot: { color: 'amber', index: 0 }, lamp: 'amber_1' },
      { slot: { color: 'amber', index: 1 }, lamp: 'amber_2' },
      { slot: { color: 'amber', index: 2 }, lamp: 'amber_3' },
      { slot: { color: 'green' }, lamp: 'green' },
      { slot: { color: 'red', index: 0 }, lamp: 'red_1' },
    ]);
  });
});

describe('a Bepfe-Impulselektronik', () => {
  it('carries no lamps on its relays', () => {
    const form = dueAndBox();
    form.devices[1].kind = 'bepfe';
    expect(lampDevices(form).map((device) => device.id)).toEqual(['due']);
    form.devices[0].kind = 'bepfe';
    expect(canAddStartLight(form)).toBe(false);
  });
});
