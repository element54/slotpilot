// A start light of addressable LEDs as the track profile editor edits it
// (`LedLightFields.svelte`): a strip or a matrix, which LEDs each lamp has,
// how bright they are; spreading the lamps over the LEDs, keeping them when
// the size changes, and how long one picture takes on the serial port.
// LEDs are numbered from 1 as seen from the front, row by row from the top
// left, however they are wired (the service follows the wire).

import { limits } from './limits';
import type { components } from './api-types';
import {
  AMBER_LIGHTS,
  RED_LIGHTS,
  hasSlot,
  lampOf,
  lampSlots,
  type LampSlot,
  type LightType,
} from './lamps';

type Schemas = components['schemas'];

type LedLightFile = Schemas['TrackProfileStartLightLeds'];
type AdalightFile = Extract<Schemas['TrackProfileController'], { kind: 'adalight' }>;

/** The most LEDs a light has, how bright it is unless set otherwise (in
 * percent), and the speeds of its serial port (baud), the first the usual:
 * those of the store (Rust, `MAX_LEDS`, `LED_BRIGHTNESS`, `LED_BAUDS`),
 * tested against the track schema. */
export const MAX_LEDS = limits.leds;
export const LED_BRIGHTNESS = 50;
export type LedBaud = NonNullable<AdalightFile['baud']>;
export const LED_BAUDS: readonly LedBaud[] = [
  115200, 230400, 250000, 460800, 500000, 576000, 921600, 1000000, 1500000, 2000000,
];

/** Whether WLED can be switched to the speed (the store's `WLED_BAUDS`). */
export function wledBaud(baud: LedBaud): boolean {
  return baud !== 250000 && baud !== 2000000;
}

/** A corner of a matrix, seen from the front. */
export type Corner = Extract<Schemas['TrackProfileLedShape'], { kind: 'matrix' }>['start'];
export const CORNERS: readonly Corner[] = ['top_left', 'top_right', 'bottom_left', 'bottom_right'];

/** The LEDs of each lamp, by number; those of lamps the light's type does
 * not have are empty. */
export interface LedLamps {
  /** Red 1 to 5; a traffic light and a drag tree have only red 1. */
  red: number[][];
  /** A drag tree's amber 1 to 3, from the top. */
  ambers: number[][];
  green: number[];
  yellow: number[];
}

/** An LED light as the form edits it; the fields of the shape not chosen
 * are kept for switching back. */
export interface LedLightForm {
  shape: 'strip' | 'matrix';
  leds: number | null;
  rows: number | null;
  columns: number | null;
  start: Corner;
  zigzag: boolean;
  /** Which lamps it has. */
  type: LightType;
  lamps: LedLamps;
  /** Whether yellow (a drag tree's ambers) flashes during a pause. */
  yellowBlinks: boolean;
  /** In percent. */
  brightness: number | null;
}

/** How many rows and columns of LEDs there are; a strip is one row. */
export interface LedSize {
  rows: number;
  columns: number;
}

type Shape = Pick<LedLightForm, 'shape' | 'leds' | 'rows' | 'columns'>;

/** The size the fields give; `null` unless it is whole and has 1 to
 * `MAX_LEDS` LEDs. */
export function ledSize(form: Shape): LedSize | null {
  const size =
    form.shape === 'strip'
      ? { rows: 1, columns: form.leds ?? 0 }
      : { rows: form.rows ?? 0, columns: form.columns ?? 0 };
  const whole = (value: number) => Number.isInteger(value) && value >= 1;
  return whole(size.rows) && whole(size.columns) && size.rows * size.columns <= MAX_LEDS
    ? size
    : null;
}

/** Lamps without LEDs. */
function noLamps(): LedLamps {
  return {
    red: Array.from({ length: RED_LIGHTS }, () => []),
    ambers: Array.from({ length: AMBER_LIGHTS }, () => []),
    green: [],
    yellow: [],
  };
}

/** The lamps that take an area each when spread, in order along the
 * longer side; five-light start lights' green and yellow light all of them. */
const AREAS: Record<LightType, readonly LampSlot[]> = {
  f1: lampSlots('f1').filter((slot) => slot.color === 'red'),
  traffic_light: lampSlots('traffic_light'),
  drag_tree: lampSlots('drag_tree'),
};

/** The lamps of a light of `type` spread over the LEDs: five-light start
 * lights' red 1 to 5 on five equal areas along the longer side (what is left
 * over stays dark, half of it at each end), green and yellow on all of them;
 * a traffic light's red, yellow and green on three areas, a drag tree's
 * ambers 1 to 3, green and red on five. With fewer LEDs there than areas,
 * some lamps share one. */
