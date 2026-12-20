// Forms made from a description: a list of fields (and groups of fields)
// as plain JSON, so that a package's manifest can carry one unchanged. Each
// field has a key, a kind and a label (in one text or one per language);
// this file holds the values a form starts with, what is wrong with a
// value, what a form gives back, and the description of a theme's design
// values. `DescribedForm.svelte` shows a description with one component
// per kind (`ui/src/form/`). See docs/development/ui.md, "Forms from a
// description".

import { bundledFont } from '../bundledFonts';
import {
  baseValue,
  designValue,
  designValueGroups,
  publicDesignValues,
  type Area,
  type DesignValue,
  type DesignValueKind,
  type SchemeValues,
} from '../designValues';
import type { ImageChange } from '../imageChange';
import { formatNumber } from '../format';
import {
  languages,
  textIn,
  translate,
  type MessageKey,
  type Params,
  type Text,
  type Translate,
} from '../i18n';
import { limits } from '../limits';
import { photoKind } from '../photo';

/** A text for people (`i18n.ts`), as descriptions hold their labels. */
export type { Text };

interface FieldCommon {
  /** Where the value goes in the values and in the result. */
  key: string;
  label: Text;
  /** A line below the field. */
  help?: Text;
  /** The field may not be left empty. */
  required?: boolean;
  /** What the empty field shows, e.g. what applies without a value. */
  placeholder?: Text;
}

export interface TextField extends FieldCommon {
  type: 'text';
  default?: string;
  /** The most characters. */
  max_length?: number;
}

export interface NumberField extends FieldCommon {
  type: 'number';
  default?: number;
  min?: number;
  max?: number;
  /** The value is `min` (or 0) plus a whole number of steps. */
  step?: number;
  /** Shown after the field, e.g. `s` or `{de: 'Runden', en: 'laps'}`. */
  unit?: Text;
}

export interface ChoiceOption {
  value: string;
  label: Text;
}

export interface ChoiceField extends FieldCommon {
  type: 'choice';
  default?: string;
  options: ChoiceOption[];
}

export interface ColorField extends FieldCommon {
  type: 'color';
  /** A hex colour. */
  default?: string;
  /** May be partly transparent (`#rrggbbaa`). */
  alpha?: boolean;
}

export interface FontField extends FieldCommon {
  type: 'font';
  /** A bundled or generic family. */
  default?: string;
  /** An own font file may be chosen (the default) besides the bundled
   * and generic families. */
  files?: boolean;
  /** The files offered, as a file input's `accept`. */
  accept?: string;
  /** The largest file. */
  max_bytes?: number;
}

export interface ImageField extends FieldCommon {
  type: 'image';
  /** The images offered, as a file input's `accept`. */
  accept?: string;
  /** The largest file. */
  max_bytes?: number;
}

/** A password or key: never shown back, given back only when typed. */
export interface SecretField extends FieldCommon {
  type: 'secret';
  max_length?: number;
}

/** Yes or no: on or off, never empty, so `required` means nothing for
 * it. */
export interface SwitchField extends FieldCommon {
  type: 'switch';
  /** Off unless given. */
  default?: boolean;
}

export type DescribedField =
  | TextField
  | NumberField
  | ChoiceField
  | ColorField
  | FontField
  | ImageField
  | SecretField
  | SwitchField;

export type FieldKind = DescribedField['type'];

/** Fields under a heading. */
export interface DescribedGroup {
  type: 'group';
  key: string;
  label: Text;
  help?: Text;
  fields: DescribedField[];
}

export type FormDescription = readonly (DescribedField | DescribedGroup)[];

/** A file a field holds: the stored one (its address, `null` without one)
 * and what is to happen to it once the form is saved. */
export interface FileValue {
  saved: string | null;
  change: ImageChange;
}

/** A font: a bundled or generic family (`file` null), or an own family
 * with its file. */
export interface FontValue {
  family: string;
  file: FileValue | null;
}

/** What a field of each kind holds while it is edited. */
export interface KindValues {
  text: string;
  number: number | null;
  choice: string;
  color: string;
  font: FontValue | null;
  image: FileValue;
  secret: string;
  switch: boolean;
}

export type FieldValue = KindValues[FieldKind];

export type FormValues = Record<string, FieldValue>;

/** The families a font field offers besides the bundled ones. */
export const GENERIC_FONT_FAMILIES = ['system-ui', 'sans-serif', 'serif', 'monospace'] as const;

/** The images an image field offers unless it says otherwise. */
export const IMAGE_ACCEPT = 'image/png,image/jpeg,image/webp,image/svg+xml,.svg';

