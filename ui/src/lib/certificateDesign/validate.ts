// The rules of a certificate design (an extension package of the kind
// `certificate`), as the service checks them
// (crates/slotpilot-store/src/certificate_file.rs): the service is the
// boundary, this mirror gives an editor its answer at once. It names every
// problem it finds, in the order the service checks, so the first is the
// one the service would give. Tested against the examples in
// schemas/examples/ and the service's table of rules. See
// docs/development/extensions.md, "Certificate designs".

import type { CertificateFieldKind, CertificatePage } from '../api';
import {
  Problems,
  isColor,
  isFamily,
  isKnownFamily,
  manifestProblems,
  themeProblems,
  type ThemeProblem,
} from '../appearance/validate';

/** The most fields of a design. */
export const MAX_FIELDS = 60;
/** The most font families of a design's own. */
export const MAX_FONTS = 8;
/** The most characters of a free text. */
export const MAX_TEXT_CHARS = 500;
/** The smallest and the largest size of a text, in pt. */
export const MIN_TEXT_SIZE = 4;
export const MAX_TEXT_SIZE = 200;
/** The smallest width and height of a field, in mm. */
export const MIN_FIELD_EDGE = 1;

/** The size of a page in mm. */
export interface PageSize {
  width: number;
  height: number;
}

/** A4, upright or on its side. */
export function pageSize(page: CertificatePage): PageSize {
  return page === 'landscape' ? { width: 297, height: 210 } : { width: 210, height: 297 };
}

/** Whether each kind of field shows a text (else an image). */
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
} satisfies Record<CertificateFieldKind, boolean>;

/** Every kind of field, texts first. */
export const fieldKinds = Object.keys(TEXT_KINDS) as CertificateFieldKind[];

/** Whether a field of `kind` shows a text (else an image). */
export function isTextKind(kind: CertificateFieldKind): boolean {
  return TEXT_KINDS[kind];
}

/** The keys a field of `kind` may have, `kind` and its place first. */
export function fieldKeys(kind: CertificateFieldKind): string[] {
  const keys = ['kind', 'x', 'y', 'width', 'height'];
  if (kind === 'text') keys.push('text');
  if (kind === 'image') keys.push('file');
  if (isTextKind(kind)) keys.push('font', 'size', 'min_size', 'color', 'align');
  else keys.push('fit');
  if (kind === 'signature') keys.push('line_color');
  if (kind === 'values') keys.push('layout', 'label_size', 'label_color');
  return keys;
}

/** The smallest size a text takes if its field gives none: half its
 * size, to a tenth below, at least 4 pt. */
export function defaultMinSize(size: number): number {
  return Math.max(MIN_TEXT_SIZE * 10, Math.floor(Math.round(size * 10) / 2)) / 10;
}

const join = (field: string, key: string) => `${field}.${key}`;

/** The checks of one design, at `at` (`certificate` in a manifest). */
class DesignProblems extends Problems {
  /** A number at `field` from `min` to `max` with at most one decimal, as
   * tenths; `null` (and a problem) if it is none. */
  tenths(value: unknown, field: string, min: number, max: number): number | null {
    const scaled = typeof value === 'number' ? value * 10 : NaN;
    const rounded = Math.round(scaled);
    if (
      !Number.isFinite(scaled) ||
      Math.abs(scaled - rounded) > 1e-6 ||
      rounded < min * 10 ||
      rounded > max * 10
    ) {
      this.add(
        'bad_value',
        field,
        `${field} is no number from ${min} to ${max} with at most one decimal`,
      );
      return null;
    }
    return rounded;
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

  field(value: unknown, at: string, page: PageSize | null, own: readonly string[]): void {
    const map = this.object(value, at);
    if (map === null) return;
    const kind = map.kind as CertificateFieldKind;
    if (typeof kind !== 'string' || !Object.hasOwn(TEXT_KINDS, kind)) {
      this.add(
        'bad_value',
        join(at, 'kind'),
        `${join(at, 'kind')} is none of ${fieldKinds.join(', ')}`,
      );
      return;
    }
    this.onlyKeys(map, at, fieldKeys(kind));
    // A page against the rules: no field is longer than A4's long edge.
    const { width: pageWidth, height: pageHeight } = page ?? { width: 297, height: 297 };
    const x = this.tenths(map.x, join(at, 'x'), 0, pageWidth - MIN_FIELD_EDGE);
    const y = this.tenths(map.y, join(at, 'y'), 0, pageHeight - MIN_FIELD_EDGE);
    const width = this.tenths(map.width, join(at, 'width'), MIN_FIELD_EDGE, pageWidth);
    const height = this.tenths(map.height, join(at, 'height'), MIN_FIELD_EDGE, pageHeight);
    if (page !== null && x !== null && width !== null && x + width > pageWidth * 10) {
      this.add('bad_value', join(at, 'x'), `${join(at, 'x')} and the width reach past the page`);
    }
    if (page !== null && y !== null && height !== null && y + height > pageHeight * 10) {
      this.add('bad_value', join(at, 'y'), `${join(at, 'y')} and the height reach past the page`);
    }
    if (!isTextKind(kind)) {
      if (kind === 'image') this.path(map.file, join(at, 'file'), 'image');
      this.choice(map, at, 'fit', ['contain', 'cover']);
      return;
    }
    if (kind === 'text') {
      const text = map.text;
      if (typeof text !== 'string' || [...text].length < 1 || [...text].length > MAX_TEXT_CHARS) {
        this.add(
          'bad_value',
          join(at, 'text'),
          `${join(at, 'text')} is no text of 1 to ${MAX_TEXT_CHARS} characters`,
        );
      }
    }
    if ('font' in map) this.fieldFont(map.font, join(at, 'font'), own);
    const size = this.tenths(map.size, join(at, 'size'), MIN_TEXT_SIZE, MAX_TEXT_SIZE);
    if ('min_size' in map) {
      const field = join(at, 'min_size');
      const minSize = this.tenths(map.min_size, field, MIN_TEXT_SIZE, MAX_TEXT_SIZE);
      if (minSize !== null && size !== null && minSize > size) {
        this.add('bad_value', field, `${field} is more than the size`);
      }
    }
    this.color(map, at, 'color');
    this.choice(map, at, 'align', ['left', 'center', 'right']);
    if (kind === 'signature') this.color(map, at, 'line_color');
    if (kind === 'values') {
      this.choice(map, at, 'layout', ['row', 'column']);
      if ('label_size' in map) {
        this.tenths(map.label_size, join(at, 'label_size'), MIN_TEXT_SIZE, MAX_TEXT_SIZE);
      }
      this.color(map, at, 'label_color');
    }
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
    map.fields.forEach((entry: unknown, index) => {
      this.field(entry, `${fieldsAt}[${index}]`, page, own);
    });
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

/** What is wrong with the manifest of a package of either kind this
 * version loads: a theme or a certificate design. */
export function extensionProblems(manifest: unknown): ThemeProblem[] {
  return manifestProblems(manifest, {
    theme: themeProblems,
    certificate: (design) => certificateProblems(design),
  });
}
