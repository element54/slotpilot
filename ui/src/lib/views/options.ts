// A view's own settings, those its entry in the directory describes
// (`ViewEntry.settings`), on their way through links and presets. A link
// carries them as `o.<key>=<value>`, a preset as its field `options`; both
// hold them as texts, unchecked, as `ViewSettings.options` does. Read, they
// are kept whatever view they belong to, so that the arrow keys step on
// with them; written, only those of the view shown go out, and only where
// they are valid and not the default. The view gets their values by its
// description (`viewOptions`). See docs/development/views.md, "Own
// settings in links and presets".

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

/** A raw option (as a link gives it) as a value of `type`; `undefined` for
 * none. */
function rawValue(type: string, raw: string | undefined): FieldValue | undefined {
  if (raw === undefined || raw === '') return undefined;
  if (type !== 'number') return raw;
  const number = Number(raw);
  return Number.isFinite(number) ? number : undefined;
}

/** A value of a text, number, choice or colour field as a link holds it. */
const optionText = (value: FieldValue): string =>
  typeof value === 'number' ? String(value) : (value as string);

/**
 * The own settings of a view: for each field its value as given in `raw`
 * where that is valid for the field, else its default; what the
 * description does not name is left out. Only texts, numbers, choices and
 * colours can be given.
 */
export function viewOptions(description: FormDescription, raw: RawOptions): FormValues {
  const values = defaultValues(description);
  for (const field of givenFields(description)) {
    if (!Object.hasOwn(raw, field.key)) continue;
    const value = rawValue(field.type, raw[field.key]);
    if (value !== undefined && fieldProblem(field, value) === null) values[field.key] = value;
  }
  return values;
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