/** The font files a font field offers unless it says otherwise. */
export const FONT_ACCEPT = '.woff2,.woff,.ttf,.otf';

/** The largest font and image of a theme, as the service takes them. */
export const THEME_FONT_BYTES = limits.extension_font_bytes;
export const THEME_IMAGE_BYTES = limits.extension_image_bytes;

/** The most characters of a font's family name, as the service takes. */
export const FONT_FAMILY_CHARS = limits.font_family_chars;

/** The text in `language`, else in English, else in any language. */
export { textIn };

/** A text of the UI in every language it has, for a description. */
export function textInEveryLanguage(key: MessageKey, params?: Params): Text {
  return Object.fromEntries(
    languages.map((language) => [language, translate(language, key, params)]),
  );
}

/** The fields of a description, those of its groups in their place. */
export function allFields(description: FormDescription): DescribedField[] {
  return description.flatMap((entry) => (entry.type === 'group' ? entry.fields : [entry]));
}

const noFile = (): FileValue => ({ saved: null, change: { kind: 'keep' } });

/** What a field holds before anything is given or typed. */
function defaultOf(field: DescribedField): FieldValue {
  switch (field.type) {
    case 'text':
    case 'choice':
    case 'color':
      return field.default ?? '';
    case 'number':
      return field.default ?? null;
    case 'font':
      return field.default === undefined ? null : { family: field.default, file: null };
    case 'image':
      return noFile();
    case 'secret':
      return '';
    case 'switch':
      return field.default ?? false;
  }
}

