// How a certificate design of one's own is drawn (certificates/OwnDesign.svelte):
// what each field shows of a certificate, the addresses of the package's
// files, the design's fonts as `@font-face` rules and the styles of the
// page and its fields in mm and pt. Pure functions of the design, the
// certificate and the page's origin.
//
// Only what the rules allow is written into styles: addresses of the
// package's files or of a draft's `blob:` files (isAllowedUrl), colours in
// hex, families of the design's own under names of their own, bundled or
// generic ones, and numbers. A draft against the rules is drawn with the
// defaults where it breaks them. See docs/development/extensions.md,
// "Certificate designs".

import type { CertificateDesignDetail, CertificateField, CertificateTextStyle } from '../api';
import { bundledFont, loadedOnEveryPage } from '../bundledFonts';
import { digitScale, ordinal, placeAndDate } from '../certificates';
import { fillTemplate } from '../placeholders';
import { CERTIFICATE_WORDS, type CertificateWord } from './vocabulary';
import { fontFaceCss, fontSource, isAllowedUrl, type FontFaceRule } from '../appearance/css';
import {
  GENERIC_FAMILIES,
  isColor,
  isKnownFamily,
  isPartId,
  isValidId,
  isWeight,
} from '../appearance/validate';
import type { DesignProps } from '../../certificates/props';
import { isTextKind } from './validate';

/** What a design draws a certificate from: the same as the built-in
 * designs get. `logo` is the first of its chain that loads, the design's
 * own first (`certificateLogos(designLogo(design, origin), settings,
 * trackLogo, themeLogo)`, lib/printLogo.ts). */
export type DesignData = DesignProps;

/** A value of the values block: its label and the value. */
export interface ShownValue {
  id: string;
  label: string;
  value: string;
}

/** The family a text has when its own cannot be used. */
const DEFAULT_FAMILY = 'Inter';
const DEFAULT_COLOR = '#000000';
const DEFAULT_LINE_HEIGHT = 1.15;
const FALLBACK = 'system-ui, sans-serif';

/** The value `{name}` (`{name|format}`) of a text stands for; empty for
 * what the certificate lacks and for a name it does not know. */
export function placeholderValue(name: string, format: string | null, data: DesignData): string {
  const { certificate, texts } = data;
  switch (name) {
    case 'place':
      return ordinal(certificate.place, data.language, data.t).join('');
    case 'name':
      return certificate.name;
    case 'drivers':
      return certificate.drivers.join(format === 'comma' ? ', ' : ' · ');
    case 'car':
      return certificate.car ?? '';
    case 'run':
      return data.subtitle;
    case 'event':
      return texts.event;
    case 'location':
      return texts.location;
    case 'date':
      return texts.date;
    case 'signature':
      return texts.signature;
    case 'location_date':
      return placeAndDate(texts, data.t);
    default:
      return '';
  }
}

/** The word `{t:word}` stands for, in the page's language; empty for one
 * it does not know. */
export function placeholderWord(word: string, data: DesignData): string {
  if (!Object.hasOwn(CERTIFICATE_WORDS, word)) return '';
  if (word === 'entrant' && data.certificate.team) return data.t('certificate.row.team');
  return data.t(CERTIFICATE_WORDS[word as CertificateWord]);
}

/** A text with placeholders filled in from `data` (lib/placeholders.ts). */
export function filledText(text: string, data: DesignData): string {
  return fillTemplate(
    text,
    (name, format) => placeholderValue(name, format, data),
    (word) => placeholderWord(word, data),
  );
}

/** The text a text field shows; empty for what the certificate lacks
 * (the drivers of a single driver, a car not known, no run, a free text
 * whose every line names only what is missing) and for an image or the
 * values block. */
export function fieldText(field: CertificateField, data: DesignData): string {
  switch (field.kind) {
    case 'text':
      return filledText(field.text, data);
    case 'signature':
      return filledText(field.text ?? '{signature}', data);
    case 'place':
    case 'name':
    case 'drivers':
    case 'car':
    case 'run':
    case 'event':
    case 'location':
    case 'date':
      return placeholderValue(field.kind, null, data);
    default:
      return '';
  }
}

