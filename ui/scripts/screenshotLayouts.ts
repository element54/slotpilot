// The layouts of the handbook's pictures of race views of one's own
// (`screenshots.ts`): the club's example, shown as a race view, in the
// layouts tab and in the editor, and one with a block of a plugin that is
// not installed. Apart from the script, so that a test holds them to the
// rules of the format (`src/lib/blockLayouts/screenshotLayouts.test.ts`).
// The types are those of `src/lib/blockLayouts/format.ts` in short, as the
// scripts are checked without the app's modules.

type Setting = string | number | boolean;
interface PlacedBlock {
  block: string;
  x: number;
  y: number;
  w: number;
  h: number;
  image?: string;
  settings?: Record<string, Setting>;
}
interface Variant {
  columns: number;
  rows: number;
  fit_rows: number[];
  fit_columns: number[];
  padding: [number, number];
  gap: number;
  blocks: PlacedBlock[];
}
export interface LayoutFile {
  variants: { wide: Variant; tall?: Variant; phone?: Variant };
}

/** A variant with the spacing of the TV big screen. */
const grid = (
  columns: number,
  rows: number,
  blocks: PlacedBlock[],
  spacing: Partial<Variant> = {},
): Variant => ({
  columns,
  rows,
  fit_rows: [],
  fit_columns: [],
  padding: [32, 40],
  gap: 24,
  blocks,
  ...spacing,
});

/** The images of the example, by their path in the package. */
export const exampleImages = {
  'images/club.svg':
    '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="80" viewBox="0 0 320 80">' +
    '<rect width="320" height="80" rx="14" fill="#7c2d12"/><circle cx="40" cy="40" r="24" fill="#fbbf24"/>' +
    '<text x="76" y="52" font-family="sans-serif" font-size="34" font-weight="700" fill="#fff7ed">' +
    'Club Racing</text></svg>',
  'images/sponsor.svg':
    '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="80" viewBox="0 0 200 80">' +
    '<rect width="200" height="80" rx="12" fill="#1f2937"/>' +
    '<text x="100" y="52" text-anchor="middle" font-family="sans-serif" font-size="30" ' +
    'font-weight="700" fill="#fbbf24">Sponsor</text></svg>',
} as const;

/** The club's own big screen: its logo, a title and the time of day on
 * top; the standings, the race clock and the laps; the lap chart and the
 * best laps; at the bottom the race events and a
 * sponsor. Upright the clock, the laps and the standings, on a phone the
 * clock and the standings. */
export const exampleLayout: LayoutFile = {
  variants: {
    wide: grid(12, 8, [
      {
        block: 'logo',
        x: 0,
        y: 0,
        w: 3,
        h: 1,
        image: 'images/club.svg',
        settings: { track: false },
      },
      {
        block: 'text',
        x: 3,
        y: 0,
        w: 6,
        h: 1,
        settings: { text: 'Club Night Cup', align: 'center' },
      },
      { block: 'time-of-day', x: 9, y: 0, w: 3, h: 1 },
      { block: 'standings', x: 0, y: 1, w: 8, h: 4 },
      { block: 'clock', x: 8, y: 1, w: 4, h: 2 },
      { block: 'laps', x: 8, y: 3, w: 4, h: 2 },
      { block: 'lap-chart', x: 0, y: 5, w: 8, h: 2 },
      { block: 'best-laps', x: 8, y: 5, w: 4, h: 2 },
      { block: 'ticker', x: 0, y: 7, w: 9, h: 1 },
      { block: 'image', x: 9, y: 7, w: 3, h: 1, image: 'images/sponsor.svg' },
    ]),
    tall: grid(6, 12, [
      {
        block: 'logo',
        x: 0,
        y: 0,
        w: 6,
        h: 1,
        image: 'images/club.svg',
        settings: { track: false },
      },
      { block: 'clock', x: 0, y: 1, w: 3, h: 2 },
      { block: 'laps', x: 3, y: 1, w: 3, h: 2 },
      { block: 'standings', x: 0, y: 3, w: 6, h: 6 },
      { block: 'best-laps', x: 0, y: 9, w: 6, h: 2 },
      { block: 'ticker', x: 0, y: 11, w: 6, h: 1 },
    ]),
    phone: grid(
      1,
      4,
      [
        { block: 'clock', x: 0, y: 0, w: 1, h: 1 },
        { block: 'standings', x: 0, y: 1, w: 1, h: 3 },
      ],
      { padding: [16, 16], gap: 16 },
    ),
  },
};

/** The type of the block of a plugin that is not installed. */
export const missingBlock = 'wind-gauge/gauge.wind';

/** A layout with the tires and a block of a plugin that is not installed:
 * its field stays empty, and the layouts tab draws it as a dashed
 * outline. */
export const missingBlockLayout: LayoutFile = {
  variants: {
    wide: grid(
      12,
      12,
      [
        { block: 'header', x: 0, y: 0, w: 12, h: 1 },
        { block: 'tires', x: 0, y: 1, w: 8, h: 10 },
        { block: missingBlock, x: 8, y: 1, w: 4, h: 10 },
        { block: 'footer', x: 0, y: 11, w: 12, h: 1 },
      ],
      { fit_rows: [0, 11] },
    ),
  },
};

/** The type of the block of the example plugin, `examples/plugins/board-view`,
 * which the script installs for the pictures of plugins. */
export const examplePluginBlock = 'board-view/board.news';

/** A layout with the block of the example plugin, the latest race event,
 * along the bottom, below the standings, the race clock and the laps. */
export const pluginBlockLayout: LayoutFile = {
  variants: {
    wide: grid(12, 8, [
      { block: 'standings', x: 0, y: 0, w: 8, h: 7 },
      { block: 'clock', x: 8, y: 0, w: 4, h: 4 },
      { block: 'laps', x: 8, y: 4, w: 4, h: 3 },
      { block: examplePluginBlock, x: 0, y: 7, w: 12, h: 1 },
    ]),
  },
};
