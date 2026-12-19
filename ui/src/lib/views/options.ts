// A view's own settings, those its entry in the directory describes
// (`ViewEntry.settings`), on their way through links and presets. A link
// carries them as `o.<key>=<value>`, a preset as its field `options`; both
// hold them as texts, unchecked, as `ViewSettings.options` does. Read, they
// are kept whatever view they belong to, so that the arrow keys step on
// with them; written, only those of the view shown go out, and only where
// they are valid and not the default. The view gets their values by its
// description (`viewOptions`), a block those a layout gives it
// (`blockOptions`). See docs/development/views.md, "Own settings in links
// and presets" and "Blocks".

import {
  allFields,
  defaultValues,
  fieldProblem,
  type DescribedField,
  type FieldValue,
  type FormDescription,
  type FormValues,
} from '../form/described';
import { SETTING_KEY, viewSettingKinds } from './directory';

/** What a link's parameter of an own setting starts with. */
export const OPTION_PREFIX = 'o.';

/** A view's own settings as a link or preset holds them: texts by key. */
export type RawOptions = Readonly<Record<string, string>>;

/** The fields of `description` a link or preset may give a value. */
function givenFields(description: FormDescription): DescribedField[] {
  return allFields(description).filter((field) =>
    (viewSettingKinds as readonly string[]).includes(field.type),
  );
}

/** How a link writes a switch that is on, and one that is off. */
const SWITCH_TEXT = { on: 'on', off: 'off' } as const;

/** A raw option (as a link gives it) as a value of `type`; `undefined` for
 * none. */
function rawValue(type: string, raw: string | undefined): FieldValue | undefined {
  if (raw === undefined || raw === '') return undefined;
  if (type === 'switch') {
    return raw === SWITCH_TEXT.on ? true : raw === SWITCH_TEXT.off ? false : undefined;
  }
  if (type !== 'number') return raw;
  const number = Number(raw);
  return Number.isFinite(number) ? number : undefined;
}

/** A value a layout gives a block's setting (a text, a number, yes or no)
 * as a value of `type`; `undefined` for none of its kind. */
function layoutValue(type: string, given: unknown): FieldValue | undefined {
  switch (type) {
    case 'number':
      return typeof given === 'number' && Number.isFinite(given) ? given : undefined;
    case 'switch':
      return typeof given === 'boolean' ? given : undefined;
    default:
      return typeof given === 'string' && given !== '' ? given : undefined;
  }
}

/** A value of a text, number, choice, colour or switch field as a link
 * holds it. */
const optionText = (value: FieldValue): string =>
  typeof value === 'number'
    ? String(value)
    : typeof value === 'boolean'
      ? SWITCH_TEXT[value ? 'on' : 'off']
      : (value as string);

/** For each field of `description` the value `read` gives where that is
 * valid for the field, else its default. */
function optionsOf(
  description: FormDescription,
  read: (field: DescribedField) => FieldValue | undefined,
): FormValues {
  const values = defaultValues(description);
  for (const field of givenFields(description)) {
    const value = read(field);
    if (value !== undefined && fieldProblem(field, value) === null) values[field.key] = value;
  }
  return values;
}

/**
 * The own settings of a view: for each field its value as given in `raw`
 * where that is valid for the field, else its default; what the
 * description does not name is left out. Only texts, numbers, choices,
 * colours and switches (`on`, `off`) can be given.
 */
export function viewOptions(description: FormDescription, raw: RawOptions): FormValues {
  return optionsOf(description, (field) =>
    Object.hasOwn(raw, field.key) ? rawValue(field.type, raw[field.key]) : undefined,
  );
}

/**
 * The own settings of a block as a layout gives them (`given`: a text, a
 * number, yes or no by key): for each field of `description` the value
 * given where it is of the field's kind and valid, else its default. Keys
 * the description does not name are ignored, as are fonts, images and
 * secrets.
 */
export function blockOptions(
  description: FormDescription,
  given: Readonly<Record<string, unknown>>,
): FormValues {
  return optionsOf(description, (field) =>
    Object.hasOwn(given, field.key) ? layoutValue(field.type, given[field.key]) : undefined,
  );
}

/** The own settings a link gives (`o.<key>=<value>`), as given; keys of
 * another form are dropped, and of a key given twice the first counts. */
export function linkOptions(params: URLSearchParams): Record<string, string> {
  const options: Record<string, string> = {};
  for (const [name, value] of params) {
    if (!name.startsWith(OPTION_PREFIX)) continue;
    const key = name.slice(OPTION_PREFIX.length);
    if (SETTING_KEY.test(key) && !Object.hasOwn(options, key)) options[key] = value;
  }
  return options;
}

/** The own settings written for a view with `description`: those it
 * describes whose value is valid and not the default, as texts, in the
 * order of the description. */
export function writtenOptions(
  description: FormDescription,
  raw: RawOptions,
): Record<string, string> {
  const values = viewOptions(description, raw);
  const defaults = defaultValues(description);
  const written: Record<string, string> = {};
  for (const field of givenFields(description)) {
    const value = values[field.key];
    if (value === null || value === '' || value === defaults[field.key]) continue;
    written[field.key] = optionText(value);
  }
  return written;
}

/** The parameters of a link for the own settings of a view with
 * `description` (`writtenOptions`), their values encoded. */
export function optionsQuery(description: FormDescription, raw: RawOptions): string[] {
  return Object.entries(writtenOptions(description, raw)).map(
    ([key, value]) => `${OPTION_PREFIX}${key}=${encodeURIComponent(value)}`,
  );
}

/** The parameters of a link for own settings kept as they came (`raw`),
 * as for a view not known yet: each key with its text, encoded. */
export function rawOptionsQuery(raw: RawOptions): string[] {
  return Object.entries(raw).map(
    ([key, value]) => `${OPTION_PREFIX}${key}=${encodeURIComponent(value)}`,
  );
}

/** The own settings a preset stores (its field `options`): texts, and
 * numbers as texts, of keys of the right form; none for anything else. */
export function presetOptions(stored: unknown): Record<string, string> {
  if (typeof stored !== 'object' || stored === null || Array.isArray(stored)) return {};
  const options: Record<string, string> = {};
  for (const [key, value] of Object.entries(stored)) {
    if (!SETTING_KEY.test(key)) continue;
    if (typeof value === 'string') options[key] = value;
    else if (typeof value === 'number' && Number.isFinite(value)) options[key] = String(value);
  }
  return options;
}

/** Whether a view has own settings to set up: a field in its description.
 * Those built in have none, so the chooser shows no section for them. */
export function hasOwnSettings(description: FormDescription): boolean {
  return allFields(description).length > 0;
}

/** The own settings with what the chooser's form for a view with
 * `description` holds (`values`): a value that is empty, invalid or the
 * default drops its key, so that the default applies; keys the form does
 * not hold stay as they are. */
export function formOptions(
  description: FormDescription,
  values: FormValues,
  raw: RawOptions,
): Record<string, string> {
  const options: Record<string, string> = { ...raw };
  const defaults = defaultValues(description);
  for (const field of givenFields(description)) {
    if (!Object.hasOwn(values, field.key)) continue;
    const value = values[field.key];
    const kept =
      value !== null &&
      value !== '' &&
      value !== defaults[field.key] &&
      fieldProblem(field, value) === null;
    if (kept) options[field.key] = optionText(value);
    else delete options[field.key];
  }
  return options;
}
