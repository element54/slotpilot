import { describe, expect, it } from 'vitest';
import { arrowStep, stepDesign, swipeStep, swipesFrom } from './switch';

describe('stepDesign', () => {
  it('goes to the next and the previous design', () => {
    expect(stepDesign('slotpilot-tv', 1)).toBe('slotpilot-tower');
    expect(stepDesign('slotpilot-cockpit', -1)).toBe('slotpilot-tower');
  });

  it('goes round in a circle', () => {
    expect(stepDesign('slotpilot-cockpit', 1)).toBe('slotpilot-columns');
    expect(stepDesign('slotpilot-columns', 1)).toBe('slotpilot-phone');
    expect(stepDesign('slotpilot-sport', 1)).toBe('slotpilot-chrono');
    expect(stepDesign('slotpilot-vintage', 1)).toBe('slotpilot-boards');
    expect(stepDesign('slotpilot-boards', 1)).toBe('slotpilot-tv');
    expect(stepDesign('slotpilot-tv', -1)).toBe('slotpilot-boards');
  });

  it('leaves the bracket out of the circle and never leaves it', () => {
    expect(stepDesign('slotpilot-boards', 1)).not.toBe('slotpilot-bracket');
    expect(stepDesign('slotpilot-bracket', 1)).toBe('slotpilot-bracket');
  });

  it('leaves the chaos button out of the circle and never leaves it', () => {
    expect(stepDesign('slotpilot-boards', 1)).not.toBe('slotpilot-chaos');
    expect(stepDesign('slotpilot-chaos', 1)).toBe('slotpilot-chaos');
    expect(stepDesign('slotpilot-chaos', -1)).toBe('slotpilot-chaos');
  });
});

describe('arrowStep', () => {
  it('steps forward with the right arrow and back with the left one', () => {
    expect(arrowStep('ArrowRight')).toBe(1);
    expect(arrowStep('ArrowLeft')).toBe(-1);
  });

  it('ignores other keys', () => {
    expect(arrowStep('ArrowUp')).toBeNull();
    expect(arrowStep('a')).toBeNull();
  });
});

describe('swipeStep', () => {
  it('steps forward on a swipe to the left and back on one to the right', () => {
    expect(swipeStep(-120, 10)).toBe(1);
    expect(swipeStep(120, -10)).toBe(-1);
  });

  it('ignores short moves', () => {
    expect(swipeStep(-30, 0)).toBeNull();
  });

  it('ignores mostly vertical moves, such as scrolling', () => {
    expect(swipeStep(-120, 100)).toBeNull();
  });
});

describe('swipesFrom', () => {
  /** An element that sits inside those `selector`s match. */
  const inside = (...matching: string[]) => ({
    closest: (selector: string) =>
      selector.split(',').some((each) => matching.includes(each.trim())) ? {} : null,
  });

  it('lets a swipe begun on the view switch the design', () => {
    expect(swipesFrom(inside('div'))).toBe(true);
    expect(swipesFrom(null)).toBe(true);
  });

  it('leaves a swipe on a slider, a choice or the replay bar to them', () => {
    expect(swipesFrom(inside('input'))).toBe(false);
    expect(swipesFrom(inside('select'))).toBe(false);
    expect(swipesFrom(inside('textarea'))).toBe(false);
    expect(swipesFrom(inside('.replay-overlay'))).toBe(false);
  });

  it("leaves a swipe over race control's buttons or a dialog to them", () => {
    expect(swipesFrom(inside('dialog'))).toBe(false);
    expect(swipesFrom(inside('.commands-overlay'))).toBe(false);
    expect(swipesFrom(inside('.view-commands'))).toBe(false);
  });
});
