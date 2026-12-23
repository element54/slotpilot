// The layouts of the race views built into SlotPilot. Such a layout carries
// an internal mark of how it is drawn, which never goes into a package: as
// a grid like any layout, or as the stack of the view's old parts, the
// children of one root with the view's old styles, so that the page has
// the same elements and styles as before and the view looks the same to
// the pixel. Copied as a layout of one's own, only the layout goes; the
// copy is drawn as a grid. See docs/development/views.md, "The layout
// format in the UI".

import type { BuiltinViewName } from '../views/viewIds';
import type { LayoutFile } from './format';

/** How a layout built in is drawn: as a grid, or as a stack of its blocks
 * in the view's old root. */
export type Arrangement = 'stack' | 'grid';

export interface BuiltinLayout {
  readonly layout: LayoutFile;
  readonly arrangement: Arrangement;
  /** For a stack, the root its blocks are the children of: the view's old
   * root element, with its styles. */
  readonly root?: string;
}

/** The layout a copy of `builtin` as a layout of one's own starts with: its
 * layout alone, as a copy of its own. */
export function layoutToCopy(builtin: BuiltinLayout): LayoutFile {
  return { variants: structuredClone(builtin.layout.variants) };
}

/** The TV big screen: its head, the lane cards and its foot, drawn as the
 * stack of its three parts in its old root, `.tv` (its styles are in
 * views/layoutRoots.css). Copied, it is a grid of the view's measures in
 * design pixels: the head and the foot in rows of their own height, the
 * cards in the rows between. */
const TV_LAYOUT: BuiltinLayout = {
  layout: {
    variants: {
      wide: {
        columns: 12,
        rows: 12,
        fit_rows: [0, 11],
        fit_columns: [],
        padding: [32, 40],
        gap: 24,
        blocks: [
          { block: 'header', x: 0, y: 0, w: 12, h: 1 },
          { block: 'lane-cards', x: 0, y: 1, w: 12, h: 10 },
          { block: 'footer', x: 0, y: 11, w: 12, h: 1 },
        ],
      },
    },
  },
  arrangement: 'stack',
  root: 'tv',
};

/** The timing tower: its board and the column beside it, drawn as the
 * stack of its two parts in its old root, `.tower` (its styles are in
 * views/layoutRoots.css). Copied, it is a grid of the view's measures in
 * design pixels: the column beside in a column of its own width, the
 * board in the columns before it. */
const TOWER_LAYOUT: BuiltinLayout = {
  layout: {
    variants: {
      wide: {
        columns: 12,
        rows: 12,
        fit_rows: [],
        fit_columns: [11],
        padding: [28, 28],
        gap: 24,
        blocks: [
          { block: 'tower-list', x: 0, y: 0, w: 11, h: 12 },
          { block: 'tower-side', x: 11, y: 0, w: 1, h: 12 },
        ],
      },
    },
  },
  arrangement: 'stack',
  root: 'tower',
};

/** The driver cockpit: its cards, one per lane shown in a grid of their
 * own, drawn as the stack of its one part in its old root, `.cockpit`
 * (its styles are in views/layoutRoots.css). Copied, it is a grid of the
 * view's margin in design pixels (2 % of the window's shorter side at the
 * size of reference), the cards filling it. */
const COCKPIT_LAYOUT: BuiltinLayout = {
  layout: {
    variants: {
      wide: {
        columns: 12,
        rows: 12,
        fit_rows: [],
        fit_columns: [],
        padding: [18, 18],
        gap: 0,
        blocks: [{ block: 'cockpit-cards', x: 0, y: 0, w: 12, h: 12 }],
      },
    },
  },
  arrangement: 'stack',
  root: 'cockpit',
};

/** The driver cockpit in columns: its columns, one per lane shown in a
 * grid of their own that takes the room left, and the bar of the track
 * power below them, drawn as the stack of its two parts in its old root,
 * `.columns-view` (its styles are in views/layoutRoots.css). Copied, it
 * is a grid of the view's margin and gap in design pixels (2 % of the
 * window's height at the size of reference), the bar as high as it is,
 * the columns the rest. */
const COLUMNS_LAYOUT: BuiltinLayout = {
  layout: {
    variants: {
      wide: {
        columns: 12,
        rows: 12,
        fit_rows: [11],
        fit_columns: [],
        padding: [18, 18],
        gap: 18,
        blocks: [
          { block: 'cockpit-columns', x: 0, y: 0, w: 12, h: 11 },
          { block: 'track-power', x: 0, y: 11, w: 12, h: 1 },
        ],
      },
    },
  },
  arrangement: 'stack',
  root: 'columns-view',
};

