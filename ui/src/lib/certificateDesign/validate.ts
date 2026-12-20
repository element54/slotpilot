// The rules of a certificate design (an extension package of the kind
// `certificate`), as the service checks them
// (crates/slotpilot-store/src/certificate_file.rs): the service is the
// boundary, this mirror gives an editor its answer at once. It names every
// problem it finds, in the order the service checks, so the first is the
// one the service would give. Tested against the examples in
// schemas/examples/ and the service's table of rules. See
// docs/development/extensions.md, "Certificate designs".

import { limits } from '../limits';
import type { CertificateField, CertificateFieldKind, CertificatePage } from '../api';
import { templateProblem } from '../placeholders';
import { CERTIFICATE_VALUES, certificateVocabulary } from './vocabulary';
import {
  Problems,
  isColor,
  isFamily,
  isKnownFamily,
  manifestProblems,
  themePart,
  type ThemeProblem,
} from '../appearance/validate';

/** The most fields of a design. */
export const MAX_FIELDS = limits.certificate_fields;
/** The most font families of a design's own. */
export const MAX_FONTS = limits.certificate_fonts;
/** The most characters of a free text. */
export const MAX_TEXT_CHARS = limits.certificate_text_chars;
/** The smallest and the largest size of a text, in pt. */
export const MIN_TEXT_SIZE = limits.certificate_text_size_min;
export const MAX_TEXT_SIZE = limits.certificate_text_size_max;
/** The smallest width and height of a field, in mm. */
export const MIN_FIELD_EDGE = limits.certificate_field_edge_min;

/** The size of a page in mm. */
export interface PageSize {
  width: number;
  height: number;
}

/** A4, upright or on its side. */
export function pageSize(page: CertificatePage): PageSize {
  return page === 'landscape' ? { width: 297, height: 210 } : { width: 210, height: 297 };
}

/** Whether each kind of field shows a text (else an image or a
 * shape). */
const TEXT_KINDS = {
  text: true,
  place: true,
  name: true,
  drivers: true,
  car: true,
  run: true,
  event: true,
  location: true,
  date: true,
  signature: true,
  values: true,
  logo: false,
  driver_photo: false,
  car_image: false,
  image: false,
  line: false,
  box: false,
} satisfies Record<CertificateFieldKind, boolean>;

/** The kinds of fields that show an image. */
const IMAGE_KINDS: readonly CertificateFieldKind[] = ['logo', 'driver_photo', 'car_image', 'image'];

/** Every kind of field, texts first. */
export const fieldKinds = Object.keys(TEXT_KINDS) as CertificateFieldKind[];

/** Whether a field of `kind` shows a text. */
export function isTextKind(kind: CertificateFieldKind): boolean {
  return TEXT_KINDS[kind];
}

/** Whether a field of `kind` shows an image. */
export function isImageKind(kind: CertificateFieldKind): boolean {
  return IMAGE_KINDS.includes(kind);
}

/** The keys of how a text looks. */
const STYLE_KEYS = [
  'font',
  'size',
  'min_size',
  'wrap_size',
  'color',
  'align',
  'valign',
  'line_height',
  'letter_spacing',
  'balance_spacing',
  'uppercase',
  'shadow',
  'box',
];

/** The keys of a box besides its fill; a field of the kind `box` has all
 * but the padding. */
const BOX_KEYS = [
  'border_color',
  'border_width',
  'border_style',
  'radius',
  'skew',
  'padding_x',
  'padding_y',
];

/** The keys of a values block besides those of its text. */
const VALUES_KEYS = [
  'layout',
  'label_size',
  'label_color',
  'label_font',
  'label_letter_spacing',
  'label_uppercase',
  'label_gap',
  'rule_color',
  'rule_width',
  'divider_width',
  'padding',
  'label_above',
  'cell',
  'cell_gap',
  'icon_size',
  'per_value',
];

