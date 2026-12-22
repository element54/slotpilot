// The form and size of a lane card of the TV big screen (views/blocks/
// LaneCards.svelte). A card is drawn in pixels of a draft and scaled to its
// slot, as large as it fits. The broad form is the draft of 640 × 540: the
// lap beside the last lap. A slot clearly higher than wide (one to three
// lanes side by side on a wide screen, or a screen standing up) takes the
// upright form instead, a narrower draft with the lap above the last lap,
// as high as what the cards show needs; the card's parts then spread over
// its height, so that no empty band is left below them. The cards stand
// side by side as `gridColumns` says, or in fewer columns where that makes
// them larger, as on a screen standing up (`cardGrid`).

import { gridColumns } from './layout';

/** What the cards of the lanes shown hold, the most of any card: all cards
 * get the same size, so that they line up. */
export interface CardContent {
  /** A driver's photo or a car's image on a card: in the upright form
   * they stand above the name. */
  pictures: boolean;
  /** Both on a card: in a broad card no wider than 8 : 5 they stand above
   * the name too. */
  bothPictures: boolean;
  /** The speeds below the last and the best lap. */
  speed: boolean;
  /** The tiles of the best lap and the gap. */
  tiles: boolean;
  /** The lines below the gap's value: the deviation from the mean of a
   * consistency race, penalties, pit stops, the next driver change. */
  notes: number;
  /** The bars of the tank and of the tires. */
  bars: number;
  /** The lines of their consumption. */
  uses: number;
}

export interface CardForm {
  /** The upright form. */
  upright: boolean;
  /** One pixel of the draft in CSS pixels; 0 without a slot. */
  unit: number;
  /** The parts spread over the card's height. */
  spread: boolean;
  /** The broad draft as the card's container gives it in CSS: the unit
   * need not be set. */
  standard: boolean;
}

/** The broad draft, and its height with the pictures above the name: room
 * for a tile with a line below its value and for one bar. */
const BROAD = { width: 640, height: 540, pictured: 650 };
/** What more a broad card holds takes the room of the upright one. */
/** The pictures stand above the name in a broad card up to this shape. */
const PICTURED_SHAPE = 8 / 5;

/** The upright draft's width, and the height of its parts: room for a
 * German gap of ten letters in a tile, or a lap with its metre lap. */
const UPRIGHT_WIDTH = 512;
const UPRIGHT = {
  /** Above (with room for the finish mark) and below. */
  padding: 52 + 32,
  /** Between the parts, at least. */
  gap: 24,
  /** The lane, the name on two lines and the car. */
  names: 140,
  /** Photo or car image, with its gap. */
  pictures: 116,
  /** The lap and the last lap below each other. */
  numbers: 255,
  /** A line of the speed. */
  speed: 22,
  /** A tile with its caption and value. */
  tiles: 82,
  /** A line below the gap. */
  note: 18,
  /** A bar of the tank or the tires. */
  bar: 26,
  /** A line of consumption. */
  use: 19,
};

/** How much higher than the broad draft cards holding `content` must be:
 * for more lines below the gap, more bars and lines of consumption. */
function broadExtra(content: CardContent): number {
  const lines = content.tiles ? Math.max(0, content.notes * UPRIGHT.note - UPRIGHT.speed) : 0;
  return (
    lines +
    Math.max(0, content.bars - 1) * (UPRIGHT.bar + UPRIGHT.gap) +
    content.uses * (UPRIGHT.use + UPRIGHT.gap)
  );
}

/** How high the upright draft is for cards holding `content`. */
export function uprightHeight(content: CardContent): number {
  const parts = [
    UPRIGHT.names + (content.pictures ? UPRIGHT.pictures : 0),
    UPRIGHT.numbers + (content.speed ? UPRIGHT.speed : 0),
    ...(content.tiles
      ? [UPRIGHT.tiles + Math.max(content.speed ? UPRIGHT.speed : 0, content.notes * UPRIGHT.note)]
      : []),
    ...Array<number>(content.bars).fill(UPRIGHT.bar),
    ...Array<number>(content.uses).fill(UPRIGHT.use),
  ];
  return (
    UPRIGHT.padding + parts.reduce((sum, part) => sum + part, 0) + (parts.length - 1) * UPRIGHT.gap
  );
}

/** The form of the cards in slots `width` by `height` CSS pixels: the
 * upright one where it is larger. */
export function cardForm(width: number, height: number, content: CardContent): CardForm {
  if (width <= 0 || height <= 0) return { upright: false, unit: 0, spread: false, standard: true };
  const extra = broadExtra(content);
  const broadHeight =
    (content.bothPictures && width / height <= PICTURED_SHAPE ? BROAD.pictured : BROAD.height) +
    extra;
  const broad = Math.min(width / BROAD.width, height / broadHeight);
  const upright = Math.min(width / UPRIGHT_WIDTH, height / uprightHeight(content));
  if (upright > broad) return { upright: true, unit: upright, spread: true, standard: false };
  return {
    upright: false,
    unit: broad,
    // Narrower than the draft: the room left above and below goes between
    // the parts.
    spread: broad * broadHeight < 0.98 * height,
    standard: extra === 0,
  };
}

/** How much smaller than the largest cards may be that leave fewer cells of
 * the grid empty, or stand in the usual columns. */
const NEAR = 1.05;

/** The columns of `lanes` cards in a grid `width` by `height` CSS pixels
 * with `gap` between its cells, and the form of the cards: as many columns
 * as `gridColumns` gives, or fewer where the cards are larger then, as on
 * a screen standing up. Of cards about as large, those leaving fewer cells
 * empty win, then those in more columns. */
export function cardGrid(
  lanes: number,
  width: number,
  height: number,
  gap: number,
  content: CardContent,
): { columns: number; form: CardForm } {
  const count = Math.max(1, lanes);
  const choices = [];
  for (let columns = gridColumns(lanes); columns >= 1; columns--) {
    const rows = Math.ceil(count / columns);
    const form = cardForm(
      (width - (columns - 1) * gap) / columns,
      (height - (rows - 1) * gap) / rows,
      content,
    );
    choices.push({ columns, form, empty: columns * rows - count });
  }
  const largest = Math.max(...choices.map((choice) => choice.form.unit));
  const near = choices.filter((choice) => choice.form.unit * NEAR >= largest);
  const best = near.reduce((chosen, choice) => (choice.empty < chosen.empty ? choice : chosen));
  return { columns: best.columns, form: best.form };
}
