/** The scale of model cars, kept as its denominator: 32 for 1:32, as the
 * service keeps it for cars and race profiles. */

export const MIN_SCALE = 1;
export const MAX_SCALE = 1000;

/** Offered when entering a scale; any other may be typed. */
export const COMMON_SCALES = [24, 32, 43, 64] as const;

/** Whether the service accepts `denominator` as a scale. */
export function validScale(denominator: number): boolean {
  return Number.isInteger(denominator) && denominator >= MIN_SCALE && denominator <= MAX_SCALE;
}

/** `1:32` */
export function formatScale(denominator: number): string {
  return `1:${denominator}`;
}
