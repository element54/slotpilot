// The rules of an extension package's manifest and of the theme in it, as
// the service checks them (crates/slotpilot-store/src/extensions/ and
// theme.rs): the service is the boundary, this mirror gives an editor its
// answer at once and gives the CSS generator its rules for each value.
// Both are tested against the examples in schemas/examples/. See
// docs/development/extensions.md.

import { limits } from '../limits';
import { bundledFont } from '../bundledFonts';
import { designValues, extensionApi } from '../designValues';

/** Why a manifest or a theme is refused: the `reason` the service gives. */
export type Reason =
  | 'bad_manifest'
  | 'wrong_format'
  | 'api_too_new'
  | 'api_mismatch'
  | 'kind_unsupported'
  | 'unknown_value'
  | 'bad_id'
  | 'bad_color'
  | 'bad_family'
  | 'unknown_family'
  | 'bad_value'
  | 'unknown_placeholder'
  | 'bad_path'
  | 'unsafe_path'
  | 'wrong_file_kind';

export interface ThemeProblem {
  reason: Reason;
  /** Where, as the service names it (`dark.accent`, `fonts.text.family`);
   * empty for the manifest as a whole. */
  field: string;
  detail: string;
}

export const EXTENSION_FORMAT = 'slotpilot.extension';
/** The families a theme may name without files besides the bundled ones. */
export const GENERIC_FAMILIES: readonly string[] = [
  'system-ui',
  'sans-serif',
  'serif',
  'monospace',
];
/** Ids no package in the data folder may have: the built-in standard
 * theme, words of the UI's paths and the colour schemes, and the old names
 * of the built-in race views, which links and presets still take as
 * aliases. */
export const RESERVED_IDS: readonly string[] = [
  'standard',
  'new',
  'copy',
  'light',
  'dark',
  'tv',
  'tower',
  'cockpit',
  'columns',
  'phone',
  'sport',
  'chrono',
  'vintage',
  'bracket',
  'chaos',
];
/** The start of the ids of the themes and race views built into the
 * program. */
export const BUILTIN_PREFIX = 'slotpilot-';
export const MAX_FONT_FILES = limits.font_files;
const MAX_PATH_DEPTH = limits.extension_path_depth;
const MAX_PATH_CHARS = limits.extension_path_chars;

/** The colours a theme may set in `light` and `dark`. */
export const publicColors: readonly string[] = designValues
  .filter((value) => value.public && value.kind === 'color')
  .map((value) => value.name);

/** The fonts a theme may set in `fonts`, without their `font-`. */
export const fontSlots: readonly string[] = designValues
  .filter((value) => value.public && value.kind === 'font')
  .map((value) => value.name.replace(/^font-/, ''));

const COLOR = /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/;
const FAMILY = /^[\p{L}\p{N} _-]{1,60}$/u;
const ID = /^[a-z0-9][a-z0-9-]{0,39}$/;
const VERSION = /^[A-Za-z0-9][A-Za-z0-9.+-]{0,39}$/;
const WEIGHT = /^[1-9]\d{0,3}$/;
const PART = /^[A-Za-z0-9._-]+$/;

/** Whether `value` is a colour a theme may give: `#rgb`, `#rrggbb` or
 * `#rrggbbaa`, safe to put into CSS as it is. */
export function isColor(value: unknown): value is string {
  return typeof value === 'string' && COLOR.test(value);
}

/** Whether `value` is a font family a theme may give: 1 to 60 letters,
 * digits, spaces, `_` and `-`, safe to put into CSS in quotes. */
export function isFamily(value: unknown): value is string {
  return typeof value === 'string' && FAMILY.test(value);
}

/** Whether a family may stand without files: bundled or generic. */
export function isKnownFamily(family: string): boolean {
  return bundledFont(family) !== undefined || GENERIC_FAMILIES.includes(family);
}

function oneWeight(text: string): boolean {
  return WEIGHT.test(text) && Number(text) <= 1000;
}

/** Whether `value` is a font file's weight: a number from 1 to 1000, as
 * a number or text, or two of them in a text (`100 900`). */
export function isWeight(value: unknown): value is number | string {
  if (typeof value === 'number') return Number.isInteger(value) && value >= 1 && value <= 1000;
  if (typeof value !== 'string') return false;
  const parts = value.split(' ');
  return parts.length <= 2 && parts.every(oneWeight);
}