/** The place in its parts: the number and its suffix ("1" and "st"), or
 * the whole ordinal and no suffix where the language puts no number
 * first. */
export function placeParts(data: DesignData): { number: string; suffix: string } {
  const [number, suffix] = ordinal(data.certificate.place, data.language, data.t);
  return { number, suffix };
}

/** The share of its size a place field's number is set in: smaller for
 * more digits if the field says so. */
export function placeScale(field: CertificateField, data: DesignData): number {
  if (field.kind !== 'place' || !field.scale_by_digits) return 1;
  return digitScale(placeParts(data).number.length);
}

/** The values of the values block: those the built-in designs show for
 * the kind of run (`Certificate.stats`), each with its label. */
export function fieldValues(data: DesignData): ShownValue[] {
  return data.certificate.stats.map((stat) => ({
    id: stat.id,
    label: data.t(`certificate.stat.${stat.id}`),
    value: stat.value,
  }));
}

/** An image of a certificate design built in, as the UI serves it. */
const BUILTIN_FILE = /^\/certificates\/[a-z]+\/[a-z0-9-]+\.svg$/;

/** Where the file at `path` of the design is served, if it may be loaded
 * from there (the package's files, a draft's `blob:` files, the images
 * of a design built in); `null` for none. */
export function designFile(
  design: CertificateDesignDetail,
  path: string | undefined,
  origin: string,
): string | null {
  if (path === undefined || !Object.hasOwn(design.files, path)) return null;
  const url = design.files[path];
  return isAllowedUrl(url, origin) || BUILTIN_FILE.test(url) ? url : null;
}

/** The design's own logo, `null` for none: the first in the chain of the
 * logo field. */
export function designLogo(design: CertificateDesignDetail, origin: string): string | null {
  return designFile(design, design.design.logo, origin);
}

/** The image that covers the page, `null` for none. */
export function backgroundImage(design: CertificateDesignDetail, origin: string): string | null {
  return designFile(design, design.design.background?.file, origin);
}

/** The image an image field shows, `null` for none (nothing is drawn). */
export function fieldImage(
  field: CertificateField,
  data: DesignData,
  design: CertificateDesignDetail,
  origin: string,
): string | null {
  switch (field.kind) {
    case 'logo':
      return data.logo;
    case 'driver_photo':
      return data.photo;
    case 'car_image':
      return data.carImage;
    case 'image':
      return designFile(design, field.file, origin);
    default:
      return null;
  }
}

/** The name the design's own font at `index` is declared under, so it
 * mixes with no font of the same name of a theme or another design: the
 * design's id (`<package>/<part>`) with `_` for the `/`, which no id has.
 * A draft without an id yet is `draft`. */
export function ownFamilyName(id: string, index: number): string {
  const name = isPartId(id) ? id.replace('/', '_') : isValidId(id) ? id : 'draft';
  return `slotpilot-certificate-${name}-${index}`;
}

/** The index of the design's own font named `family`, -1 for none. */
function ownFont(design: CertificateDesignDetail, family: string): number {
  return design.design.fonts.findIndex((font) => font.family === family);
}

/** The CSS `font-family` of a text: the design's own font first (it wins
 * over a bundled one of the same name), else the bundled or generic one;
 * the default for any other. */
export function fontStack(
  font: CertificateTextStyle['font'],
  design: CertificateDesignDetail,
): string {
  const own = ownFont(design, font.family);
  if (own >= 0) return `"${ownFamilyName(design.id, own)}", ${FALLBACK}`;
  if (GENERIC_FAMILIES.includes(font.family)) return font.family;
  const family = isKnownFamily(font.family) ? font.family : DEFAULT_FAMILY;
  return `"${family}", ${FALLBACK}`;
}

