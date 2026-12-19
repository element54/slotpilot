// The retro certificate built in, as a field design: a race poster of the
// 60s and 70s, cream paper, three stripes bending like a track corner, a
// sunburst and a medal with the place (the background), a title with a
// shadow, the name and its lines following each other and the values in
// round pills below them.

import type { CertificateLayout } from '../../api';
import { box, field, font, textStyle, valuesStyle } from './fields';

const brown = '#5a2e16';
const orange = '#d9662a';
const mustard = '#e3ac3f';
const cream = '#f6ecd6';
const ink = '#3a1f10';
const jost = (weight: number) => font('Jost', weight);
const fraunces = (weight: number, style: 'normal' | 'italic' = 'normal') =>
  font('Fraunces', weight, style);

/** The files of the design, as the UI serves them. */
export const retroFiles = {
  'images/background.svg': '/certificates/retro/background.svg',
};

/** A line under the name: a team's drivers or the car. */
const below = (kind: 'drivers' | 'car', id: string) =>
  field({
    kind,
    id,
    x: 22,
    follows: { gap: 1 },
    width: 138,
    height: 5.3,
    ...textStyle(12, ink, fraunces(300, 'italic'), { line_height: 1.25 }),
  });

export const retro: CertificateLayout = {
  page: 'portrait',
  paper: '#ffffff',
  background: { file: 'images/background.svg' },
  fonts: [],
  fields: [
    field({
      kind: 'text',
      text: '{t:slot_car_race}',
      x: 24,
      y: 24,
      width: 150,
      height: 5,
      ...textStyle(9.5, orange, jost(600), {
        align: 'left',
        line_height: 1.5,
        letter_spacing: 0.45,
        uppercase: true,
      }),
    }),
    field({
      kind: 'text',
      text: '{t:title}',
      x: 22,
      y: 31,
      width: 166,
      height: 28.2,
      ...textStyle(80, brown, jost(600), {
        min_size: 36,
        wrap_size: 56,
        align: 'left',
        line_height: 1,
        letter_spacing: -0.02,
        uppercase: true,
        shadow: { x: 1.2, y: 1.2, color: mustard },
      }),
    }),
    field({
      kind: 'text',
      text: '{event_run|dash}',
      x: 24,
      y: 63,
      width: 164,
      height: 7.4,
      ...textStyle(17, ink, fraunces(700), {
        min_size: 10.2,
        wrap_size: 11.9,
        align: 'left',
        line_height: 1.23,
      }),
    }),
    field({
      kind: 'place',
      x: 50,
      y: 126.1,
      width: 70,
      height: 27.6,
      ...textStyle(92, cream, fraunces(700), { line_height: 0.85 }),
      scale_by_digits: true,
      suffix: { scale: 1, color: cream, gap: 0 },
    }),
    field({
      kind: 'text',
      text: '{t:place}',
      x: 50,
      y: 154.7,
      width: 70,
      height: 7.1,
      ...textStyle(14, cream, jost(600), {
        line_height: 1.45,
        letter_spacing: 0.45,
        uppercase: true,
      }),
    }),
    field({
      kind: 'logo',
      x: 130,
      y: 169,
      width: 38,
      height: 18,
      fit: 'contain',
      align: 'center',
      valign: 'middle',
    }),

    field({
      kind: 'text',
      text: '{t:driven_by}',
      x: 22,
      y: 192,
      width: 138,
      height: 5.3,
      ...textStyle(10, orange, jost(600), {
        line_height: 1.5,
        letter_spacing: 0.3,
        balance_spacing: false,
        uppercase: true,
      }),
    }),
    field({
      kind: 'name',
      x: 22,
      y: 198,
      width: 138,
      height: 14.7,
      ...textStyle(38, brown, fraunces(700), { min_size: 19, wrap_size: 26.6, line_height: 1.1 }),
    }),
    below('drivers', 'crew'),
    below('car', 'car'),
    field({
      kind: 'values',
      x: 22,
      follows: { field: 'car', gap: 7 },
      width: 138,
      height: 15.1,
      ...textStyle(15, brown, jost(600), { line_height: 1.1, balance_spacing: false }),
      ...valuesStyle(jost(600), 7, orange, {
        label_letter_spacing: 0.2,
        label_uppercase: true,
        label_gap: 0.6,
        cell: box({
          fill: '#fbf5e8',
          border_color: brown,
          border_width: 0.6,
          radius: 6,
          padding_x: 4.6,
          padding_y: 2.9,
        }),
        cell_gap: 2.5,
      }),
    }),

    field({
      kind: 'location',
      x: 22,
      y: 263.5,
      width: 76,
      height: 5.2,
      ...textStyle(11, ink, fraunces(300, 'italic'), { align: 'left', line_height: 1.35 }),
    }),
    field({
      kind: 'date',
      x: 22,
      y: 268.8,
      width: 76,
      height: 5.2,
      ...textStyle(11, ink, fraunces(400), { align: 'left', line_height: 1.35 }),
    }),
    field({
      kind: 'signature',
      text: '{signature}',
      x: 102,
      y: 268.3,
      width: 58,
      height: 5.7,
      ...textStyle(8.5, ink, jost(600), {
        valign: 'top',
        line_height: 1.36,
        letter_spacing: 0.3,
        balance_spacing: false,
        uppercase: true,
      }),
      line_color: brown,
      line_width: 0.45,
    }),
  ],
};
