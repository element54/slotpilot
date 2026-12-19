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
import { ordinal } from '../certificates';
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
const FALLBACK = 'system-ui, sans-serif';

/** The text a text field shows; empty for what the certificate lacks
 * (the drivers of a single driver, a car not known, no run) and for an
 * image or the values block. */
export function fieldText(field: CertificateField, data: DesignData): string {
  const { certificate, texts } = data;
  switch (field.kind) {
    case 'text':
      return field.text;
    case 'place':
      return ordinal(certificate.place, data.language, data.t).join('');
    case 'name':
      return certificate.name;
    case 'drivers':
      return certificate.drivers.join(' · ');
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
    default:
      return '';
  }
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

/** Where the file at `path` of the design is served, if it may be loaded
 * from there; `null` for none. */
export function designFile(
  design: CertificateDesignDetail,
  path: string | undefined,
  origin: string,
): string | null {
  if (path === undefined || !Object.hasOwn(design.files, path)) return null;
  const url = design.files[path];
  return isAllowedUrl(url, origin) ? url : null;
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

/** Where a field sits on the page, in mm. */
export function frameStyle(field: CertificateField): string {
  return declarations([
    ['left', measure(field.x, 'mm')],
    ['top', measure(field.y, 'mm')],
    ['width', measure(field.width, 'mm')],
    ['height', measure(field.height, 'mm')],
  ]);
}

/** How a text field's text looks: its font, its size in pt, its colour
 * and alignment. Empty for an image. */
export function textStyle(field: CertificateField, design: CertificateDesignDetail): string {
  if (!('font' in field)) return '';
  const weight = field.font.weight;
  return declarations([
    ['font-family', fontStack(field.font, design)],
    ['font-weight', isWeight(weight) && typeof weight === 'number' ? String(weight) : '400'],
    ['font-style', field.font.style === 'italic' ? 'italic' : 'normal'],
    ['font-size', measure(field.size, 'pt')],
    ['color', isColor(field.color) ? field.color : DEFAULT_COLOR],
    ['text-align', ['left', 'center', 'right'].includes(field.align) ? field.align : 'center'],
  ]);
}

/** A colour of the rules, else `fallback`. */
export function safeColor(color: unknown, fallback = DEFAULT_COLOR): string {
  return isColor(color) ? color : fallback;
}

/** How the `fit` action fits a text field: smaller down to its smallest
 * size, then wrapped at it. */
export function fitOptions(field: CertificateField): { min: number; wrap: number } {
  if (!('font' in field) || !(field.size > 0)) return { min: 1, wrap: 1 };
  const min = Math.min(1, Math.max(0, field.min_size / field.size));
  return { min, wrap: min };
}

/** The size of a values block's labels against its values, as `em`. */
export function labelScale(field: CertificateField): number {
  if (field.kind !== 'values' || !(field.size > 0) || !(field.label_size > 0)) return 0.5;
  return field.label_size / field.size;
}

/** Whether a field shows a text (else an image). */
export const isTextField = (field: CertificateField): boolean => isTextKind(field.kind);