export function distributedLamps({ rows, columns }: LedSize, type: LightType = 'f1'): LedLamps {
  const areas = AREAS[type];
  const along = Math.max(rows, columns);
  const width = Math.floor(along / areas.length);
  const before = Math.floor((along % areas.length) / 2);
  const inArea = (place: number, area: number) =>
    width === 0
      ? place === Math.floor((area * along) / areas.length)
      : Math.floor((place - before) / width) === area && place >= before;
  let lamps = noLamps();
  areas.forEach((slot, area) => {
    const leds = Array.from({ length: rows * columns }, (_, index) => index + 1).filter((led) => {
      const row = Math.floor((led - 1) / columns);
      const column = (led - 1) % columns;
      return inArea(columns >= rows ? column : row, area);
    });
    lamps = withLeds(lamps, slot, leds);
  });
  if (type === 'f1') {
    const all = [...new Set(lamps.red.flat())].sort((a, b) => a - b);
    lamps = { ...lamps, green: all, yellow: [...all] };
  }
  return lamps;
}

/** The lamps with `leds` for the lamp `slot`. */
function withLeds(lamps: LedLamps, slot: LampSlot, leds: number[]): LedLamps {
  switch (slot.color) {
    case 'red':
      return { ...lamps, red: lamps.red.map((each, i) => (i === slot.index ? leds : each)) };
    case 'amber':
      return {
        ...lamps,
        ambers: lamps.ambers.map((each, i) => (i === slot.index ? leds : each)),
      };
    default:
      return { ...lamps, [slot.color]: leds };
  }
}

/** A new LED light of `type`: a strip of 50 LEDs with the lamps spread
 * over it. */
export function newLedLight(type: LightType = 'f1'): LedLightForm {
  return {
    shape: 'strip',
    leds: 50,
    rows: 8,
    columns: 32,
    start: 'top_left',
    zigzag: true,
    type,
    lamps: distributedLamps({ rows: 1, columns: 50 }, type),
    yellowBlinks: true,
    brightness: LED_BRIGHTNESS,
  };
}

/** The form of a light from the file; one without a type is
 * five-light start lights. */
export function ledLightForm(file: LedLightFile): LedLightForm {
  const usual = newLedLight();
  const shape = file.shape;
  return {
    ...usual,
    ...(shape.kind === 'strip'
      ? { shape: 'strip', leds: shape.leds }
      : {
          shape: 'matrix',
          rows: shape.rows,
          columns: shape.columns,
          start: shape.start,
          zigzag: shape.zigzag,
        }),
    type: file.type ?? 'f1',
    lamps: {
      red: Array.from({ length: RED_LIGHTS }, (_, index) => [...(file.red?.[index] ?? [])]),
      ambers: Array.from({ length: AMBER_LIGHTS }, (_, index) => [...(file.ambers?.[index] ?? [])]),
      green: [...(file.green ?? [])],
      yellow: [...(file.yellow ?? [])],
    },
    yellowBlinks: file.yellow_blinks ?? true,
    brightness: file.brightness ?? LED_BRIGHTNESS,
  };
}

/** The lamps of a list without those that have no LEDs after the last
 * with any. */
const trimmed = (lamps: number[][]) =>
  lamps.slice(0, lamps.findLastIndex((leds) => leds.length > 0) + 1);

/** The file for a light without problems: only the lamps its type has,
 * red and amber lights without LEDs after the last with any left out, the
 * type only if it is not five-light start lights. */
export function ledLightFile(form: LedLightForm): LedLightFile {
  const has = (slot: LampSlot) => hasSlot(form.type, slot);
  const { lamps } = form;
  const reds = trimmed(lamps.red.filter((_, index) => has({ color: 'red', index })));
  const ambers = trimmed(lamps.ambers.filter((_, index) => has({ color: 'amber', index })));
  const green = has({ color: 'green' }) ? lamps.green : [];
  const yellow = has({ color: 'yellow' }) ? lamps.yellow : [];
  return {
    kind: 'leds',
    ...(form.type === 'f1' ? {} : { type: form.type }),
    shape:
      form.shape === 'strip'
        ? { kind: 'strip', leds: form.leds ?? 0 }
        : {
            kind: 'matrix',
            rows: form.rows ?? 0,
            columns: form.columns ?? 0,
            start: form.start,
            zigzag: form.zigzag,
          },
    ...(reds.length > 0 ? { red: reds } : {}),
    ...(ambers.length > 0 ? { ambers } : {}),
    ...(green.length > 0 ? { green } : {}),
    ...(yellow.length > 0 ? { yellow } : {}),
    ...(form.yellowBlinks ? {} : { yellow_blinks: false }),
    brightness: form.brightness ?? LED_BRIGHTNESS,
  };
}

