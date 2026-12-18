// The contrast of a theme's colours, as the Web Content Accessibility
// Guidelines measure it: the theme editor (ThemeEditor.svelte) warns where
// text, the accent's text or links stand on their background with less
// than 4.5 : 1, the least the guidelines ask of normal text. A warning
// keeps nothing from being saved.

import { hexColor } from './form/described';
import { baseValue, designValue } from './designValues';
import type { ColorScheme } from './theme';

/** The least contrast of normal text on its background. */
export const MIN_CONTRAST = 4.5;

/** A colour that stands on another. */
export interface ContrastPair {
  foreground: string;
  background: string;
}

/** The pairs the editor checks: text on the page's background and on
 * surfaces, the accent's text on the accent, links on both backgrounds. */
export const CONTRAST_PAIRS: readonly ContrastPair[] = [
  { foreground: 'fg', background: 'bg' },
  { foreground: 'fg', background: 'surface' },
  { foreground: 'accent-fg', background: 'accent' },
  { foreground: 'link', background: 'bg' },
  { foreground: 'link', background: 'surface' },
];

/** A pair with too little contrast. */
export interface ContrastWarning extends ContrastPair {
  ratio: number;
}

type Rgb = [number, number, number];

/** A hex colour as its channels (0 to 255) and its opacity (0 to 1). */
function channels(hex: string): { rgb: Rgb; opacity: number } | null {
  const color = hexColor(hex);
  if (color === null) return null;
  const digits = color.rgb.slice(1);
  const rgb = [0, 2, 4].map((at) => parseInt(digits.slice(at, at + 2), 16)) as Rgb;
  return { rgb, opacity: color.opacity };
}

/** `top` laid over the opaque `below` with its opacity. */
function over(top: { rgb: Rgb; opacity: number }, below: Rgb): Rgb {
  return top.rgb.map(
    (channel, index) => channel * top.opacity + below[index] * (1 - top.opacity),
  ) as Rgb;
}

function luminanceOf(rgb: Rgb): number {
  const [r, g, b] = rgb.map((channel) => {
    const value = channel / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

const ratioOf = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);

/** The relative luminance of an opaque hex colour (0 black to 1 white);
 * `null` for anything else. */
export function relativeLuminance(hex: string): number | null {
  const color = channels(hex);
  return color === null ? null : luminanceOf(color.rgb);
}

/** The contrast of `foreground` on `background` (1 to 21), a see-through
 * foreground laid over the background, a see-through background over
 * white; `null` where either is no hex colour. */
export function contrastRatio(foreground: string, background: string): number | null {
  const front = channels(foreground);
  const back = channels(background);
  if (front === null || back === null) return null;
  const ground = over(back, [255, 255, 255]);
  return ratioOf(luminanceOf(over(front, ground)), luminanceOf(ground));
}

/** The colour `name` as it shows in `scheme`: the theme's where it is a
 * hex colour (not one being typed), else the base. */
function shownColor(name: string, values: Record<string, string>, scheme: ColorScheme) {
  const own = values[name];
  if (own !== undefined && hexColor(own) !== null) return own;
  const value = designValue(name);
  if (value === undefined) return null;
  return baseValue(value, 'interface', scheme) ?? baseValue(value, 'display', scheme);
}

/** The pairs of `CONTRAST_PAIRS` below `MIN_CONTRAST` for a theme's
 * colours in `scheme` (`values`, by design value; the base for what it
 * leaves out). A see-through background shows the page's background
 * behind it, and that one the scheme's white or black. */
export function contrastWarnings(
  values: Record<string, string>,
  scheme: ColorScheme,
): ContrastWarning[] {
  const page: Rgb = scheme === 'light' ? [255, 255, 255] : [0, 0, 0];
  const opaque = (name: string): Rgb | null => {
    const color = channels(shownColor(name, values, scheme) ?? '');
    if (color === null) return null;
    if (name === 'bg') return over(color, page);
    const bg = opaque('bg');
    return bg === null ? null : over(color, bg);
  };
  const warnings: ContrastWarning[] = [];
  for (const pair of CONTRAST_PAIRS) {
    const ground = opaque(pair.background);
    const front = channels(shownColor(pair.foreground, values, scheme) ?? '');
    if (ground === null || front === null) continue;
    const ratio = ratioOf(luminanceOf(over(front, ground)), luminanceOf(ground));
    if (ratio < MIN_CONTRAST) warnings.push({ ...pair, ratio });
  }
  return warnings;
}