/** The keys of how one value differs from the others. */
const PER_VALUE_KEYS = ['color', 'label_color', 'fill', 'border_color', 'weight', 'icon'];

/** The keys a field of `kind` may have, `kind` and its place first. */
export function fieldKeys(kind: CertificateFieldKind): string[] {
  const keys = ['kind', 'id', 'x', 'y', 'follows', 'width', 'height', 'rotate'];
  if (kind === 'text' || kind === 'signature') keys.push('text');
  if (kind === 'image') keys.push('file');
  if (isTextKind(kind)) keys.push(...STYLE_KEYS);
  else if (isImageKind(kind)) keys.push('fit', 'align', 'valign', 'box');
  else keys.push('color');
  if (kind === 'place') keys.push('scale_by_digits', 'suffix', 'word');
  if (kind === 'signature') keys.push('line_color', 'line_width');
  if (kind === 'values') keys.push(...VALUES_KEYS);
  if (kind === 'line') keys.push('thickness');
  if (kind === 'box') keys.push(...BOX_KEYS.slice(0, 5));
  return keys;
}

/** An id a field may have and others follow it by. */
const FIELD_ID = /^[a-z0-9][a-z0-9-]{0,39}$/;

/** The smallest size a text takes if its field gives none: half its
 * size, to a tenth below, at least 4 pt. */
export function defaultMinSize(size: number): number {
  return Math.max(MIN_TEXT_SIZE * 10, Math.floor(Math.round(size * 10) / 2)) / 10;
}

const join = (field: string, key: string) => `${field}.${key}`;

/** The checks of one design, at `at` (`certificate` in a manifest). */
class DesignProblems extends Problems {
  /** A number at `field` from `min` to `max` with at most `places`
   * decimals, as a count of its smallest steps; `null` (and a problem) if
   * it is none. */
  decimal(value: unknown, field: string, min: number, max: number, places = 1): number | null {
    const steps = 10 ** places;
    const scaled = typeof value === 'number' ? value * steps : NaN;
    const rounded = Math.round(scaled);
    if (
      !Number.isFinite(scaled) ||
      Math.abs(scaled - rounded) > 1e-6 ||
      rounded < Math.round(min * steps) ||
      rounded > Math.round(max * steps)
    ) {
      const decimals = places === 1 ? 'one decimal' : `${places} decimals`;
      this.add(
        'bad_value',
        field,
        `${field} is no number from ${min} to ${max} with at most ${decimals}`,
      );
      return null;
    }
    return rounded;
  }

  /** A number at `field` from `min` to `max` with at most one decimal, as
   * tenths; `null` (and a problem) if it is none. */
  tenths(value: unknown, field: string, min: number, max: number): number | null {
    return this.decimal(value, field, min, max, 1);
  }

  /** `decimal` at `key` of `map`, if it is given. */
  optional(
    map: Record<string, unknown>,
    at: string,
    key: string,
    min: number,
    max: number,
    places: number,
  ): void {
    if (key in map) this.decimal(map[key], join(at, key), min, max, places);
  }

  flag(map: Record<string, unknown>, at: string, key: string): void {
    if (key in map && typeof map[key] !== 'boolean') {
      this.add('bad_value', join(at, key), `${join(at, key)} is neither true nor false`);
    }
  }

  /** A text with placeholders at `key`, required unless `optional`. */
  template(map: Record<string, unknown>, at: string, key: string, optional = false): void {
    if (optional && !(key in map)) return;
    const field = join(at, key);
    const text = map[key];
    if (typeof text !== 'string' || [...text].length < 1 || [...text].length > MAX_TEXT_CHARS) {
      this.add('bad_value', field, `${field} is no text of 1 to ${MAX_TEXT_CHARS} characters`);
      return;
    }
    const problem = templateProblem(text, field, certificateVocabulary);
    if (problem !== null) this.add('unknown_placeholder', field, problem);
  }

