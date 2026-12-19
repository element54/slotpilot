import { describe, expect, it } from 'vitest';
import trackSchema from '../../../schemas/slotpilot.track.v2.schema.json';
import {
  CORNERS,
  LED_BAUDS,
  LED_BRIGHTNESS,
  MAX_LEDS,
  assigned,
  distributedLamps,
  hasLed,
  lampsByLed,
  ledLightFile,
  ledLightForm,
  ledSize,
  newLedLight,
  withLedType,
  pictureMs,
  redistributed,
  reshaped,
  wledBaud,
} from './ledLight';

describe('the limits', () => {
  it('are those the track schema states', () => {
    const { ledLamp, ledShape, startLightLeds, controller } = trackSchema.$defs;
    expect(ledLamp.items.maximum).toBe(MAX_LEDS);
    expect(startLightLeds.properties.brightness.default).toBe(LED_BRIGHTNESS);
    expect(ledShape.oneOf[1].properties.start?.enum).toEqual(CORNERS);
    const adalight = controller.oneOf.find((each) => each.properties.kind.const === 'adalight');
    expect(adalight?.properties).toHaveProperty('baud.enum', LED_BAUDS);
    expect(adalight).toHaveProperty('then.properties.baud.enum', LED_BAUDS.filter(wledBaud));
  });
});