/** Whether any lamp of the light's type has an LED. */
export function hasLed(light: LedLightForm): boolean {
  return lampSlots(light.type).some((slot) => ledsOf(light.lamps, slot).length > 0);
}

/** The LEDs of lamp `slot`. */
export function ledsOf(lamps: LedLamps, slot: LampSlot): number[] {
  return lampOf(lamps, slot) ?? [];
}

const sameLamps = (a: LedLamps, b: LedLamps) => JSON.stringify(a) === JSON.stringify(b);

/** Changes the size or wiring: lamps as they were spread are spread over
 * the new size, others keep their LEDs at the same row and column as far
 * as they are still there. While a field holds no size the lamps stay. */
export function reshaped(form: LedLightForm, change: Partial<LedLightForm>): LedLightForm {
  const next = { ...form, ...change };
  const [before, after] = [ledSize(form), ledSize(next)];
  if (before === null || after === null) return next;
  if (before.rows === after.rows && before.columns === after.columns) return next;
  if (sameLamps(form.lamps, distributedLamps(before, form.type)) || !hasLed(form)) {
    return { ...next, lamps: distributedLamps(after, form.type) };
  }
  const moved = (leds: number[]) =>
    leds
      .map((led) => ({
        row: Math.floor((led - 1) / before.columns),
        column: (led - 1) % before.columns,
      }))
      .filter(({ row, column }) => row < after.rows && column < after.columns)
      .map(({ row, column }) => row * after.columns + column + 1);
  return {
    ...next,
    lamps: {
      red: form.lamps.red.map(moved),
      ambers: form.lamps.ambers.map(moved),
      green: moved(form.lamps.green),
      yellow: moved(form.lamps.yellow),
    },
  };
}

/** Spreads the lamps over the LEDs again. */
export function redistributed(form: LedLightForm): LedLightForm {
  const size = ledSize(form);
  return size === null ? form : { ...form, lamps: distributedLamps(size, form.type) };
}

/** Changes the light's type. Lamps as they were spread (or without any
 * LED) are spread anew as the new type's; else the lamps the new type has
 * keep their LEDs and the others lose them. */
export function withLedType(form: LedLightForm, type: LightType): LedLightForm {
  if (type === form.type) return form;
  const size = ledSize(form);
  if (
    size !== null &&
    (!hasLed(form) || sameLamps(form.lamps, distributedLamps(size, form.type)))
  ) {
    return { ...form, type, lamps: distributedLamps(size, type) };
  }
  const lamps = lampSlots(type).reduce(
    (kept, slot) => withLeds(kept, slot, [...ledsOf(form.lamps, slot)]),
    noLamps(),
  );
  return { ...form, type, lamps };
}

/** Gives LED `led` to the lamp `slot` (`on`) or takes it away; the other
 * lamps keep it. */
export function assigned(
  form: LedLightForm,
  slot: LampSlot,
  led: number,
  on: boolean,
): LedLightForm {
  const now = ledsOf(form.lamps, slot);
  if (now.includes(led) === on) return form;
  const leds = on ? [...now, led].sort((a, b) => a - b) : now.filter((each) => each !== led);
  return { ...form, lamps: withLeds(form.lamps, slot, leds) };
}

/** The lamps of each LED, the first LED first: the numbers of its reds
 * and ambers (from 1), whether green and yellow. */
export function lampsByLed(
  form: LedLightForm,
): { reds: number[]; ambers: number[]; green: boolean; yellow: boolean }[] {
  const size = ledSize(form);
  if (size === null) return [];
  const cells = Array.from({ length: size.rows * size.columns }, () => ({
    reds: [] as number[],
    ambers: [] as number[],
    green: false,
    yellow: false,
  }));
  form.lamps.red.forEach((leds, index) => {
    for (const led of leds) cells[led - 1]?.reds.push(index + 1);
  });
  form.lamps.ambers.forEach((leds, index) => {
    for (const led of leds) cells[led - 1]?.ambers.push(index + 1);
  });
  for (const color of ['green', 'yellow'] as const) {
    for (const led of form.lamps[color]) {
      const cell = cells[led - 1];
      if (cell) cell[color] = true;
    }
  }
  return cells;
}

/** How long one picture takes on the serial port, in ms: 6 bytes and 3
 * per LED, each of 10 bits. */
export function pictureMs(leds: number, baud: number): number {
  return ((leds * 3 + 6) * 10_000) / baud;
}