  color(map: Record<string, unknown>, at: string, key: string): void {
    if (!(key in map)) return;
    if (!isColor(map[key])) {
      this.add(
        'bad_color',
        join(at, key),
        `${join(at, key)} is no colour as #rgb, #rrggbb or #rrggbbaa`,
      );
    }
  }

  choice(map: Record<string, unknown>, at: string, key: string, choices: readonly string[]): void {
    if (key in map && !choices.includes(map[key] as string)) {
      this.add('bad_value', join(at, key), `${join(at, key)} is none of ${choices.join(', ')}`);
    }
  }

  /** The design's own families, as far as they are valid. */
  ownFonts(value: unknown, at: string): string[] {
    const field = join(at, 'fonts');
    if (!Array.isArray(value) || value.length > MAX_FONTS) {
      this.add('bad_value', field, `${field} must list at most ${MAX_FONTS} fonts`);
      return [];
    }
    const families: string[] = [];
    value.forEach((entry: unknown, index) => {
      const where = `${field}[${index}]`;
      const map = this.object(entry, where);
      if (map === null) return;
      if (!this.onlyKeys(map, where, ['family', 'files'])) return;
      if (!('files' in map)) {
        const files = join(where, 'files');
        this.add('bad_value', files, `${files} must list 1 to 16 files`);
        return;
      }
      const before = this.list.length;
      this.font(map, where);
      if (this.list.length > before || typeof map.family !== 'string') return;
      if (families.includes(map.family)) {
        this.add('bad_value', join(where, 'family'), `${map.family} is in ${field} twice`);
        return;
      }
      families.push(map.family);
    });
    return families;
  }

  fieldFont(value: unknown, at: string, own: readonly string[]): void {
    const map = this.object(value, at);
    if (map === null) return;
    if (!this.onlyKeys(map, at, ['family', 'weight', 'style'])) return;
    const familyField = join(at, 'family');
    if (!isFamily(map.family)) {
      this.add('bad_family', familyField, `${familyField} is no family's name`);
      return;
    }
    if (!isKnownFamily(map.family) && !own.includes(map.family)) {
      this.add(
        'unknown_family',
        familyField,
        `${map.family} is neither bundled nor generic nor one of the design's fonts`,
      );
      return;
    }
    const weight = map.weight;
    if (
      'weight' in map &&
      !(typeof weight === 'number' && Number.isInteger(weight) && weight >= 1 && weight <= 1000)
    ) {
      this.add(
        'bad_value',
        join(at, 'weight'),
        `${join(at, 'weight')} is no whole number from 1 to 1000`,
      );
    }
    if ('style' in map && map.style !== 'normal' && map.style !== 'italic') {
      this.add('bad_value', join(at, 'style'), `${join(at, 'style')} is neither normal nor italic`);
    }
  }