/** Whether `id` has the form of a package's id. */
export function isValidId(id: unknown): id is string {
  return typeof id === 'string' && ID.test(id);
}

/** Whether `id` has the form of a part's id, `<package>/<part>`, each of
 * the form of a package's id. */
export function isPartId(id: unknown): id is string {
  if (typeof id !== 'string') return false;
  const parts = id.split('/');
  return parts.length === 2 && parts.every((part) => ID.test(part));
}

/** Whether no package in the data folder may have `id`. */
export function isReservedId(id: string): boolean {
  return RESERVED_IDS.includes(id) || id.startsWith(BUILTIN_PREFIX);
}

/** What is wrong with a path in a package, `null` if nothing: parts of
 * `A-Z a-z 0-9 . _ -`, none starting with a dot, at most 4 parts and 120
 * characters, never leaving the package. */
export function checkPath(path: string): 'bad_path' | 'unsafe_path' | null {
  if (path.startsWith('/') || path.includes('\\') || path.includes(':')) return 'unsafe_path';
  const parts = path.split('/');
  if (parts.some((part) => part === '..' || part === '.')) return 'unsafe_path';
  if (parts.some((part) => part === '' || part.startsWith('.') || !PART.test(part))) {
    return 'bad_path';
  }
  if (parts.length > MAX_PATH_DEPTH || path.length > MAX_PATH_CHARS) return 'bad_path';
  return null;
}

/** What a file at `path` in a theme's package is by its name, `null` if
 * such a package may not hold it. Extensions are in lower case. */
