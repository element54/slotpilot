/** The scale of model cars, kept as its denominator: 32 for 1:32, as the
 * service keeps it for cars and race profiles. */

import type { MessageKey, Params } from './i18n';

export const MIN_SCALE = 1;
export const MAX_SCALE = 1000;

/** Offered when entering a scale; any other may be typed. */
export const COMMON_SCALES = [24, 32, 43, 64] as const;

/** Whether the service accepts `denominator` as a scale. */
export function validScale(denominator: number): boolean {
  return Number.isInteger(denominator) && denominator >= MIN_SCALE && denominator <= MAX_SCALE;
}

/** What is wrong with the scale of a form (`null`: none given, which is
 * fine; `NaN`: text that is no number), as a text in the UI language;
 * `null` when nothing is. The same for a car and a race profile. */
export function scaleProblem(scale: number | null): { key: MessageKey; params: Params } | null {
  if (scale === null || validScale(scale)) return null;
  return { key: 'scale.invalid', params: { max: MAX_SCALE } };
}

/** `1:32` */
export function formatScale(denominator: number): string {
  return `1:${denominator}`;
}

/** The scales a scale field offers: the common ones and those of the cars
 * given (`null`: a car without one; invalid ones left out), each once,
 * smallest denominator first. */
export function offeredScales(carScales: readonly (number | null)[] = []): number[] {
  const all = new Set<number>(COMMON_SCALES);
  for (const scale of carScales) if (scale !== null && validScale(scale)) all.add(scale);
  return [...all].sort((a, b) => a - b);
}

/** The denominator typed in a scale field: `32` or `1:32` (spaces
 * allowed); `null` for nothing typed, `NaN` for text that is no number.
 * Whether the number is a valid scale is left to `scaleProblem`. */
export function scaleFromText(text: string): number | null {
  const trimmed = text.trim();
  if (trimmed === '') return null;
  const denominator = trimmed.replace(/^1\s*:\s*/, '');
  if (!/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(denominator)) return Number.NaN;
  return Number(denominator);
}
