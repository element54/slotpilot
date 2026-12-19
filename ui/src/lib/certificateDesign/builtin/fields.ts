// Helpers that spell out the fields of the certificate designs built in
// (classic.ts, minimal.ts) with every default filled in, as the service
// gives a design (`CertificateLayout`), so they can be copied as they are.

import type {
  CertificateBox,
  CertificateField,
  CertificateFieldFont,
  CertificateTextStyle,
  CertificateValuesStyle,
} from '../../api';

/** Where a field is: at `y`, or below an earlier field. */
export type Frame = {
  id?: string;
  x: number;
  width: number;
  height: number;
} & ({ y: number; follows?: never } | { follows: { field?: string; gap: number }; y?: never });

/** A font of the bundled ones. */
export const font = (
  family: string,
  weight = 400,
  style: CertificateFieldFont['style'] = 'normal',
): CertificateFieldFont => ({ family, weight, style });

/** How a text looks, every default filled in: no shrinking unless
 * `min_size` says so, wrapping at `min_size` unless `wrap_size` says. */
export function textStyle(
  size: number,
  color: string,
  textFont: CertificateFieldFont,
  over: Partial<CertificateTextStyle> = {},
): CertificateTextStyle {
  const min = over.min_size ?? size;
  return {
    font: textFont,
    size,
    min_size: min,
    wrap_size: over.wrap_size ?? min,
    color,
    align: 'center',
    valign: 'middle',
    line_height: 1.15,
    letter_spacing: 0,
    balance_spacing: true,
    uppercase: false,
    ...over,
  };
}

/** The values block's own look, every default filled in. */
export function valuesStyle(
  labelFont: CertificateFieldFont,
  labelSize: number,
  labelColor: string,
  over: Partial<CertificateValuesStyle> = {},
): CertificateValuesStyle {
  return {
    layout: 'row',
    label_size: labelSize,
    label_color: labelColor,
    label_font: labelFont,
    label_letter_spacing: 0,
    label_uppercase: false,
    label_gap: 0.5,
    rule_color: labelColor,
    rule_width: 0,
    divider_width: 0,
    padding: 0,
    label_above: false,
    cell_gap: 0,
    icon_size: 8,
    ...over,
  };
}

/** A box, every default filled in: no fill, no border. */
export function box(over: Partial<CertificateBox> = {}): CertificateBox {
  return {
    border_color: '#000000',
    border_width: 0,
    border_style: 'solid',
    radius: 0,
    skew: 0,
    padding_x: 0,
    padding_y: 0,
    ...over,
  };
}

/** A field of the kind `box` filled with `color`, every default of its
 * border filled in. */
export const filledBox = (
  frame: Frame,
  color: string,
  over: Partial<Omit<CertificateBox, 'fill' | 'padding_x' | 'padding_y'>> = {},
): CertificateField => {
  const { padding_x: _x, padding_y: _y, fill: _fill, ...look } = box(over);
  return field({ kind: 'box', ...frame, color, ...look });
};

/** A field as the service gives it, not turned unless it says so. */
export const field = (value: object): CertificateField =>
  ({ rotate: 0, ...value }) as CertificateField;