export function fileKind(path: string): 'manifest' | 'font' | 'image' | 'text' | null {
  if (path === 'extension.json') return 'manifest';
  const name = path.split('/').pop() ?? path;
  if (name.startsWith('LICENSE')) return 'text';
  const dot = name.lastIndexOf('.');
  if (dot < 0) return null;
  const extension = name.slice(dot + 1);
  if (['woff2', 'woff', 'ttf', 'otf'].includes(extension)) return 'font';
  if (['png', 'jpg', 'jpeg', 'webp', 'svg'].includes(extension)) return 'image';
  if (['txt', 'md'].includes(extension)) return 'text';
  return null;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

const join = (field: string, key: string) => (field === '' ? key : `${field}.${key}`);

/** Collects the problems of one manifest, theme or certificate design. */
export class Problems {
  list: ThemeProblem[] = [];

  add(reason: Reason, field: string, detail: string): void {
    this.list.push({ reason, field, detail });
  }

  /** The value as an object, or a problem with `reason`. */
  object(value: unknown, field: string, reason: Reason = 'bad_value') {
    if (isRecord(value)) return value;
    this.add(reason, field, `${field || 'the manifest'} is not an object`);
    return null;
  }

  /** Refuses the keys of `map` not in `keys`; whether there were none. */
  onlyKeys(map: Record<string, unknown>, field: string, keys: readonly string[]): boolean {
    const unknown = Object.keys(map).filter((key) => !keys.includes(key));
    for (const key of unknown) {
      this.add('unknown_value', join(field, key), `${join(field, key)} is no value it may set`);
    }
    return unknown.length === 0;
  }

  path(value: unknown, field: string, kind: 'font' | 'image'): void {
    if (typeof value !== 'string') {
      this.add('bad_path', field, `${field} is not a path`);
      return;
    }
    const wrong = checkPath(value);
    if (wrong !== null) {
      this.add(wrong, field, `${field}: ${value} is no path inside the package`);
    } else if (fileKind(value) !== kind) {
      this.add(
        'wrong_file_kind',
        field,
        `${field}: ${value} is not ${kind === 'font' ? 'a font' : 'an image'}`,
      );
    }
  }

  colors(value: unknown, field: string): void {
    const map = this.object(value, field);
    if (map === null) return;
    this.onlyKeys(map, field, publicColors);
    for (const [name, color] of Object.entries(map)) {
      if (publicColors.includes(name) && !isColor(color)) {
        this.add('bad_color', join(field, name), `${join(field, name)} is no colour in hex`);
      }
    }
  }

  font(value: unknown, field: string): void {
    const map = this.object(value, field);
    if (map === null) return;
    this.onlyKeys(map, field, ['family', 'files']);
    const familyField = join(field, 'family');
    if (!isFamily(map.family)) {
      this.add('bad_family', familyField, `${familyField} is no family's name`);
      return;
    }
    if (!('files' in map)) {
      if (!isKnownFamily(map.family)) {
        this.add('unknown_family', familyField, `${map.family} is neither bundled nor generic`);
      }
      return;
    }
    const filesField = join(field, 'files');
    const files = map.files;
    if (!Array.isArray(files) || files.length === 0 || files.length > MAX_FONT_FILES) {
      this.add('bad_value', filesField, `${filesField} must list 1 to ${MAX_FONT_FILES} files`);
      return;
    }
    files.forEach((entry, index) => {
      const at = `${filesField}[${index}]`;
      const file = this.object(entry, at);
      if (file === null) return;
      this.onlyKeys(file, at, ['file', 'weight', 'style']);
      this.path(file.file, join(at, 'file'), 'font');
      if ('weight' in file && !isWeight(file.weight)) {
        this.add('bad_value', join(at, 'weight'), `${join(at, 'weight')} is no weight`);
      }
      if ('style' in file && file.style !== 'normal' && file.style !== 'italic') {
        this.add(
          'bad_value',
          join(at, 'style'),
          `${join(at, 'style')} is neither normal nor italic`,
        );
      }
    });
  }

  images(value: unknown, field: string, extra: readonly string[] = []) {
    const map = this.object(value, field);
    if (map === null) return null;
    this.onlyKeys(map, field, ['light', 'dark', ...extra]);
    for (const scheme of ['light', 'dark']) {
      if (scheme in map) this.path(map[scheme], join(field, scheme), 'image');
    }
    return map;
  }

  theme(value: unknown): void {
    const map = this.object(value, '', 'bad_manifest');
    if (map === null) return;
    this.onlyKeys(map, '', ['light', 'dark', 'fonts', 'logo', 'background']);
    if ('light' in map) this.colors(map.light, 'light');
    if ('dark' in map) this.colors(map.dark, 'dark');
    if ('fonts' in map) {
      const fonts = this.object(map.fonts, 'fonts');
      if (fonts !== null) {
        this.onlyKeys(fonts, 'fonts', fontSlots);
        for (const slot of fontSlots) {
          if (slot in fonts) this.font(fonts[slot], `fonts.${slot}`);
        }
      }
    }
    if ('logo' in map) this.images(map.logo, 'logo');
    if ('background' in map) {
      const background = this.images(map.background, 'background', ['fit']);
      if (background !== null && 'fit' in background) {
        if (!['cover', 'contain', 'tile'].includes(background.fit as string)) {
          this.add(
            'bad_value',
            'background.fit',
            'background.fit is none of cover, contain and tile',
          );
        }
      }
    }
  }

  text(map: Record<string, unknown>, key: string, max: number, required: boolean): void {
    const value = map[key];
    if (value === undefined) {
      if (required) this.add('bad_manifest', key, `the manifest has no ${key}`);
    } else if (typeof value !== 'string' || [...value].length > max) {
      this.add('bad_manifest', key, `${key} is no text of at most ${max} characters`);
    } else if (required && value.trim() === '') {
      this.add('bad_manifest', key, `${key} is empty`);
    }
  }
}

/** What is wrong with the `theme` of a manifest; none for a valid one. */
export function themeProblems(theme: unknown): ThemeProblem[] {
  const problems = new Problems();
  problems.theme(theme);
  return problems.list;
}

/** The keys every manifest may have, besides the lists of its parts. */
const MANIFEST_KEYS = [
  'format',
  'api',
  'id',
  'name',
  'version',
  'author',
  'description',
  'license',
];

/** The lists of parts a manifest may have, one per kind. */
export const PART_LISTS = ['themes', 'layouts', 'certificates', 'plugins'] as const;
export type PartList = (typeof PART_LISTS)[number];

/** The most parts of one kind a package may list. */
export const MAX_PARTS = limits.extension_parts;

/** What is wrong with a part of a manifest (its values without its `id`
 * and `name`), each problem with its field under `at`, the part's place
 * in the manifest (`themes[0]`, `certificates[1]`). */
export type PartProblems = (part: unknown, at: string) => ThemeProblem[];

/** The check of a theme as a part of a manifest. */
export const themePart: PartProblems = (part, at) =>
  themeProblems(part).map((problem) => ({
    ...problem,
    field: problem.field === '' || problem.field === 'theme' ? at : `${at}.${problem.field}`,
  }));

const isRecordOf = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

/** What is wrong with a package's manifest (`extension.json`); none for
 * a valid one. As the service, it stops at a wrong format or interface;
 * past those it names every problem. A manifest lists its parts by kind
 * (`themes`, `layouts`, `certificates`, `plugins`), at least one, each
 * with an `id` given once in the package and a `name`. `parts` are the
 * lists it takes, each with the check of its parts: themes unless told
 * otherwise (a certificate design's is in `certificateDesign/validate.ts`,
 * which checks both); another list of objects is `kind_unsupported`.
 * Whether the files named are in the package only the service can tell. */
export function manifestProblems(
  manifest: unknown,
  parts: Readonly<Partial<Record<PartList, PartProblems>>> = { themes: themePart },
): ThemeProblem[] {
  const problems = new Problems();
  const map = problems.object(manifest, '', 'bad_manifest');
  if (map === null) return problems.list;
  if (map.format !== EXTENSION_FORMAT) {
    problems.add('wrong_format', 'format', 'not a SlotPilot extension');
    return problems.list;
  }
  const api = map.api;
  if (typeof api !== 'number' || !Number.isInteger(api) || api < 1) {
    problems.add('bad_manifest', 'api', 'api is no whole number from 1');
    return problems.list;
  }
  if (Array.isArray(map.plugins) && map.plugins.length > 0 && api !== extensionApi) {
    problems.add('api_mismatch', 'api', 'plugins made for another extension interface');
    return problems.list;
  }
  if (api > extensionApi) {
    problems.add('api_too_new', 'api', 'made for a newer SlotPilot');
    return problems.list;
  }
  if ('kind' in map) {
    problems.add('bad_manifest', 'kind', 'a manifest of an older format: parts are listed by kind');
    return problems.list;
  }
  const taken = Object.keys(parts);
  for (const [key, value] of Object.entries(map)) {
    if (MANIFEST_KEYS.includes(key) || taken.includes(key)) continue;
    const listOfObjects = Array.isArray(value) && value.every(isRecordOf);
    if (listOfObjects) {
      problems.add('kind_unsupported', key, `parts listed as ${key} are not supported`);
      return problems.list;
    }
    problems.add('unknown_value', key, `${key} has no place here`);
  }
  if (!isValidId(map.id)) {
    problems.add('bad_id', 'id', 'the id is not 1 to 40 of a-z, 0-9 and -');
  }
  problems.text(map, 'name', 60, true);
  problems.text(map, 'version', 40, true);
  if (typeof map.version === 'string' && map.version.trim() !== '' && !VERSION.test(map.version)) {
    problems.add('bad_manifest', 'version', 'the version is not of A-Z, a-z, 0-9, ., + and -');
  }
  problems.text(map, 'author', 100, false);
  problems.text(map, 'description', 500, false);
  problems.text(map, 'license', 100, false);
  const lists = PART_LISTS.filter((list) => taken.includes(list));
  const none = lists.every((list) => !Array.isArray(map[list]) || map[list].length === 0);
  if (none && lists.every((list) => map[list] === undefined || Array.isArray(map[list]))) {
    problems.add('bad_manifest', '', 'the package holds no part');
    return problems.list;
  }
  const ids = new Set<string>();
  for (const list of lists) {
    const check = parts[list]!;
    const items = map[list];
    if (items === undefined) continue;
    if (!Array.isArray(items)) {
      problems.add('bad_manifest', list, `${list} is no list`);
      continue;
    }
    if (items.length > MAX_PARTS) {
      problems.add('bad_value', list, `${list} lists more than ${MAX_PARTS} parts`);
    }
    items.forEach((item, index) => {
      const at = `${list}[${index}]`;
      if (!isRecordOf(item)) {
        problems.add('bad_manifest', at, `${at} is no object`);
        return;
      }
      const { id, name, ...rest } = item;
      if (!isValidId(id)) {
        problems.add('bad_id', `${at}.id`, `the id of ${at} is not 1 to 40 of a-z, 0-9 and -`);
      } else if (ids.has(id)) {
        problems.add('bad_id', `${at}.id`, `the id of ${at} is given to another part`);
      } else {
        ids.add(id);
      }
      problems.text({ [`${at}.name`]: name }, `${at}.name`, 60, true);
      problems.list.push(...check(rest, at));
    });
  }
  return problems.list;
}