/** The `@font-face` rules the design needs: its own fonts under their
 * own names, from allowed addresses only, and the bundled fonts its
 * fields use that not every page has. Empty if it needs none. */
export function designFontCss(design: CertificateDesignDetail, origin: string): string {
  const rules: FontFaceRule[] = [];
  design.design.fonts.forEach((font, index) => {
    for (const file of font.files) {
      const url = designFile(design, file.file, origin);
      if (url === null) continue;
      rules.push({
        family: `"${ownFamilyName(design.id, index)}"`,
        src: fontSource(url),
        weight: file.weight !== undefined && isWeight(file.weight) ? file.weight : null,
        style: file.style === 'normal' || file.style === 'italic' ? file.style : null,
      });
    }
  });
  const bundled = new Set<string>();
  for (const field of design.design.fields) {
    if (!('font' in field) || ownFont(design, field.font.family) >= 0) continue;
    const font = bundledFont(field.font.family);
    if (font === undefined || loadedOnEveryPage(font) || bundled.has(font.family)) continue;
    bundled.add(font.family);
    for (const file of font.files) {
      rules.push({
        family: `"${font.family}"`,
        src: fontSource(file.file),
        weight: file.weight,
        style: file.style,
        unicodeRange: file.unicode_range,
      });
    }
  }
  return rules.map(fontFaceCss).join('');
}

/** A length or size as CSS writes it, `null` for no number. */
function measure(value: unknown, unit: string): string | null {
  return typeof value === 'number' && Number.isFinite(value) ? `${value}${unit}` : null;
}

/** Declarations as a `style` attribute, leaving out those without value. */
function declarations(entries: [string, string | null][]): string {
  return entries
    .filter(([, value]) => value !== null)
    .map(([name, value]) => `${name}: ${value};`)
    .join(' ');
}

/** The index of the field `fields[index]` follows, `-1` for none (it has
 * its `y`, or it follows nothing it may: then it is drawn at the top). */
export function followedIndex(fields: readonly CertificateField[], index: number): number {
  const follows = fields[index]?.follows;
  if (follows === undefined) return -1;
  if (follows.field === undefined) return index - 1;
  return fields.slice(0, index).findIndex((field) => field.id === follows.field);
}

/** Where each field starts down the page, in mm, in the order of the
 * fields: its `y`, or the end of the field it follows and its gap. Where
 * a field ends: its start and height if it shows something (`shown`),
 * less the room a field aligned to the top leaves free below its text
 * (`saved`, in mm), else where it would have started, so it takes no
 * room. */
export function fieldTops(
  fields: readonly CertificateField[],
  shown: (index: number) => boolean,
  saved: (index: number) => number = () => 0,
): number[] {
  const tops: number[] = [];
  const ends: number[] = [];
  fields.forEach((field, index) => {
    const followed = followedIndex(fields, index);
    const gap = field.follows?.gap ?? 0;
    const top =
      field.follows === undefined
        ? finite(field.y)
        : followed >= 0
          ? ends[followed] + finite(gap)
          : 0;
    tops.push(top);
    ends.push(
      shown(index)
        ? top + Math.max(0, finite(field.height) - Math.max(0, finite(saved(index))))
        : field.follows !== undefined && followed >= 0
          ? ends[followed]
          : top,
    );
  });
  return tops;
}

/** The room in px a field aligned to the top leaves free below its text:
 * its height less that of its text, nothing if the text needs more. */
export function savedRoom(field: number, text: number): number {
  return field > 0 && text >= 0 ? Math.max(0, field - text) : 0;
}

const finite = (value: unknown) =>
  typeof value === 'number' && Number.isFinite(value) ? value : 0;

/** Where a field sits on the page, in mm: at `top` down the page
 * (`fieldTops`), its `y` if not given. */
export function frameStyle(field: CertificateField, top: number | undefined = field.y): string {
  return declarations([
    ['left', measure(field.x, 'mm')],
    ['top', measure(top, 'mm')],
    ['width', measure(field.width, 'mm')],
    ['height', measure(field.height, 'mm')],
  ]);
}

