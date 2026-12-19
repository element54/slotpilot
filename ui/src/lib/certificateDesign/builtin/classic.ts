// The classic certificate built in, as a field design: a gold double frame
// with a guilloche band and corner ornaments (the background), a laurel
// round the place, a seal, and a column of centred lines that move up
// where the certificate lacks one (the kicker, the run, a team's drivers,
// the car, the values).

import type { CertificateLayout } from '../../api';
import { field, font, textStyle, valuesStyle } from './fields';

const ink = '#1f2a3a';
const gold = '#a8802f';
const goldLight = '#d9c18a';
const mute = '#4b5566';
const serif = font('Noto Serif Display');

/** The column of the title and the values, 30 mm from either edge. */
const column = { x: 30, width: 150 };
/** The column of the other centred lines: the same middle, a little
 * wider, which centres their text to the same fraction of a pixel. */
const line = { x: 29.8, width: 150.4 };

/** The files of the design, as the UI serves them. */
export const classicFiles = {
  'images/frame.svg': '/certificates/classic/frame.svg',
  'images/rule.svg': '/certificates/classic/rule.svg',
  'images/wreath.svg': '/certificates/classic/wreath.svg',
  'images/seal.svg': '/certificates/classic/seal.svg',
};

export const classic: CertificateLayout = {
  page: 'portrait',
  paper: '#fdfbf5',
  background: { file: 'images/frame.svg' },
  fonts: [],
  fields: [
    field({
      kind: 'logo',
      x: 70,
      y: 22,
      width: 70,
      height: 11,
      fit: 'contain',
      align: 'center',
      valign: 'middle',
    }),
    field({
      kind: 'text',
      text: '{signature}',
      ...line,
      y: 34,
      height: 4.8,
      ...textStyle(9.5, gold, serif, {
        min_size: 4.28,
        wrap_size: 6.65,
        line_height: 1.43,
        letter_spacing: 0.55,
        uppercase: true,
      }),
    }),
    field({
      kind: 'text',
      text: '{t:title}',
      ...column,
      follows: { gap: 4 },
      height: 22.6,
      ...textStyle(64, ink, font('Noto Serif Display', 300), {
        min_size: 28.8,
        wrap_size: 44.8,
        valign: 'top',
        line_height: 1,
        letter_spacing: 0.08,
        uppercase: true,
      }),
    }),
    field({
      kind: 'image',
      file: 'images/rule.svg',
      x: 70,
      follows: { gap: 3 },
      width: 70,
      height: 6,
      fit: 'contain',
      align: 'center',
      valign: 'middle',
    }),
    field({
      kind: 'event',
      ...line,
      follows: { gap: 4.1 },
      height: 8.2,
      ...textStyle(17, ink, font('Noto Serif Display', 400, 'italic'), {
        min_size: 7.65,
        wrap_size: 11.9,
        line_height: 1.37,
      }),
    }),
    field({
      kind: 'run',
      id: 'run',
      ...line,
      follows: { gap: 1.4 },
      height: 5,
      ...textStyle(10.5, mute, serif, {
        min_size: 4.73,
        wrap_size: 7.35,
        line_height: 1.36,
        letter_spacing: 0.2,
        balance_spacing: false,
        uppercase: true,
      }),
    }),
    field({
      kind: 'image',
      id: 'wreath',
      file: 'images/wreath.svg',
      x: 73,
      follows: { gap: 7 },
      width: 64,
      height: 52,
      fit: 'contain',
      align: 'center',
      valign: 'middle',
    }),
    field({
      kind: 'place',
      ...line,
      follows: { field: 'run', gap: 21.4 },
      height: 17.1,
      ...textStyle(54, ink, font('Noto Serif Display', 600), { line_height: 0.9 }),
      scale_by_digits: true,
      suffix: { scale: 1, color: ink, gap: 0 },
    }),
    field({
      kind: 'text',
      text: '{t:place}',
      ...line,
      follows: { field: 'run', gap: 39.4 },
      height: 5.3,
      ...textStyle(11, gold, serif, { line_height: 1.37, letter_spacing: 0.4, uppercase: true }),
    }),
    field({
      kind: 'text',
      text: '{t:awarded_to}',
      ...line,
      follows: { field: 'wreath', gap: 5 },
      height: 5.3,
      ...textStyle(11.5, mute, font('Noto Serif Display', 400, 'italic'), { line_height: 1.31 }),
    }),
    field({
      kind: 'name',
      ...column,
      follows: { gap: 1 },
      height: 19,
      ...textStyle(54, ink, font('Tangerine', 700), {
        min_size: 27,
        wrap_size: 37.8,
        valign: 'top',
        line_height: 1,
      }),
    }),
    field({
      kind: 'drivers',
      ...line,
      follows: { gap: 0.5 },
      height: 5.8,
      ...textStyle(12, ink, font('Noto Serif Display', 400, 'italic'), { line_height: 1.38 }),
    }),
    field({
      kind: 'car',
      ...line,
      follows: { gap: 1 },
      height: 5.3,
      ...textStyle(11, mute, serif, {
        line_height: 1.37,
        letter_spacing: 0.08,
        balance_spacing: false,
      }),
    }),
    field({
      kind: 'values',
      ...column,
      follows: { gap: 6 },
      height: 19.7,
      ...textStyle(17, ink, font('Noto Serif Display', 700), {
        line_height: 1.37,
        balance_spacing: false,
      }),
      ...valuesStyle(serif, 8.5, gold, {
        label_letter_spacing: 0.22,
        label_uppercase: true,
        label_gap: 1,
        rule_color: goldLight,
        rule_width: 0.3,
        divider_width: 0.2,
        padding: 3,
      }),
    }),
    field({
      kind: 'text',
      text: '{location_date}',
      ...line,
      follows: { gap: 5 },
      height: 5.3,
      ...textStyle(11.5, ink, serif, { line_height: 1.31 }),
    }),
    field({
      kind: 'image',
      file: 'images/seal.svg',
      x: 92,
      y: 233,
      width: 26,
      height: 26,
      fit: 'contain',
      align: 'center',
      valign: 'middle',
    }),
    field({
      kind: 'signature',
      text: '{signature}',
      x: 30,
      y: 252.5,
      width: 52,
      height: 6.5,
      ...textStyle(10, ink, serif, {
        line_height: 1.35,
        letter_spacing: 0.25,
        balance_spacing: false,
        uppercase: true,
      }),
      line_color: ink,
      line_width: 0.3,
    }),
    field({
      kind: 'signature',
      text: '{t:date}',
      x: 128,
      y: 252.5,
      width: 52,
      height: 6.5,
      ...textStyle(10, ink, serif, {
        line_height: 1.35,
        letter_spacing: 0.25,
        balance_spacing: false,
        uppercase: true,
      }),
      line_color: ink,
      line_width: 0.3,
    }),
  ],
};
