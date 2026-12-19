// The kids' certificate built in, as a field design: confetti, a star with
// the place, a ribbon, a little car on a track with the place's number on
// its door (the background and a text over it), a title with a shadow,
// the event in a pill, the name in a dashed box, the logo as a turned
// sticker and the values in bubbles, each with its colours and icon.

import type { CertificateLayout, CertificatePerValue } from '../../api';
import { box, field, filledBox, font, textStyle, valuesStyle } from './fields';

const navy = '#22305a';
const red = '#ef4b4b';
const blue = '#3a8ee6';
const jost = (weight: number) => font('Jost', weight);

/** The files of the design, as the UI serves them. */
export const kidsFiles = {
  'images/background.svg': '/certificates/kids/background.svg',
  'images/flag.svg': '/certificates/kids/flag.svg',
  'images/stopwatch.svg': '/certificates/kids/stopwatch.svg',
  'images/lightning.svg': '/certificates/kids/lightning.svg',
  'images/lane.svg': '/certificates/kids/lane.svg',
};

/** The colours of a bubble: green, blue, purple and red. */
const bubbles = {
  green: { fill: '#ecf9f2', border_color: '#33b679', label_color: '#1f8a57' },
  blue: { fill: '#edf4fd', border_color: blue, label_color: '#2466b0' },
  purple: { fill: '#f4effc', border_color: '#8e5bd6', label_color: '#6a3fb0' },
  red: { fill: '#fdeeee', border_color: red, label_color: '#c03030' },
};

/** A value's bubble: its colours and its icon. */
const bubble = (colours: keyof typeof bubbles, icon: string): CertificatePerValue => ({
  ...bubbles[colours],
  weight: 1,
  icon: `images/${icon}.svg`,
});

export const kids: CertificateLayout = {
  page: 'portrait',
  paper: '#ffffff',
  background: { file: 'images/background.svg' },
  fonts: [],
  fields: [
    field({
      kind: 'text',
      text: '{t:title}',
      x: 20,
      y: 21,
      width: 170,
      height: 22.6,
      ...textStyle(64, red, jost(600), {
        min_size: 28.8,
        wrap_size: 44.8,
        line_height: 1,
        letter_spacing: 0.02,
        shadow: { x: 0.7, y: 0.7, color: navy },
      }),
    }),
    field({
      kind: 'text',
      text: '{event_run}',
      x: 24,
      y: 50,
      width: 162,
      height: 10.1,
      ...textStyle(12.5, navy, jost(600), {
        min_size: 7.5,
        wrap_size: 8.75,
        valign: 'top',
        line_height: 1.2,
        box: box({
          fill: '#eef5ff',
          border_color: blue,
          border_width: 0.5,
          radius: 10,
          padding_x: 6.5,
          padding_y: 2.1,
        }),
      }),
    }),
    field({
      kind: 'place',
      x: 70,
      y: 90.7,
      width: 72,
      height: 22.6,
      ...textStyle(64, navy, jost(600), { line_height: 1 }),
      scale_by_digits: true,
      suffix: { scale: 1, color: navy, gap: 0 },
    }),
    field({
      kind: 'text',
      text: '{t:place}',
      x: 82,
      y: 125,
      width: 46,
      height: 12,
      ...textStyle(17.5, '#ffffff', jost(600), {
        line_height: 1.2,
        letter_spacing: 0.22,
        uppercase: true,
      }),
    }),
    field({
      kind: 'text',
      text: '{place|number}',
      x: 102.8,
      y: 147.2,
      width: 4.4,
      height: 4.6,
      ...textStyle(13.04, navy, jost(600), { min_size: 9.07, line_height: 1 }),
    }),
    field({
      kind: 'logo',
      x: 148,
      y: 72,
      width: 40,
      height: 24,
      rotate: 5,
      fit: 'contain',
      align: 'center',
      valign: 'middle',
      box: box({
        fill: '#ffffff',
        border_color: blue,
        border_width: 0.6,
        radius: 4,
        padding_x: 3.1,
        padding_y: 3.1,
      }),
    }),

    field({
      kind: 'text',
      text: '{t:cheer}',
      x: 18,
      y: 166,
      width: 174,
      height: 7.7,
      ...textStyle(15, red, jost(600), { line_height: 1.45 }),
    }),
    filledBox({ x: 24, y: 176.7, width: 162, height: 28 }, '#fff8ec', {
      border_color: '#f7931e',
      border_width: 0.8,
      border_style: 'dashed',
      radius: 7,
    }),
    field({
      kind: 'name',
      x: 30.8,
      y: 179.2,
      width: 148.4,
      height: 12.6,
      ...textStyle(34, navy, jost(600), { min_size: 17, wrap_size: 23.8, line_height: 1.05 }),
    }),
    field({
      kind: 'text',
      text: '{drivers}\n{car}',
      x: 30.8,
      follows: { gap: 1 },
      width: 148.4,
      height: 10.1,
      ...textStyle(11, '#4a5680', jost(400), { valign: 'top', line_height: 1.3 }),
    }),
    field({
      kind: 'values',
      x: 18,
      y: 210.7,
      width: 174,
      height: 26,
      ...textStyle(16, navy, jost(600), { line_height: 1.1 }),
      ...valuesStyle(jost(600), 8.5, navy, {
        label_gap: 0.6,
        cell: box({
          border_color: navy,
          border_width: 0.6,
          radius: 6,
          padding_x: 1.6,
          padding_y: 3.4,
        }),
        cell_gap: 4,
        icon_size: 8,
        per_value: {
          laps: bubble('green', 'flag'),
          time: bubble('blue', 'stopwatch'),
          best: bubble('purple', 'lightning'),
          lane: bubble('red', 'lane'),
          heats: bubble('green', 'flag'),
          points: bubble('blue', 'lane'),
          wins: bubble('purple', 'lane'),
          rounds: bubble('green', 'lane'),
          pole: bubble('blue', 'lane'),
          fastest: bubble('purple', 'lightning'),
        },
      }),
    }),

    field({
      kind: 'location',
      x: 24,
      y: 258.1,
      width: 90,
      height: 5.4,
      ...textStyle(11, navy, jost(600), { align: 'left', line_height: 1.4 }),
    }),
    field({
      kind: 'date',
      x: 24,
      y: 263.6,
      width: 90,
      height: 5.4,
      ...textStyle(11, navy, jost(400), { align: 'left', line_height: 1.4 }),
    }),
    field({
      kind: 'signature',
      text: '{signature}',
      x: 126,
      y: 262.5,
      width: 60,
      height: 6.5,
      ...textStyle(9.5, navy, jost(600), { valign: 'top', line_height: 1.32 }),
      line_color: navy,
      line_width: 0.5,
    }),
  ],
};
