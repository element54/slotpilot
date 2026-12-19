// The motorsport certificate built in, as a field design: a checkered band
// fading in, speed stripes (the background), a slanted tag, a huge italic
// place, the driver's photo and the car's image cut slanted, the name
// beside an orange bar and the values in slanted tiles, the best lap
// marked. The lines of the name follow each other, and so do the bar's
// pieces beside them and the tiles below them.

import type { CertificateLayout } from '../../api';
import { box, field, filledBox, font, textStyle, valuesStyle } from './fields';

const navy = '#17202e';
const orange = '#f39c12';
const grey = '#5b6474';
const condensed = font('Roboto Condensed');
const condensedBold = font('Roboto Condensed', 700, 'italic');

/** The files of the design, as the UI serves them. */
export const motorsportFiles = {
  'images/background.svg': '/certificates/motorsport/background.svg',
};

/** A piece of the bar left of the name's lines, beside the field `line`
 * (`height` mm, `gap` mm below the one before): it ends where that ends,
 * so it moves up with it where a line is missing. */
const bar = (line: string, height: number) =>
  filledBox({ x: 12, follows: { field: line, gap: -height }, width: 2.2, height }, orange);

/** A tile of a value that stands out: the best and the fastest lap. */
const marked = { fill: '#fff4e0', border_color: orange };

export const motorsport: CertificateLayout = {
  page: 'portrait',
  paper: '#ffffff',
  background: { file: 'images/background.svg' },
  fonts: [],
  fields: [
    field({
      kind: 'text',
      text: '{t:result}',
      x: 13,
      y: 40,
      width: 120,
      height: 6.4,
      ...textStyle(10, '#ffffff', font('Roboto Condensed', 700, 'italic'), {
        align: 'left',
        valign: 'top',
        line_height: 1.13,
        letter_spacing: 0.25,
        uppercase: true,
        box: box({ fill: navy, skew: 14, padding_x: 3.5, padding_y: 1.2 }),
      }),
    }),
    field({
      kind: 'text',
      text: '{t:title}',
      x: 12,
      y: 49.4,
      width: 186,
      height: 25.5,
      ...textStyle(76, navy, condensedBold, {
        min_size: 34.2,
        wrap_size: 53.2,
        align: 'left',
        line_height: 0.95,
        letter_spacing: -0.01,
        uppercase: true,
      }),
    }),
    field({
      kind: 'text',
      text: '{event_run|slash}',
      x: 12,
      y: 76.8,
      width: 186,
      height: 6.4,
      ...textStyle(15, navy, font('Roboto Condensed', 500), {
        min_size: 6.75,
        wrap_size: 10.5,
        align: 'left',
        line_height: 1.17,
        letter_spacing: 0.06,
        uppercase: true,
      }),
    }),
    field({
      kind: 'text',
      text: '{t:placing}',
      x: 12,
      y: 101.6,
      width: 76,
      height: 3.5,
      ...textStyle(10, grey, font('Roboto Condensed', 500, 'italic'), {
        align: 'left',
        line_height: 1,
        letter_spacing: 0.2,
        uppercase: true,
      }),
    }),
    field({
      kind: 'text',
      text: '{t:place}',
      x: 12,
      y: 106.6,
      width: 76,
      height: 8.5,
      ...textStyle(24, navy, condensedBold, { align: 'left', line_height: 1, uppercase: true }),
    }),
    field({
      kind: 'place',
      x: 12,
      y: 123.1,
      width: 76,
      height: 33.9,
      ...textStyle(130, orange, font('Roboto', 900, 'italic'), {
        align: 'left',
        valign: 'bottom',
        line_height: 0.74,
        letter_spacing: -0.04,
      }),
      scale_by_digits: true,
      suffix: { scale: 1, color: orange, gap: 0 },
    }),
    field({
      kind: 'driver_photo',
      x: 92.1,
      y: 111,
      width: 32.9,
      height: 46,
      fit: 'cover',
      align: 'center',
      valign: 'middle',
      box: box({ border_color: navy, border_width: 0.45, skew: 5.1 }),
    }),
    field({
      kind: 'car_image',
      x: 131.2,
      y: 111,
      width: 64.6,
      height: 46,
      fit: 'cover',
      align: 'center',
      valign: 'middle',
      box: box({ border_color: navy, border_width: 0.6, skew: 5.5 }),
    }),

    field({
      kind: 'name',
      id: 'name',
      x: 19.1,
      y: 172,
      width: 178.9,
      height: 14.1,
      ...textStyle(40, navy, condensedBold, {
        min_size: 20,
        wrap_size: 28,
        align: 'left',
        line_height: 1,
        uppercase: true,
      }),
    }),
    field({
      kind: 'drivers',
      id: 'crew',
      x: 19.1,
      follows: { field: 'name', gap: 2 },
      width: 178.9,
      height: 5,
      ...textStyle(12.5, navy, font('Roboto', 500), { align: 'left', line_height: 1.14 }),
    }),
    field({
      kind: 'car',
      id: 'car',
      x: 19.1,
      follows: { field: 'crew', gap: 2 },
      width: 178.9,
      height: 4.8,
      ...textStyle(11.5, grey, font('Roboto'), {
        align: 'left',
        line_height: 1.17,
        letter_spacing: 0.04,
      }),
    }),
    bar('name', 14.1),
    bar('crew', 7),
    bar('car', 6.8),
    field({
      kind: 'values',
      x: 14,
      follows: { field: 'car', gap: 9 },
      width: 182,
      height: 19.3,
      ...textStyle(17, navy, font('JetBrains Mono', 500), { align: 'left', line_height: 1.32 }),
      ...valuesStyle(condensed, 8.5, grey, {
        label_letter_spacing: 0.18,
        label_uppercase: true,
        label_gap: 1,
        label_above: true,
        cell: box({
          border_color: navy,
          border_width: 0.45,
          skew: 12,
          padding_x: 6,
          padding_y: 3.2,
        }),
        cell_gap: 3,
        per_value: {
          laps: { weight: 1 },
          time: { weight: 1.4 },
          best: { weight: 1.2, ...marked },
          lane: { weight: 0.8 },
          heats: { weight: 0.8 },
          points: { weight: 1.2 },
          wins: { weight: 0.8 },
          rounds: { weight: 0.8 },
          pole: { weight: 1.2 },
          fastest: { weight: 1.2, ...marked },
        },
      }),
    }),

    field({
      kind: 'text',
      text: '{t:where_when}',
      x: 12,
      y: 243.5,
      width: 110,
      height: 4.3,
      ...textStyle(8.5, grey, condensed, {
        align: 'left',
        line_height: 1.45,
        letter_spacing: 0.18,
        uppercase: true,
      }),
    }),
    field({
      kind: 'text',
      text: '{location_date|dot}',
      x: 12,
      y: 247.9,
      width: 110,
      height: 6.1,
      ...textStyle(12, navy, condensed, { align: 'left', line_height: 1.45 }),
    }),
    field({
      kind: 'signature',
      text: '{signature}',
      x: 133,
      y: 248.4,
      width: 65,
      height: 5.6,
      ...textStyle(9, grey, condensed, {
        align: 'left',
        valign: 'top',
        line_height: 1.17,
        letter_spacing: 0.2,
        uppercase: true,
      }),
      line_color: navy,
      line_width: 0.35,
    }),
    field({
      kind: 'logo',
      x: 148,
      y: 261,
      width: 50,
      height: 14,
      fit: 'contain',
      align: 'right',
      valign: 'middle',
    }),
  ],
};