describe('distributedLamps', () => {
  it('puts the reds on five equal areas, green and yellow on all of them', () => {
    const { red, green, yellow } = distributedLamps({ rows: 1, columns: 10 });
    expect(red).toEqual([
      [1, 2],
      [3, 4],
      [5, 6],
      [7, 8],
      [9, 10],
    ]);
    expect(green).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    expect(yellow).toEqual(green);
  });

  it('leaves what is left over dark at both ends', () => {
    const { red, green } = distributedLamps({ rows: 1, columns: 13 });
    expect(red).toEqual([
      [2, 3],
      [4, 5],
      [6, 7],
      [8, 9],
      [10, 11],
    ]);
    expect(green).toEqual([2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
  });

  it('divides the longer side of a matrix', () => {
    expect(distributedLamps({ rows: 2, columns: 5 }).red).toEqual([
      [1, 6],
      [2, 7],
      [3, 8],
      [4, 9],
      [5, 10],
    ]);
    expect(distributedLamps({ rows: 5, columns: 2 }).red[1]).toEqual([3, 4]);
    const panel = distributedLamps({ rows: 8, columns: 32 });
    expect(panel.red.map((leds) => leds.length)).toEqual([48, 48, 48, 48, 48]);
    expect(panel.red[0].slice(0, 7)).toEqual([2, 3, 4, 5, 6, 7, 34]);
  });

  it('shares LEDs among the reds when there are fewer than five', () => {
    expect(distributedLamps({ rows: 1, columns: 1 }).red).toEqual([[1], [1], [1], [1], [1]]);
    expect(distributedLamps({ rows: 1, columns: 3 }).red).toEqual([[1], [1], [2], [2], [3]]);
  });
});

describe('distributedLamps of a type', () => {
  it('lays out a traffic light in three areas: red, yellow, green', () => {
    expect(distributedLamps({ rows: 1, columns: 7 }, 'traffic_light')).toEqual({
      red: [[1, 2], [], [], [], []],
      ambers: [[], [], []],
      yellow: [3, 4],
      green: [5, 6],
    });
  });

  it('lays out a drag tree in five areas: ambers 1 to 3, green, red', () => {
    expect(distributedLamps({ rows: 5, columns: 2 }, 'drag_tree')).toEqual({
      red: [[9, 10], [], [], [], []],
      ambers: [
        [1, 2],
        [3, 4],
        [5, 6],
      ],
      green: [7, 8],
      yellow: [],
    });
  });

  it('is the layout of a new light of the type', () => {
    for (const type of ['f1', 'traffic_light', 'drag_tree'] as const) {
      expect(newLedLight(type)).toMatchObject({
        type,
        lamps: distributedLamps({ rows: 1, columns: 50 }, type),
      });
    }
    expect(newLedLight()).toEqual(newLedLight('f1'));
  });
});

describe('withLedType', () => {
  it('lays out the new type when the lamps were as spread or had no LED', () => {
    const matrix = reshaped(newLedLight(), { shape: 'matrix', rows: 3, columns: 5 });
    const drag = withLedType(matrix, 'drag_tree');
    expect(drag.lamps).toEqual(distributedLamps({ rows: 3, columns: 5 }, 'drag_tree'));
    const empty = {
      ...drag,
      lamps: { red: [[], [], [], [], []], ambers: [[], [], []], green: [], yellow: [] },
    };
    expect(withLedType(empty, 'traffic_light').lamps).toEqual(
      distributedLamps({ rows: 3, columns: 5 }, 'traffic_light'),
    );
  });

  it('keeps the LEDs of the lamps the new type has, else drops them', () => {
    const light = {
      ...newLedLight(),
      lamps: { red: [[1], [2], [], [], []], ambers: [[], [], []], green: [3], yellow: [4] },
    };
    expect(withLedType(light, 'traffic_light')).toMatchObject({
      type: 'traffic_light',
      lamps: { red: [[1], [], [], [], []], ambers: [[], [], []], green: [3], yellow: [4] },
    });
    expect(withLedType(light, 'drag_tree').lamps).toEqual({
      red: [[1], [], [], [], []],
      ambers: [[], [], []],
      green: [3],
      yellow: [],
    });
    expect(withLedType(light, 'f1')).toBe(light);
  });
});

describe('the lamps of each LED', () => {
  it('include the ambers', () => {
    const light = newLedLight('drag_tree');
    const cells = lampsByLed(light);
    expect(cells[0]).toEqual({ reds: [], ambers: [1], green: false, yellow: false });
    expect(cells[49]).toEqual({ reds: [1], ambers: [], green: false, yellow: false });
  });

  it('are given and taken away for an amber too', () => {
    const light = assigned(newLedLight('drag_tree'), { color: 'amber', index: 2 }, 1, true);
    expect(lampsByLed(light)[0].ambers).toEqual([1, 3]);
    expect(lampsByLed(reshaped(light, { leds: 10 }))[0].ambers).toEqual([1, 3]);
  });
});

describe('ledSize', () => {
  it('is null for a size the service refuses', () => {
    const light = newLedLight();
    expect(ledSize(light)).toEqual({ rows: 1, columns: 50 });
    for (const leds of [null, 0, 1.5, MAX_LEDS + 1]) expect(ledSize({ ...light, leds })).toBeNull();
    const matrix = { ...light, shape: 'matrix' as const };
    expect(ledSize({ ...matrix, rows: 32, columns: 32 })).toEqual({ rows: 32, columns: 32 });
    expect(ledSize({ ...matrix, rows: 33, columns: 32 })).toBeNull();
  });
});

describe('assigned', () => {
  it('gives an LED to a lamp and takes it away, leaving the other lamps', () => {
    const before = newLedLight();
    const given = assigned(before, { color: 'red', index: 4 }, 1, true);
    expect(given.lamps.red[4].slice(0, 2)).toEqual([1, 41]);
    expect(lampsByLed(given)[0]).toEqual({ reds: [1, 5], ambers: [], green: true, yellow: true });
    const taken = assigned(given, { color: 'green' }, 1, false);
    expect(lampsByLed(taken)[0]).toEqual({ reds: [1, 5], ambers: [], green: false, yellow: true });
    expect(assigned(taken, { color: 'green' }, 1, false)).toBe(taken);
    expect(before).toEqual(newLedLight());
  });
});

describe('reshaped', () => {
  it('spreads lamps anew that were as spread', () => {
    const light = reshaped(newLedLight(), { leds: 10 });
    expect(light.lamps).toEqual(distributedLamps({ rows: 1, columns: 10 }));
    const matrix = reshaped(light, { shape: 'matrix' });
    expect(matrix.lamps).toEqual(distributedLamps({ rows: 8, columns: 32 }));
  });

  it('keeps lamps chosen by hand where they are', () => {
    let light = reshaped(newLedLight(), { shape: 'matrix', rows: 2, columns: 5 });
    light = {
      ...light,
      lamps: { red: [[6], [5], [], [], []], ambers: [[], [], []], green: [10], yellow: [] },
    };
    const wider = reshaped(light, { columns: 6 });
    expect(wider.lamps).toEqual({
      red: [[7], [5], [], [], []],
      ambers: [[], [], []],
      green: [11],
      yellow: [],
    });
    const lower = reshaped(light, { rows: 1 });
    expect(lower.lamps).toEqual({
      red: [[], [5], [], [], []],
      ambers: [[], [], []],
      green: [],
      yellow: [],
    });
  });

  it('keeps the lamps while the size is none, and when only the wiring changes', () => {
    const light = newLedLight();
    expect(reshaped(light, { leds: null }).lamps).toBe(light.lamps);
    expect(reshaped(light, { start: 'bottom_left' }).lamps).toBe(light.lamps);
  });

  it('can be spread again', () => {
    const light = assigned(newLedLight(), { color: 'green' }, 3, false);
    expect(redistributed(light)).toEqual(newLedLight());
  });
});

describe('the file', () => {
  it('reads back as it was written', () => {
    const strip = newLedLight();
    expect(ledLightForm(ledLightFile(strip))).toEqual(strip);
    const matrix = {
      ...reshaped(strip, { shape: 'matrix', rows: 3, columns: 4 }),
      start: 'bottom_right' as const,
      zigzag: false,
      yellowBlinks: false,
      brightness: 7,
    };
    const file = ledLightFile(matrix);
    expect(file.shape).toEqual({
      kind: 'matrix',
      rows: 3,
      columns: 4,
      start: 'bottom_right',
      zigzag: false,
    });
    expect(ledLightForm(file)).toEqual({ ...matrix, leds: 50 });
  });

  it('reads a light without a type as five-light start lights and writes it so', () => {
    const file = ledLightFile(newLedLight());
    expect(file).not.toHaveProperty('type');
    expect(file).not.toHaveProperty('ambers');
    const form = ledLightForm(file);
    expect(form.type).toBe('f1');
    expect(form.lamps.ambers).toEqual([[], [], []]);
  });

  it('reads back each type, writing only the lamps it has', () => {
    const drag: ReturnType<typeof ledLightFile> = {
      kind: 'leds',
      shape: { kind: 'strip', leds: 50 },
      type: 'drag_tree',
      red: [[1]],
      ambers: [[2], [], [3]],
      green: [4],
      brightness: 50,
    };
    const form = ledLightForm(drag);
    expect(form.type).toBe('drag_tree');
    expect(ledLightFile(form)).toEqual(drag);
    // An empty yellow as the store may write it reads the same.
    expect(ledLightFile(ledLightForm({ ...drag, yellow: [] }))).toEqual(drag);
    expect(hasLed({ ...form, lamps: { ...form.lamps, red: [[]], green: [] } })).toBe(true);
    // Lamps the type does not have are not written.
    const extra = { ...form, lamps: { ...form.lamps, yellow: [5], red: [[1], [6], [], [], []] } };
    expect(ledLightFile(extra)).toEqual(drag);
    expect(
      hasLed({ ...form, lamps: { ...extra.lamps, red: [[], [6]], ambers: [], green: [] } }),
    ).toBe(false);
    const traffic = {
      ...ledLightFile(newLedLight('traffic_light')),
      yellow_blinks: false,
    };
    expect(traffic).toMatchObject({ type: 'traffic_light', red: [expect.any(Array)] });
    expect(ledLightFile(ledLightForm(traffic))).toEqual(traffic);
  });

  it('leaves out ambers without LEDs after the last with any', () => {
    const light = {
      ...newLedLight('drag_tree'),
      lamps: { red: [[], [], [], [], []], ambers: [[], [4], []], green: [], yellow: [] },
    };
    expect(ledLightFile(light).ambers).toEqual([[], [4]]);
    expect(ledLightFile(light)).not.toHaveProperty('red');
  });

  it('leaves out lamps without LEDs, but keeps the places of the reds', () => {
    const light = {
      ...newLedLight(),
      lamps: { red: [[1], [], [2], [], []], ambers: [[], [], []], green: [], yellow: [] },
    };
    const file = ledLightFile(light);
    expect(file.red).toEqual([[1], [], [2]]);
    expect(file).not.toHaveProperty('green');
    expect(ledLightForm(file).lamps).toEqual(light.lamps);
  });
});

describe('pictureMs', () => {
  it('counts 3 bytes per LED and 6 more, 10 bits each', () => {
    expect(pictureMs(50, 115200)).toBeCloseTo(13.54, 2);
    expect(pictureMs(256, 115200)).toBeCloseTo(67.19, 2);
    expect(pictureMs(1024, 1000000)).toBeCloseTo(30.78, 2);
  });
});
