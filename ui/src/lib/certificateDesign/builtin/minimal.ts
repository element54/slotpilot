// The minimal certificate built in, as a field design, in the Swiss style:
// black on white, numbered rows under rules, one red accent. The rows of
// the result and the confirmation follow the driver's lines, so they move
// with a team's drivers and a missing car.

import type { CertificateLayout } from '../../api';
import { field, font, textStyle, valuesStyle } from './fields';

const ink = '#111111';
const mute = '#767676';
const red = '#e0301e';
const inter = font('Inter');
const bold = font('Inter', 700);

/** A row's rule across the page, `thickness` mm thick. */
const rule = (
  place: { y: number } | { follows: { field?: string; gap: number } },
  id: string,
  thickness = 0.15,
) => field({ kind: 'line', id, x: 20, ...place, width: 170, height: 1, color: ink, thickness });

/** A row's number and its label, in the column left of the values: below
 * the rule `row` and `gap` mm, the label starting `x` mm from the left,
 * after the number. */
const label = (row: string, number: string, word: string, x: number, gap = 1.7) => [
  field({
    kind: 'text',
    text: number,
    x: 20,
    follows: { field: row, gap },
    width: 10,
    height: 3.6,
    ...textStyle(8, ink, bold, { align: 'left', valign: 'top', line_height: 1.3 }),
  }),
  field({
    kind: 'text',
    text: `{t:${word}}`,
    x,
    follows: { field: row, gap },
    width: 62 - x,
    height: 3.6,
    ...textStyle(8, mute, inter, { align: 'left', valign: 'top', line_height: 1.3 }),
  }),
];

/** The values' column, from 70 mm to the right margin. */
const values = { x: 70, width: 120 };

export const minimal: CertificateLayout = {
  page: 'portrait',
  paper: '#ffffff',
  fonts: [],
  fields: [
    field({ kind: 'box', x: 20, y: 20, width: 6, height: 6, color: red }),
    field({
      kind: 'logo',
      x: 70,
      y: 20,
      width: 70,
      height: 12,
      fit: 'contain',
      align: 'left',
      valign: 'top',
    }),
    field({
      kind: 'text',
      text: '{location}\n{date}',
      x: 130,
      y: 20,
      width: 60,
      height: 7.7,
      ...textStyle(8, mute, inter, { align: 'right', valign: 'top', line_height: 1.35 }),
    }),

    rule({ y: 36 }, 'document', 0.35),
    ...label('document', '01', 'document', 24.6),
    field({
      kind: 'text',
      text: '{t:title}',
      ...values,
      y: 38.3,
      height: 15.6,
      ...textStyle(44, ink, bold, {
        min_size: 19.8,
        wrap_size: 30.8,
        align: 'left',
        valign: 'top',
        line_height: 1,
        letter_spacing: -0.02,
      }),
    }),

    rule({ y: 60.8 }, 'event'),
    ...label('event', '02', 'race', 25.2),
    field({
      kind: 'event',
      ...values,
      y: 63,
      height: 8.1,
      ...textStyle(20, ink, bold, {
        min_size: 12,
        wrap_size: 14,
        align: 'left',
        valign: 'top',
        letter_spacing: -0.01,
      }),
    }),
    field({
      kind: 'run',
      ...values,
      y: 71.2,
      height: 8.1,
      ...textStyle(20, mute, inter, {
        min_size: 12,
        wrap_size: 14,
        align: 'left',
        valign: 'top',
        letter_spacing: -0.01,
      }),
    }),

    rule({ y: 86.3 }, 'placing'),
    ...label('placing', '03', 'placing', 25.2),
    field({
      kind: 'place',
      x: 67.5,
      y: 88.5,
      width: 122.5,
      height: 69.3,
      ...textStyle(268.93, ink, bold, {
        align: 'left',
        valign: 'bottom',
        line_height: 0.73,
        letter_spacing: -0.06,
      }),
      scale_by_digits: true,
      suffix: { scale: 0.3, color: red, gap: 0.15 },
      word: { size: 26, color: ink, gap: 6, letter_spacing: -0.01 },
    }),

    rule({ y: 171.8 }, 'entrant'),
    ...label('entrant', '04', 'entrant', 25.3, 1.6),
    field({
      kind: 'name',
      ...values,
      y: 174.1,
      height: 12.5,
      ...textStyle(34, ink, bold, {
        min_size: 18.7,
        wrap_size: 23.8,
        align: 'left',
        valign: 'top',
        line_height: 1.05,
        letter_spacing: -0.025,
      }),
    }),
    field({
      kind: 'text',
      text: '{drivers|comma}',
      ...values,
      follows: { gap: 1.5 },
      height: 4.8,
      ...textStyle(11, mute, inter, { align: 'left', line_height: 1.23 }),
    }),
    field({
      kind: 'car',
      ...values,
      follows: { gap: 1.5 },
      height: 4.8,
      ...textStyle(11, mute, inter, { align: 'left', line_height: 1.23 }),
    }),

    rule({ follows: { gap: 7 } }, 'result'),
    ...label('result', '05', 'result', 25.2),
    field({
      kind: 'values',
      id: 'values',
      ...values,
      follows: { field: 'result', gap: 1.2 },
      height: 32.6,
      ...textStyle(11, ink, bold, { align: 'left', valign: 'top', line_height: 1.23 }),
      ...valuesStyle(inter, 11, mute, {
        layout: 'table',
        rule_color: '#c8c8c8',
        divider_width: 0.15,
        padding: 1.6,
      }),
    }),

    rule({ follows: { field: 'values', gap: 5.1 } }, 'confirmed'),
    ...label('confirmed', '06', 'confirmed', 25.2, 1.6),
    field({
      kind: 'text',
      text: '{location_date}',
      x: 70,
      follows: { field: 'confirmed', gap: 1 },
      width: 65.3,
      height: 20.5,
      ...textStyle(11, ink, inter, { align: 'left', valign: 'bottom', line_height: 1.23 }),
    }),
    field({
      kind: 'signature',
      text: '{t:where_when_short}',
      x: 70,
      follows: { field: 'confirmed', gap: 23 },
      width: 65.3,
      height: 6,
      ...textStyle(8, mute, inter, { align: 'left', valign: 'top', line_height: 1.22 }),
      line_color: ink,
      line_width: 0.35,
    }),
    field({
      kind: 'signature',
      text: '{signature}',
      x: 143.3,
      follows: { field: 'confirmed', gap: 23 },
      width: 46.7,
      height: 6,
      ...textStyle(8, mute, inter, { align: 'left', valign: 'top', line_height: 1.22 }),
      line_color: ink,
      line_width: 0.35,
    }),
  ],
};