  /** The checks of one field; `false` if it is no object of a known kind. */
  field(value: unknown, at: string, page: PageSize | null, own: readonly string[]): boolean {
    const map = this.object(value, at);
    if (map === null) return false;
    const kind = map.kind as CertificateFieldKind;
    if (typeof kind !== 'string' || !Object.hasOwn(TEXT_KINDS, kind)) {
      this.add(
        'bad_value',
        join(at, 'kind'),
        `${join(at, 'kind')} is none of ${fieldKinds.join(', ')}`,
      );
      return false;
    }
    this.onlyKeys(map, at, fieldKeys(kind));
    if ('id' in map && !(typeof map.id === 'string' && FIELD_ID.test(map.id))) {
      this.add('bad_id', join(at, 'id'), `${join(at, 'id')} is no id: 1 to 40 of a-z, 0-9 and -`);
    }
    // A page against the rules: no field is longer than A4's long edge.
    const { width: pageWidth, height: pageHeight } = page ?? { width: 297, height: 297 };
    const x = this.tenths(map.x, join(at, 'x'), 0, pageWidth - MIN_FIELD_EDGE);
    const follows = 'follows' in map;
    if (follows && 'y' in map) {
      this.add(
        'bad_value',
        join(at, 'y'),
        `${join(at, 'y')} is not for a field that follows another: it has its follows`,
      );
    }
    const y = follows ? null : this.tenths(map.y, join(at, 'y'), 0, pageHeight - MIN_FIELD_EDGE);
    if (follows) {
      const where = join(at, 'follows');
      const followed = this.object(map.follows, where);
      if (followed !== null && this.onlyKeys(followed, where, ['field', 'gap'])) {
        if (
          'field' in followed &&
          !(typeof followed.field === 'string' && FIELD_ID.test(followed.field))
        ) {
          this.add('bad_id', join(where, 'field'), `${join(where, 'field')} is no id`);
        }
        this.optional(followed, where, 'gap', -pageHeight, pageHeight, 1);
      }
    }
    const width = this.tenths(map.width, join(at, 'width'), MIN_FIELD_EDGE, pageWidth);
    const height = this.tenths(map.height, join(at, 'height'), MIN_FIELD_EDGE, pageHeight);
    this.optional(map, at, 'rotate', -180, 180, 1);
    if (page !== null && x !== null && width !== null && x + width > pageWidth * 10) {
      this.add('bad_value', join(at, 'x'), `${join(at, 'x')} and the width reach past the page`);
    }
    if (page !== null && y !== null && height !== null && y + height > pageHeight * 10) {
      this.add('bad_value', join(at, 'y'), `${join(at, 'y')} and the height reach past the page`);
    }
    if (isImageKind(kind)) {
      if (kind === 'image') this.path(map.file, join(at, 'file'), 'image');
      this.choice(map, at, 'fit', ['contain', 'cover']);
      this.choice(map, at, 'align', ['left', 'center', 'right']);
      this.choice(map, at, 'valign', ['top', 'middle', 'bottom']);
      this.box(map, at, 'box');
      return true;
    }
    if (!isTextKind(kind)) {
      if (kind === 'line') {
        this.color(map, at, 'color');
        this.optional(map, at, 'thickness', 0.05, 10, 2);
      } else {
        this.boxLook(map, at, 'color');
      }
      return true;
    }
    if (kind === 'text') this.template(map, at, 'text');
    if ('font' in map) this.fieldFont(map.font, join(at, 'font'), own);
    const size = this.decimal(map.size, join(at, 'size'), MIN_TEXT_SIZE, MAX_TEXT_SIZE, 2);
    // In tenths of a pt, as `decimal` gives them with two decimals.
    let minSize: number | null = size === null ? null : defaultMinSize(size / 100) * 100;
    for (const key of ['min_size', 'wrap_size']) {
      if (!(key in map)) continue;
      const field = join(at, key);
      const value = this.decimal(map[key], field, MIN_TEXT_SIZE, MAX_TEXT_SIZE, 2);
      if (value !== null && size !== null && value > size) {
        this.add('bad_value', field, `${field} is more than the size`);
      } else if (key === 'min_size') {
        minSize = value;
      } else if (value !== null && minSize !== null && value < minSize) {
        this.add('bad_value', field, `${field} is less than the smallest size`);
      }
    }
    this.color(map, at, 'color');
    this.choice(map, at, 'align', ['left', 'center', 'right']);
    this.choice(map, at, 'valign', ['top', 'middle', 'bottom']);
    this.optional(map, at, 'line_height', 0.5, 3, 2);
    this.optional(map, at, 'letter_spacing', -0.5, 2, 3);
    this.flag(map, at, 'balance_spacing');
    this.flag(map, at, 'uppercase');
    this.part(map, at, 'shadow', ['x', 'y', 'color'], (shadow, where) => {
      this.optional(shadow, where, 'x', -10, 10, 1);
      this.optional(shadow, where, 'y', -10, 10, 1);
      this.color(shadow, where, 'color');
    });
    this.box(map, at, 'box');
    if (kind === 'place') {
      this.flag(map, at, 'scale_by_digits');
      this.part(map, at, 'suffix', ['scale', 'color', 'gap'], (part, where) => {
        this.optional(part, where, 'scale', 0.1, 1, 2);
        this.color(part, where, 'color');
        this.optional(part, where, 'gap', 0, 2, 3);
      });
      this.part(map, at, 'word', ['size', 'color', 'gap', 'letter_spacing'], (part, where) => {
        this.optional(part, where, 'size', MIN_TEXT_SIZE, MAX_TEXT_SIZE, 2);
        this.color(part, where, 'color');
        this.optional(part, where, 'gap', 0, 100, 1);
        this.optional(part, where, 'letter_spacing', -0.5, 2, 3);
      });
    }
    if (kind === 'signature') {
      this.template(map, at, 'text', true);
      this.color(map, at, 'line_color');
      this.optional(map, at, 'line_width', 0, 5, 2);
    }
    if (kind === 'values') {
      this.choice(map, at, 'layout', ['row', 'column', 'table']);
      this.optional(map, at, 'label_size', MIN_TEXT_SIZE, MAX_TEXT_SIZE, 2);
      this.color(map, at, 'label_color');
      if ('label_font' in map) this.fieldFont(map.label_font, join(at, 'label_font'), own);
      this.optional(map, at, 'label_letter_spacing', -0.5, 2, 3);
      this.flag(map, at, 'label_uppercase');
      this.optional(map, at, 'label_gap', 0, 20, 1);
      this.color(map, at, 'rule_color');
      this.optional(map, at, 'rule_width', 0, 5, 2);
      this.optional(map, at, 'divider_width', 0, 5, 2);
      this.optional(map, at, 'padding', 0, 20, 1);
      this.flag(map, at, 'label_above');
      this.box(map, at, 'cell');
      this.optional(map, at, 'cell_gap', 0, 20, 1);
      this.optional(map, at, 'icon_size', 1, 50, 1);
      this.perValue(map, at);
    }
    return true;
  }

