// The own settings of the blocks built in: their fields as a layout's form
// describes them (lib/form/described.ts), labelled with SlotPilot's texts
// in every language, as a field of a package would be, and read back from
// the values the block's interface gives (`BlockApi.options`): switches,
// texts, whole numbers and choices. See docs/development/views.md, "The
// blocks of the race" and "The blocks of design".

import type {
  ChoiceField,
  FormValues,
  NumberField,
  SwitchField,
  Text,
  TextField,
} from '../form/described';
import { languages, translate, type MessageKey } from '../i18n';

/** SlotPilot's text of `key` in every language, as a form's label. */
export function messageText(key: MessageKey): Text {
  return Object.fromEntries(languages.map((language) => [language, translate(language, key)]));
}

/** A setting of yes or no, on unless `on` is false. */
export function switchSetting(key: string, label: MessageKey, on = true): SwitchField {
  return { type: 'switch', key, label: messageText(label), default: on };
}

/** Whether the switch `key` is on in `options`; `fallback` if they hold
 * no yes or no for it. */
export function isOn(options: Readonly<FormValues>, key: string, fallback = true): boolean {
  const value = options[key];
  return typeof value === 'boolean' ? value : fallback;
}

/** `read` of a block's settings, worked out anew only when they change: a
 * component may read what comes of them often, as the lane cards read
 * their parts once per card. The interface gives the same settings as the
 * same object until they change; other settings of the same values are no
 * change either. */
export function readOnce<T>(
  read: (options: Readonly<FormValues>) => T,
): (options: Readonly<FormValues>) => T {
  let seen: Readonly<FormValues> | null = null;
  let value: T;
  return (options) => {
    if (seen === null || !sameValues(options, seen)) value = read(options);
    seen = options;
    return value;
  };
}

/** Whether settings `a` and `b` hold the same values under the same
 * keys. */
function sameValues(a: Readonly<FormValues>, b: Readonly<FormValues>): boolean {
  if (a === b) return true;
  const keys = Object.keys(a);
  return (
    keys.length === Object.keys(b).length && keys.every((key) => key in b && a[key] === b[key])
  );
}

/** A setting of a text of at most `maxLength` characters, empty unless
 * given; `help` is the line below the field. */
export function textSetting(
  key: string,
  label: MessageKey,
  maxLength: number,
  help?: MessageKey,
): TextField {
  return {
    type: 'text',
    key,
    label: messageText(label),
    max_length: maxLength,
    ...(help === undefined ? {} : { help: messageText(help) }),
  };
}

/** A setting of whole numbers from `min` to `max`, `value` by default. */
export function numberSetting(
  key: string,
  label: MessageKey,
  range: { min: number; max: number; value: number },
): NumberField {
  return {
    type: 'number',
    key,
    label: messageText(label),
    default: range.value,
    min: range.min,
    max: range.max,
    step: 1,
  };
}

/** A setting of one of `options` (each a value and the key of its label),
 * `value` by default, else the first. */
export function choiceSetting(
  key: string,
  label: MessageKey,
  options: readonly (readonly [value: string, label: MessageKey])[],
  value: string = options[0][0],
): ChoiceField {
  return {
    type: 'choice',
    key,
    label: messageText(label),
    default: value,
    options: options.map(([value, text]) => ({ value, label: messageText(text) })),
  };
}

/** The value of the choice `key` in `options` if it is one of `values`,
 * else `fallback`, the first of them unless given. */
export function chosen<V extends string>(
  options: Readonly<FormValues>,
  key: string,
  values: readonly V[],
  fallback: V = values[0],
): V {
  const value = options[key];
  return values.find((each) => each === value) ?? fallback;
}

/** The text `key` in `options`; empty if they hold none. */
export function textOf(options: Readonly<FormValues>, key: string): string {
  const value = options[key];
  return typeof value === 'string' ? value : '';
}

/** The whole number `key` in `options`, kept within `min` to `max`;
 * `value` of `range` if they hold no number. */
export function numberOf(
  options: Readonly<FormValues>,
  key: string,
  range: { min: number; max: number; value: number },
): number {
  const value = options[key];
  if (typeof value !== 'number' || !Number.isFinite(value)) return range.value;
  return Math.min(range.max, Math.max(range.min, Math.round(value)));
}