/** A font of a field as CSS declarations: its family, weight and style. */
function fontDeclarations(
  font: CertificateTextStyle['font'],
  design: CertificateDesignDetail,
): [string, string | null][] {
  const weight = font.weight;
  return [
    ['font-family', fontStack(font, design)],
    ['font-weight', isWeight(weight) && typeof weight === 'number' ? String(weight) : '400'],
    ['font-style', font.style === 'italic' ? 'italic' : 'normal'],
  ];
}

/** Letter spacing in em as CSS, `null` for none. */
function spacing(value: unknown): string | null {
  return typeof value === 'number' && Number.isFinite(value) && value !== 0 ? `${value}em` : null;
}

/** How a text field's text looks: its font, its size in pt (times
 * `scale`, a place's for its digits), its colour, alignment, line height
 * and capitals. Empty for a field without text. Its letter spacing goes
 * on the blocks of text themselves (`spacingStyle`), whose size `fit`
 * changes. */
export function textStyle(
  field: CertificateField,
  design: CertificateDesignDetail,
  scale = 1,
): string {
  if (!('font' in field)) return '';
  const lineHeight = field.line_height;
  return declarations([
    ...fontDeclarations(field.font, design),
    ['font-size', measure(field.size * scale, 'pt')],
    ['color', isColor(field.color) ? field.color : DEFAULT_COLOR],
    ['text-align', ['left', 'center', 'right'].includes(field.align) ? field.align : 'center'],
    [
      'line-height',
      typeof lineHeight === 'number' && Number.isFinite(lineHeight) && lineHeight > 0
        ? String(lineHeight)
        : String(DEFAULT_LINE_HEIGHT),
    ],
    ['text-transform', field.uppercase === true ? 'uppercase' : null],
  ]);
}

/** A text block's letter spacing, in em of its own size, and the room
 * that balances it (`balanceStyle`). */
export function spacingStyle(field: CertificateField): string {
  if (!('font' in field)) return '';
  const letters = spacing(field.letter_spacing);
  return `${letters === null ? '' : `letter-spacing: ${letters};`} ${balanceStyle(field)}`.trim();
}

/** The room a centred text's letter spacing (`spacing` in em, the field's
 * own if not given) asks before its first letter, so that the room after
 * its last letter is balanced: CSS for a text's block, empty for none. */
export function balanceStyle(field: CertificateField, spacing?: unknown): string {
  if (!('font' in field) || field.balance_spacing === false || field.align !== 'center') return '';
  const value = spacing === undefined ? field.letter_spacing : spacing;
  return typeof value === 'number' && Number.isFinite(value) && value !== 0
    ? `text-indent: ${value}em;`
    : '';
}

/** Where a text sits down its field, as the margins of its block: in the
 * middle (none), at the top or at the bottom. */
export function valignStyle(field: CertificateField): string {
  const valign = 'valign' in field ? field.valign : 'middle';
  if (valign === 'top') return 'margin-top: 0; margin-bottom: auto;';
  if (valign === 'bottom') return 'margin-top: auto; margin-bottom: 0;';
  return '';
}

/** A colour of the rules, else `fallback`. */
export function safeColor(color: unknown, fallback = DEFAULT_COLOR): string {
  return isColor(color) ? color : fallback;
}

/** How the `fit` action fits a text field: smaller down to its smallest
 * size, then wrapped at its wrapping size. */
export function fitOptions(field: CertificateField): { min: number; wrap: number } {
  if (!('font' in field) || !(field.size > 0)) return { min: 1, wrap: 1 };
  const share = (size: unknown) =>
    typeof size === 'number' ? Math.min(1, Math.max(0, size / field.size)) : null;
  const min = share(field.min_size) ?? 1;
  const wrap = share(field.wrap_size) ?? min;
  return { min, wrap: Math.max(min, wrap) };
}