  /** How a box looks, in `map` at `at`: its fill at `fill`, its border,
   * corners, slant and padding (the keys are checked by the caller). */
  boxLook(map: Record<string, unknown>, at: string, fill: string): void {
    this.color(map, at, fill);
    this.color(map, at, 'border_color');
    this.optional(map, at, 'border_width', 0, 5, 2);
    this.choice(map, at, 'border_style', ['solid', 'dashed']);
    this.optional(map, at, 'radius', 0, 150, 1);
    this.optional(map, at, 'skew', -45, 45, 1);
    this.optional(map, at, 'padding_x', 0, 20, 1);
    this.optional(map, at, 'padding_y', 0, 20, 1);
  }

  /** A box at `key` of `map`, if it is given. */
  box(map: Record<string, unknown>, at: string, key: string): void {
    this.part(map, at, key, ['fill', ...BOX_KEYS], (part, where) =>
      this.boxLook(part, where, 'fill'),
    );
  }

  /** How single values differ, at `per_value` of `map`. */
  perValue(map: Record<string, unknown>, at: string): void {
    this.part(map, at, 'per_value', [...CERTIFICATE_VALUES], (values, where) => {
      for (const [id, entry] of Object.entries(values)) {
        const here = join(where, id);
        const look = this.object(entry, here);
        if (look === null || !this.onlyKeys(look, here, PER_VALUE_KEYS)) continue;
        for (const key of ['color', 'label_color', 'fill', 'border_color']) {
          this.color(look, here, key);
        }
        this.optional(look, here, 'weight', 0.1, 10, 2);
        if ('icon' in look) this.path(look.icon, join(here, 'icon'), 'image');
      }
    });
  }

  /** An object at `key` of `map` with `keys`, checked by `check`. */
  part(
    map: Record<string, unknown>,
    at: string,
    key: string,
    keys: string[],
    check: (part: Record<string, unknown>, where: string) => void,
  ): void {
    if (!(key in map)) return;
    const where = join(at, key);
    const part = this.object(map[key], where);
    if (part !== null && this.onlyKeys(part, where, keys)) check(part, where);
  }