/** The values of a form before anything is given. */
export function defaultValues(description: FormDescription): FormValues {
  return Object.fromEntries(allFields(description).map((field) => [field.key, defaultOf(field)]));
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** A stored file by its address, as given. */
function givenFile(value: unknown): FileValue | null {
  return typeof value === 'string' && value !== ''
    ? { saved: value, change: { kind: 'keep' } }
    : null;
}

/** What a field holds for a value given (as stored), its default where
 * that is no value of its kind. */
function givenValue(field: DescribedField, value: unknown): FieldValue {
  switch (field.type) {
    case 'text':
    case 'color':
      return typeof value === 'string' ? value : defaultOf(field);
    case 'choice':
      return typeof value === 'string' && field.options.some((option) => option.value === value)
        ? value
        : defaultOf(field);
    case 'number':
      return typeof value === 'number' && Number.isFinite(value) ? value : defaultOf(field);
    case 'font':
      if (typeof value === 'string' && value !== '') return { family: value, file: null };
      if (isRecord(value) && typeof value.family === 'string') {
        return { family: value.family, file: givenFile(value.file) };
      }
      return defaultOf(field);
    case 'image':
      return givenFile(value) ?? noFile();
    case 'secret':
      // Never shown back.
      return '';
    case 'switch':
      return typeof value === 'boolean' ? value : defaultOf(field);
  }
}

/**
 * The values to edit for what is stored (`given`): a text, number,
 * choice, colour or switch as it is, an image as its address, a font as a family
 * or `{family, file}` with the file's address. A stored secret never goes
 * into the form (see `secretsStored`).
 */
export function formValues(
  description: FormDescription,
  given: Record<string, unknown> = {},
): FormValues {
  return Object.fromEntries(
    allFields(description).map((field) => [
      field.key,
      field.key in given ? givenValue(field, given[field.key]) : defaultOf(field),
    ]),
  );
}

/** The keys of the secrets that have a value stored (any but empty or
 * `false`), which a field may then leave empty to keep it. */
export function secretsStored(
  description: FormDescription,
  given: Record<string, unknown> = {},
): string[] {
  return allFields(description)
    .filter((field) => field.type === 'secret')
    .filter((field) => {
      const value = given[field.key];
      return value !== undefined && value !== null && value !== '' && value !== false;
    })
    .map((field) => field.key);
}

export type ProblemCode =
  | 'required'
  | 'too_long'
  | 'not_a_number'
  | 'below_min'
  | 'above_max'
  | 'step'
  | 'not_hex'
  | 'no_opacity'
  | 'unknown_choice'
  | 'unknown_font'
  | 'font_family'
  | 'font_file'
  | 'too_large'
  | 'wrong_file';

/** What is wrong with a value; its text is `form.problem.<code>`. */
export interface FieldProblem {
  code: ProblemCode;
  params?: Record<string, number>;
}

/** The text key of a problem. */
export function problemKey(code: ProblemCode): MessageKey {
  return `form.problem.${code}`;
}

const HEX = /^#(?:[0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const FAMILY = new RegExp(`^[\\p{L}\\p{N} _-]{1,${FONT_FAMILY_CHARS}}$`, 'u');

/** The image a file value shows, `null` for none. */
export function shownFile(value: FileValue): string | null {
  if (value.change.kind === 'new') return value.change.url;
  if (value.change.kind === 'remove') return null;
  return value.saved;
}

/** Whether a field holds no value; a switch holds one whenever it is on
 * or off. */
function isEmpty(field: DescribedField, value: FieldValue | undefined): boolean {
  if (field.type === 'switch') return value === undefined;
  if (value === undefined || value === null || value === '') return true;
  return field.type === 'image' && shownFile(value as FileValue) === null;
}

/** Whether a number is a whole number of `step`s above `from`. */
function onStep(value: number, from: number, step: number): boolean {
  const steps = (value - from) / step;
  return Math.abs(steps - Math.round(steps)) < 1e-9;
}

function fontProblem(field: FontField, value: FontValue): FieldProblem | null {
  if (value.file === null) {
    const known =
      bundledFont(value.family) !== undefined ||
      (GENERIC_FONT_FAMILIES as readonly string[]).includes(value.family);
    return known ? null : { code: 'unknown_font' };
  }
  if (field.files === false) return { code: 'unknown_font' };
  if (!FAMILY.test(value.family)) {
    return { code: 'font_family', params: { font_family_chars: FONT_FAMILY_CHARS } };
  }
  return shownFile(value.file) === null ? { code: 'font_file' } : null;
}

/**
 * What is wrong with a field's value, `null` if nothing. An empty value
 * is wrong only where the field is required; a required secret may stay
 * empty while one is `stored`.
 */
export function fieldProblem(
  field: DescribedField,
  value: FieldValue | undefined,
  { stored = false }: { stored?: boolean } = {},
): FieldProblem | null {
  if (isEmpty(field, value)) {
    return field.required && !(field.type === 'secret' && stored) ? { code: 'required' } : null;
  }
  switch (field.type) {
    case 'text':
    case 'secret': {
      const max = field.max_length;
      return max !== undefined && [...(value as string)].length > max
        ? { code: 'too_long', params: { max } }
        : null;
    }
    case 'number': {
      const number = value as number;
      if (!Number.isFinite(number)) return { code: 'not_a_number' };
      if (field.min !== undefined && number < field.min) {
        return { code: 'below_min', params: { min: field.min } };
      }
      if (field.max !== undefined && number > field.max) {
        return { code: 'above_max', params: { max: field.max } };
      }
      if (field.step !== undefined && !onStep(number, field.min ?? 0, field.step)) {
        return { code: 'step', params: { step: field.step } };
      }
      return null;
    }
    case 'choice':
      return field.options.some((option) => option.value === value)
        ? null
        : { code: 'unknown_choice' };
    case 'color': {
      const color = value as string;
      if (!HEX.test(color)) return { code: 'not_hex' };
      return color.length === 9 && !field.alpha ? { code: 'no_opacity' } : null;
    }
    case 'font':
      return fontProblem(field, value as FontValue);
    case 'image':
      return null;
    case 'switch':
      return typeof value === 'boolean' ? null : { code: 'unknown_choice' };
  }
}

/** The problems of a form's values by key; empty when it may be saved.
 * `stored` are the secrets with a value stored. */
export function formProblems(
  description: FormDescription,
  values: FormValues,
  stored: readonly string[] = [],
): Record<string, FieldProblem> {
  const problems: Record<string, FieldProblem> = {};
  for (const field of allFields(description)) {
    const problem = fieldProblem(field, values[field.key], { stored: stored.includes(field.key) });
    if (problem !== null) problems[field.key] = problem;
  }
  return problems;
}

/**
 * What a form gives back: the value of every field that holds one, the
 * empty ones left out (so the default applies), a secret only when one was
 * typed, a switch on and off alike. A file is given whenever there is or was one, as `FileValue`, so
 * that the caller sends a new one or removes the stored one.
 */
export function formResult(
  description: FormDescription,
  values: FormValues,
): Record<string, FieldValue> {
  const result: Record<string, FieldValue> = {};
  for (const field of allFields(description)) {
    const value = values[field.key];
    if (field.type === 'image') {
      const file = value as FileValue | undefined;
      if (file && (file.saved !== null || file.change.kind === 'new')) result[field.key] = file;
    } else if (!isEmpty(field, value)) {
      result[field.key] = value as FieldValue;
    }
  }
  return result;
}

/** A hex colour as its opaque colour (`#rrggbb`) and its opacity (0 to
 * 1); `null` for anything else. */
export function hexColor(value: string): { rgb: string; opacity: number } | null {
  if (!HEX.test(value)) return null;
  let digits = value.slice(1).toLowerCase();
  if (digits.length === 3) digits = [...digits].map((digit) => digit + digit).join('');
  const opacity = digits.length === 8 ? parseInt(digits.slice(6), 16) / 255 : 1;
  return { rgb: `#${digits.slice(0, 6)}`, opacity };
}

/** `#rrggbb` with an opacity (0 to 1) as two more digits, none when
 * opaque. */
export function withOpacity(rgb: string, opacity: number): string {
  const alpha = Math.round(Math.min(1, Math.max(0, opacity)) * 255);
  return alpha === 255 ? rgb : `${rgb}${alpha.toString(16).padStart(2, '0')}`;
}

/** Whether a file of `name` and `type` is one of `accept` (as a file
 * input takes it: types, `type/*` and endings); any without `accept`. */
export function acceptsFile(accept: string | undefined, name: string, type: string): boolean {
  if (accept === undefined || accept.trim() === '') return true;
  const lowerName = name.toLowerCase();
  const lowerType = type.toLowerCase();
  return accept
    .split(',')
    .map((entry) => entry.trim().toLowerCase())
    .some((entry) =>
      entry.startsWith('.')
        ? lowerName.endsWith(entry)
        : entry.endsWith('/*')
          ? lowerType.startsWith(entry.slice(0, -1))
          : lowerType === entry,
    );
}

export type FontFileKind = 'woff2' | 'woff' | 'ttf' | 'otf';

/** What a font file is, from its first four bytes; `null` for none. */
export function fontFileKind(head: Uint8Array): FontFileKind | null {
  const tag = String.fromCharCode(...head.slice(0, 4));
  if (tag === 'wOF2') return 'woff2';
  if (tag === 'wOFF') return 'woff';
  if (tag === 'OTTO') return 'otf';
  if (tag === 'true' || tag === '\0\x01\0\0') return 'ttf';
  return null;
}

/** How many bytes of a file `fileProblem` looks at. */
export const FILE_HEAD_BYTES = 16;

/** Each kind of file as the type and names a file input matches. */
const FILE_KINDS: Record<string, { type: string; names: string[] }> = {
  jpeg: { type: 'image/jpeg', names: ['x.jpg', 'x.jpeg'] },
  png: { type: 'image/png', names: ['x.png'] },
  webp: { type: 'image/webp', names: ['x.webp'] },
  svg: { type: 'image/svg+xml', names: ['x.svg'] },
  woff2: { type: 'font/woff2', names: ['x.woff2'] },
  woff: { type: 'font/woff', names: ['x.woff'] },
  ttf: { type: 'font/ttf', names: ['x.ttf'] },
  otf: { type: 'font/otf', names: ['x.otf'] },
};

/** The size of `bytes` in MiB, as a problem names it. */
function mib(bytes: number): number {
  return Number((bytes / 1024 / 1024).toFixed(3));
}

/**
 * What is wrong with a file chosen in an image or font field, `null` if
 * nothing: larger than `max_bytes`, or not of a kind it offers, told by
 * its first bytes (`head`, `FILE_HEAD_BYTES`) so that a file's name
 * cannot pass it off as another kind.
 */
export function fileProblem(
  field: ImageField | FontField,
  file: { name: string; type: string; size: number },
  head: Uint8Array,
): FieldProblem | null {
  if (field.max_bytes !== undefined && file.size > field.max_bytes) {
    return { code: 'too_large', params: { mib: mib(field.max_bytes) } };
  }
  const kind = field.type === 'image' ? photoKind(file.name, file.type, head) : fontFileKind(head);
  const known = kind === null ? undefined : FILE_KINDS[kind];
  const accept = field.accept ?? (field.type === 'image' ? IMAGE_ACCEPT : FONT_ACCEPT);
  const offered =
    known !== undefined && known.names.some((name) => acceptsFile(accept, name, known.type));
  return offered ? null : { code: 'wrong_file' };
}

/** The options of `designValueForm`. */
export interface DesignValueFormOptions {
  /** Whose base values show as placeholders. */
  scheme: keyof SchemeValues;
  /** The area whose base values show, the other one's where a value has
   * none there; the display unless given. */
  area?: Area;
  /** Only values of these kinds; colours, fonts and images unless given. */
  kinds?: readonly DesignValueKind[];
  /** A value's label, its name unless given. */
  label?: (value: DesignValue) => Text;
  /** A group's label, its name unless given. */
  groupLabel?: (group: string) => Text;
}

/** A label in every language, filled into a text of the UI. */
function filledIn(key: MessageKey, name: Text): Text {
  return Object.fromEntries(
    languages.map((language) => [
      language,
      translate(language, key, { name: textIn(name, language) }),
    ]),
  );
}

/** What a field shows for a value's base: a colour as it is, a font
 * stack without its quotes, another value (`var(--x)`) by its label. */
function placeholderOf(
  value: DesignValue,
  options: DesignValueFormOptions,
  label: (value: DesignValue) => Text,
): Text | undefined {
  if (value.base === null) return textInEveryLanguage('form.view_decides');
  const area = options.area ?? 'display';
  const other: Area = area === 'display' ? 'interface' : 'display';
  const base =
    baseValue(value, area, options.scheme) ?? baseValue(value, other, options.scheme) ?? undefined;
  if (base === undefined || base === 'none') return undefined;
  const reference = /^var\(--([a-z0-9-]+)\)$/.exec(base);
  const named = reference ? designValue(reference[1]) : undefined;
  if (named) return filledIn('form.same_as', label(named));
  return value.kind === 'font' ? base.replace(/['"]/g, '') : base;
}

/** A value's field: a colour with opacity, a font from the bundled ones
 * or a file, an image within the limits of a theme. */
function designValueField(
  value: DesignValue,
  options: DesignValueFormOptions,
  label: (value: DesignValue) => Text,
): DescribedField | null {
  const common = {
    key: value.name,
    label: label(value),
    placeholder: placeholderOf(value, options, label),
  };
  switch (value.kind) {
    case 'color':
      return { ...common, type: 'color', alpha: true };
    case 'font':
      return {
        ...common,
        type: 'font',
        files: true,
        accept: FONT_ACCEPT,
        max_bytes: THEME_FONT_BYTES,
      };
    case 'image':
      return { ...common, type: 'image', accept: IMAGE_ACCEPT, max_bytes: THEME_IMAGE_BYTES };
    case 'size':
      return null;
  }
}

/**
 * The description of a theme's design values for one colour scheme: the
 * public values (of `kinds`) in their groups, in the order of the list,
 * each keyed by its name with its base value as the placeholder; a value
 * without a base says that the view decides, one made of another names
 * that one.
 */
export function designValueForm(options: DesignValueFormOptions): FormDescription {
  const kinds = options.kinds ?? ['color', 'font', 'image'];
  const label = options.label ?? ((value: DesignValue) => value.name);
  const groupLabel = options.groupLabel ?? ((group: string) => group);
  const groups: DescribedGroup[] = [];
  for (const group of designValueGroups) {
    const fields = publicDesignValues
      .filter((value) => value.group === group && kinds.includes(value.kind))
      .map((value) => designValueField(value, options, label))
      .filter((field) => field !== null);
    if (fields.length > 0) {
      groups.push({ type: 'group', key: group, label: groupLabel(group), fields });
    }
  }
  return groups;
}

/** The first bytes of a file, as `fileProblem` looks at them. */
async function headOf(file: Blob): Promise<Uint8Array> {
  return new Uint8Array(await file.slice(0, FILE_HEAD_BYTES).arrayBuffer());
}

/**
 * A file chosen in an image or font field, checked: the file to keep as
 * it is (never converted or scaled, so a theme exports what was chosen;
 * an SVG drawing typed as one), or the problem why it is refused.
 */
export async function checkedFile(
  field: ImageField | FontField,
  file: File,
): Promise<Blob | FieldProblem> {
  const head = await headOf(file);
  const problem = fileProblem(field, file, head);
  if (problem !== null) return problem;
  const svg = field.type === 'image' && photoKind(file.name, file.type, head) === 'svg';
  return svg && file.type !== 'image/svg+xml' ? new Blob([file], { type: 'image/svg+xml' }) : file;
}

/** A family name for an own font from its file's name: the name without
 * its ending, of the characters a family may have. */
export function familyFromFileName(name: string): string {
  return name
    .replace(/\.[^.]*$/, '')
    .replace(/[^\p{L}\p{N} _-]+/gu, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, FONT_FAMILY_CHARS)
    .trim();
}

/** A problem's text in the UI's language, its numbers in the language's
 * notation. */
export function problemText(t: Translate, language: string, problem: FieldProblem): string {
  const params = Object.fromEntries(
    Object.entries(problem.params ?? {}).map(([name, value]) => [
      name,
      formatNumber(value, language, 3, { upTo: true, grouping: false }),
    ]),
  );
  return t(problemKey(problem.code), params);
}
