// Moving from one race view to the next: arrow keys on a display, a swipe
// on a phone. The views follow one another in a circle, those of the
// directory's `rotationOf` (all but the chaos button and the bracket).

import { rotationOf, type ViewId } from './directory';

/** A step through the designs: forward or back. */
export type Step = 1 | -1;

/** The shortest horizontal move, in pixels, that counts as a swipe. */
const SWIPE_MIN_PX = 60;

/** The design `step` away from `design`, round in a circle; a design
 * outside the circle (the chaos button, the bracket) stays. */
export function stepDesign(design: ViewId, step: Step): ViewId {
  const rotation = rotationOf();
  const index = rotation.indexOf(design);
  if (index < 0) return design;
  return rotation[(index + step + rotation.length) % rotation.length];
}

/** The step of an arrow key: right forward, left back. */
export function arrowStep(key: string): Step | null {
  if (key === 'ArrowRight') return 1;
  if (key === 'ArrowLeft') return -1;
  return null;
}

/** The step of a touch that moved by `dx`, `dy` pixels: a swipe to the left
 * goes forward, as when turning a page; short or mostly vertical moves
 * (scrolling) are none. */
export function swipeStep(dx: number, dy: number): Step | null {
  if (Math.abs(dx) < SWIPE_MIN_PX || Math.abs(dx) < 2 * Math.abs(dy)) return null;
  return dx < 0 ? 1 : -1;
}

/** Where a swipe must not switch the design: on what moves by a swipe
 * itself (the replay slider, a choice), in the replay bar, on race control's
 * buttons or in a dialog. */
const KEEPS_SWIPES =
  'input, select, textarea, dialog, .replay-overlay, .commands-overlay, .view-commands';

/** Whether a touch that began on `target` may switch the design. */
export function swipesFrom(target: { closest(selectors: string): unknown } | null): boolean {
  return target === null || target.closest(KEEPS_SWIPES) === null;
}