  /** The ids of the fields and whom they follow, and that a following
   * field stays on the page while every field shows something. */
  order(fields: readonly CertificateField[], at: string, page: PageSize): void {
    const ends: number[] = [];
    fields.forEach((field, index) => {
      const here = `${at}[${index}]`;
      if (field.id !== undefined && fields.slice(0, index).some((other) => other.id === field.id)) {
        this.add(
          'bad_value',
          join(here, 'id'),
          `${join(here, 'id')} is the id of an earlier field too`,
        );
      }
      let top = typeof field.y === 'number' ? field.y : 0;
      if (field.follows !== undefined) {
        const followed =
          field.follows.field === undefined
            ? index - 1
            : fields.slice(0, index).findIndex((other) => other.id === field.follows?.field);
        if (followed < 0) {
          const where =
            field.follows.field === undefined ? join(here, 'follows') : `${here}.follows.field`;
          this.add('bad_value', where, `${where} names no field before this one to follow`);
        } else {
          top = ends[followed] + (field.follows.gap ?? 0);
          if (top < -1e-6 || top + field.height > page.height + 1e-6) {
            this.add(
              'bad_value',
              `${here}.follows.gap`,
              `${here}.follows.gap puts the field past the page`,
            );
          }
        }
      }
      ends.push(top + field.height);
    });
  }

  design(value: unknown, at: string): void {
    const map = this.object(value, at, 'bad_manifest');
    if (map === null) return;
    this.onlyKeys(map, at, ['page', 'paper', 'background', 'logo', 'fonts', 'fields']);
    let page: PageSize | null = null;
    if (map.page === 'portrait' || map.page === 'landscape') {
      page = pageSize(map.page);
    } else {
      this.add(
        'bad_value',
        join(at, 'page'),
        `${join(at, 'page')} is neither portrait nor landscape`,
      );
    }
    this.color(map, at, 'paper');
    if ('background' in map) {
      const field = join(at, 'background');
      const background = this.object(map.background, field);
      if (background !== null) {
        this.onlyKeys(background, field, ['file']);
        this.path(background.file, join(field, 'file'), 'image');
      }
    }
    if ('logo' in map) this.path(map.logo, join(at, 'logo'), 'image');
    const own = 'fonts' in map ? this.ownFonts(map.fonts, at) : [];
    const fieldsAt = join(at, 'fields');
    if (!Array.isArray(map.fields) || map.fields.length > MAX_FIELDS) {
      this.add('bad_value', fieldsAt, `${fieldsAt} must list at most ${MAX_FIELDS} fields`);
      return;
    }
    const before = this.list.length;
    const read = map.fields.map((entry: unknown, index) =>
      this.field(entry, `${fieldsAt}[${index}]`, page, own),
    );
    // In order only when every field could be read, as the service does.
    if (page !== null && this.list.length === before && read.every(Boolean)) {
      this.order(map.fields as CertificateField[], fieldsAt, page);
    }
  }
}

/** What is wrong with a certificate design, each problem with the field
 * as the service names it: `certificate.fields[3].x` for the design of a
 * manifest, `<at>.fields[3].x` for one at `at` (the API's `design`). None
 * for a valid one. Whether the files named are in the package only the
 * service can tell. */
export function certificateProblems(design: unknown, at = 'certificate'): ThemeProblem[] {
  const problems = new DesignProblems();
  problems.design(design, at);
  return problems.list;
}

/** What is wrong with the manifest of a package of themes and
 * certificate designs. Only tests use it, to hold the example manifests the
 * service is tested with (schemas/examples) to the same rules. */
export function extensionProblems(manifest: unknown): ThemeProblem[] {
  return manifestProblems(manifest, {
    themes: themePart,
    certificates: (design, at) => certificateProblems(design, at),
  });
}