/** The sports gauges: their head and their dials, one per lane shown in a
 * grid of their own that takes the room left, drawn as the stack of the
 * two parts in their old root, `.sport` (its styles are in
 * views/layoutRoots.css). Copied, it is a grid of the view's measures in
 * design pixels: the head in a first row of its own height, the dials in
 * the rows below. */
const SPORT_LAYOUT: BuiltinLayout = {
  layout: {
    variants: {
      wide: {
        columns: 12,
        rows: 12,
        fit_rows: [0],
        fit_columns: [],
        padding: [28, 40],
        gap: 20,
        blocks: [
          { block: 'sport-header', x: 0, y: 0, w: 12, h: 1 },
          { block: 'sport-dials', x: 0, y: 1, w: 12, h: 11 },
        ],
      },
    },
  },
  arrangement: 'stack',
  root: 'sport',
};

/** The chronograph: its head and its watches, one per lane shown in a
 * grid of their own that takes the room left, drawn as the stack of the
 * two parts in their old root, `.chrono` (its styles are in
 * views/layoutRoots.css). Copied, it is a grid of the view's measures in
 * design pixels: the head in a first row of its own height, the watches in
 * the rows below. */
const CHRONO_LAYOUT: BuiltinLayout = {
  layout: {
    variants: {
      wide: {
        columns: 12,
        rows: 12,
        fit_rows: [0],
        fit_columns: [],
        padding: [24, 40],
        gap: 16,
        blocks: [
          { block: 'chrono-header', x: 0, y: 0, w: 12, h: 1 },
          { block: 'chrono-watches', x: 0, y: 1, w: 12, h: 11 },
        ],
      },
    },
  },
  arrangement: 'stack',
  root: 'chrono',
};

/** The vintage board: its board of lane panels under the badge and its
 * race clock beside them, drawn as the stack of the two parts in their old
 * root, `.vintage-view` (its styles are in views/layoutRoots.css; the
 * view's root was `.vintage`, a class the winner screen in the vintage
 * look has too). Copied, it is a grid of the view's measures in design
 * pixels: the race clock in a column of its own width, the board in the
 * columns before it. */
const VINTAGE_LAYOUT: BuiltinLayout = {
  layout: {
    variants: {
      wide: {
        columns: 12,
        rows: 12,
        fit_rows: [],
        fit_columns: [11],
        padding: [28, 40],
        gap: 24,
        blocks: [
          { block: 'vintage-board', x: 0, y: 0, w: 11, h: 12 },
          { block: 'vintage-clock', x: 11, y: 0, w: 1, h: 12 },
        ],
      },
    },
  },
  arrangement: 'stack',
  root: 'vintage-view',
};

/** The lane boards: their head, the boards, one per lane shown in a grid of
 * their own that takes the room left, and their foot, drawn as the stack of
 * the three parts in their root, `.boards-view` (its styles, with the flag
 * behind the boards, are in views/layoutRoots.css). Copied, it is a grid of
 * the view's measures in design pixels, on the page's own background. */
const BOARDS_LAYOUT: BuiltinLayout = {
  layout: {
    variants: {
      wide: {
        columns: 12,
        rows: 12,
        fit_rows: [0, 11],
        fit_columns: [],
        padding: [15, 15],
        gap: 12,
        blocks: [
          { block: 'boards-header', x: 0, y: 0, w: 12, h: 1 },
          { block: 'lane-boards', x: 0, y: 1, w: 12, h: 10 },
          { block: 'boards-footer', x: 0, y: 11, w: 12, h: 1 },
        ],
      },
    },
  },
  arrangement: 'stack',
  root: 'boards-view',
};

/** The layouts of the views built in that are made of blocks. */
const layouts: Partial<Record<BuiltinViewName, BuiltinLayout>> = {
  tv: TV_LAYOUT,
  tower: TOWER_LAYOUT,
  cockpit: COCKPIT_LAYOUT,
  columns: COLUMNS_LAYOUT,
  sport: SPORT_LAYOUT,
  chrono: CHRONO_LAYOUT,
  vintage: VINTAGE_LAYOUT,
  boards: BOARDS_LAYOUT,
};

/** The layout of the view built in named `name` (its short name), `null`
 * for one that is not made of blocks. */
export function builtinLayout(name: BuiltinViewName): BuiltinLayout | null {
  return layouts[name] ?? null;
}