/** The size of a values block's labels against its values, as `em`. */
export function labelScale(field: CertificateField): number {
  if (field.kind !== 'values' || !(field.size > 0) || !(field.label_size > 0)) return 0.5;
  return field.label_size / field.size;
}

/** How a values block's labels look: their font, size, colour, letter
 * spacing and capitals. */
export function labelStyle(field: CertificateField, design: CertificateDesignDetail): string {
  if (field.kind !== 'values') return '';
  return declarations([
    ...(field.label_font === undefined ? [] : fontDeclarations(field.label_font, design)),
    ['font-size', `${labelScale(field)}em`],
    ['color', safeColor(field.label_color, safeColor(field.color))],
    ['letter-spacing', spacing(field.label_letter_spacing)],
    ['text-transform', field.label_uppercase === true ? 'uppercase' : null],
  ]);
}

/** A values block's label in a row: its look and its balanced spacing. */
export function rowLabelStyle(field: CertificateField, design: CertificateDesignDetail): string {
  if (field.kind !== 'values') return '';
  return `${labelStyle(field, design)} ${balanceStyle(field, field.label_letter_spacing)}`.trim();
}

/** The lines and room of a values block: lines above and below, the
 * room inside them, the lines between the values (`--divider`) and the
 * room between a value and its label (`--label-gap`). */
export function valuesBlockStyle(field: CertificateField): string {
  if (field.kind !== 'values') return '';
  const color = safeColor(field.rule_color, safeColor(field.label_color, safeColor(field.color)));
  const rule = finite(field.rule_width);
  const padding = finite(field.padding);
  const divider = finite(field.divider_width);
  const gap = typeof field.label_gap === 'number' ? field.label_gap : 0.5;
  const table = field.layout === 'table';
  return declarations([
    ['border-top', rule > 0 ? `${rule}mm solid ${color}` : null],
    ['border-bottom', rule > 0 ? `${rule}mm solid ${color}` : null],
    ['padding-block', !table && padding > 0 ? `${padding}mm` : null],
    ['--cell-padding', table ? `${padding}mm` : null],
    ['--divider', divider > 0 ? `${divider}mm solid ${color}` : null],
    ['--label-gap', `${gap}mm`],
  ]);
}

/** Where an image sits in its field when it does not fill it. */
export function imageStyle(field: CertificateField): string {
  if (!('fit' in field)) return '';
  const across =
    'align' in field && ['left', 'right'].includes(field.align) ? field.align : 'center';
  const down =
    'valign' in field && field.valign === 'top'
      ? 'top'
      : 'valign' in field && field.valign === 'bottom'
        ? 'bottom'
        : 'center';
  return `object-position: ${across} ${down};`;
}

/** How a place field's suffix and word look, relative to its number. */
export function placeStyles(field: CertificateField): {
  suffix: string;
  word: string;
  plain: boolean;
} {
  if (field.kind !== 'place') return { suffix: '', word: '', plain: true };
  const suffix = field.suffix;
  const scale = typeof suffix?.scale === 'number' && suffix.scale > 0 ? suffix.scale : 1;
  const gap = finite(suffix?.gap);
  const color = safeColor(suffix?.color, safeColor(field.color));
  const word = field.word;
  return {
    // A suffix like the number stays in its text, shaped with it.
    plain: scale === 1 && gap === 0 && color === safeColor(field.color),
    suffix: declarations([
      ['font-size', scale === 1 ? null : `${scale}em`],
      ['color', color],
      ['margin-left', gap > 0 ? `${gap}em` : null],
      ['letter-spacing', 'normal'],
    ]),
    word:
      word === undefined
        ? ''
        : declarations([
            ['font-size', measure(word.size, 'pt')],
            ['color', safeColor(word.color, safeColor(field.color))],
            ['margin-left', measure(word.gap, 'mm')],
            ['letter-spacing', spacing(word.letter_spacing) ?? 'normal'],
          ]),
  };
}

/** Whether a field shows a text (else an image or a shape). */
export const isTextField = (field: CertificateField): boolean => isTextKind(field.kind);
