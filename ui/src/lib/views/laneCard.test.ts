import { describe, expect, it } from 'vitest';
import { gridColumns } from './layout';
import { cardForm, cardGrid, uprightHeight, type CardContent } from './laneCard';

/** A race without tank and tires, as on a club evening. */
const plain: CardContent = {
  pictures: false,
  bothPictures: false,
  speed: true,
  tiles: true,
  notes: 0,
  bars: 0,
  uses: 0,
};
/** With tank and tires, a penalty and a pit stop on one card. */
const full: CardContent = { ...plain, notes: 2, bars: 2 };

/** The slot of a card on a Full HD screen with three lanes side by side,
 * with four in two rows, and with two side by side. */
const THREE = { width: 589, height: 813 };
const FOUR = { width: 900, height: 390 };
const TWO = { width: 900, height: 813 };

const broadUnit = (width: number, height: number) => Math.min(width / 640, height / 540);

describe('uprightHeight', () => {
  it('grows with what the cards show', () => {
    const base = uprightHeight(plain);
    expect(uprightHeight({ ...plain, bars: 1 })).toBeGreaterThan(base);
    expect(uprightHeight({ ...plain, bars: 2 })).toBeGreaterThan(
      uprightHeight({ ...plain, bars: 1 }),
    );
    expect(uprightHeight({ ...plain, uses: 1 })).toBeGreaterThan(base);
    expect(uprightHeight({ ...plain, pictures: true })).toBeGreaterThan(base);
    expect(uprightHeight({ ...plain, speed: false })).toBeLessThan(base);
    expect(uprightHeight({ ...plain, tiles: false })).toBeLessThan(base);
  });

  it('gives lines below the gap room once they outgrow the speed beside them', () => {
    expect(uprightHeight({ ...plain, notes: 1 })).toBe(uprightHeight(plain));
    expect(uprightHeight({ ...plain, notes: 3 })).toBeGreaterThan(uprightHeight(plain));
    expect(uprightHeight({ ...plain, speed: false, notes: 1 })).toBeGreaterThan(
      uprightHeight({ ...plain, speed: false }),
    );
  });
});

describe('cardForm', () => {
  it('stands three lanes on a wide screen upright, larger than before', () => {
    for (const content of [plain, full, { ...full, uses: 2 }]) {
      const form = cardForm(THREE.width, THREE.height, content);
      expect(form.upright).toBe(true);
      expect(form.spread).toBe(true);
      expect(form.unit).toBeGreaterThan(broadUnit(THREE.width, THREE.height));
      // It fits.
      expect(form.unit * uprightHeight(content)).toBeLessThanOrEqual(THREE.height + 1e-9);
    }
    // Without tank and tires a quarter larger.
    expect(cardForm(THREE.width, THREE.height, plain).unit).toBeGreaterThan(
      1.2 * broadUnit(THREE.width, THREE.height),
    );
  });

  it('keeps the broad cards of four lanes in two rows as they were', () => {
    for (const content of [plain, full]) {
      expect(cardForm(FOUR.width, FOUR.height, { ...content, notes: 1, bars: 1 })).toEqual({
        upright: false,
        unit: broadUnit(FOUR.width, FOUR.height),
        spread: false,
        standard: true,
      });
    }
  });

  it('makes broad cards that hold more higher, so that nothing is cut', () => {
    for (const more of [{ bars: 2 }, { uses: 1 }, { notes: 2 }]) {
      const form = cardForm(FOUR.width, FOUR.height, { ...plain, bars: 1, ...more });
      expect(form.upright).toBe(false);
      expect(form.standard).toBe(false);
      expect(form.unit).toBeLessThan(broadUnit(FOUR.width, FOUR.height));
    }
  });

  it('spreads a broad card over a slot higher than it', () => {
    const form = cardForm(TWO.width, TWO.height, plain);
    expect(form.upright).toBe(false);
    expect(form.unit).toBe(TWO.width / 640);
    expect(form.spread).toBe(true);
  });

  it('gives both pictures a line of their own in a broad card up to 8 : 5', () => {
    const pictured = { ...plain, pictures: true, bothPictures: true };
    expect(cardForm(1000, 625, pictured).unit).toBe(Math.min(1000 / 640, 625 / 650));
    expect(cardForm(1000, 600, pictured).unit).toBe(Math.min(1000 / 640, 600 / 540));
  });

  it('always fits the card into its slot', () => {
    for (const content of [plain, full, { ...full, pictures: true, bothPictures: true, uses: 2 }])
      for (let width = 100; width <= 2000; width += 50)
        for (let height = 100; height <= 2000; height += 50) {
          const { upright, unit } = cardForm(width, height, content);
          expect(unit).toBeGreaterThan(0);
          expect(unit * (upright ? 512 : 640)).toBeLessThanOrEqual(width + 1e-9);
          if (upright) expect(unit * uprightHeight(content)).toBeLessThanOrEqual(height + 1e-9);
          else expect(unit * 540).toBeLessThanOrEqual(height + 1e-9);
        }
  });

  it('stands narrow cards in portrait upright', () => {
    // Eight lanes in four columns on a screen standing up.
    const form = cardForm(240, 880, full);
    expect(form.upright).toBe(true);
    expect(form.unit).toBe(240 / 512);
  });

  it('has no size without a slot', () => {
    expect(cardForm(0, 0, plain).unit).toBe(0);
  });
});

describe('cardGrid', () => {
  /** The cards' room on a Full HD screen, and standing up. */
  const WIDE = { width: 1824, height: 813, gap: 32 };
  const TALL = { width: 1032, height: 1764, gap: 32 };
  const grid = (lanes: number, room: typeof WIDE, content = full) =>
    cardGrid(lanes, room.width, room.height, room.gap, content);

  it('keeps the usual columns on a wide screen', () => {
    for (const lanes of [1, 2, 3, 4, 5, 6, 7, 8, 12, 16])
      expect(grid(lanes, WIDE).columns).toBe(gridColumns(lanes));
    expect(grid(3, WIDE).form.upright).toBe(true);
    expect(grid(4, WIDE).form.upright).toBe(false);
  });

  it('stacks the cards on a screen standing up', () => {
    expect(grid(2, TALL).columns).toBe(1);
    expect(grid(3, TALL).columns).toBe(1);
    expect(grid(8, TALL).columns).toBe(2);
    expect(grid(3, TALL).form.unit).toBeGreaterThan(
      cardForm((TALL.width - 2 * TALL.gap) / 3, TALL.height, full).unit,
    );
  });

  it('takes the usual columns before the room is known', () => {
    expect(cardGrid(3, 0, 0, 0, plain)).toEqual({
      columns: 3,
      form: { upright: false, unit: 0, spread: false, standard: true },
    });
  });
});
