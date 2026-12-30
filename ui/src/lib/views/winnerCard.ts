// How high the two parts of the winner screen are beside each other, the
// card of the winner and the list of all (WinnerScreen.svelte), in pixels of
// its 1600 × 900 draft. Where the screen has less room for them, as with the
// table of a series or the line about the race day, it draws them smaller:
// nothing runs into what stands below.

/** What the card of the winner shows. */
export interface WinnerCard {
  /** The winner's lane is named. */
  lane: boolean;
  /** The car's picture shows, which takes what the rest leaves. */
  picture: boolean;
  record: boolean;
  /** The rows of the series' table, in two columns; 0: none. */
  series: number;
}

/** The card's gap between its parts. */
const GAP = 28;

/** The height the winner's card needs. */
export function cardNeeds({ lane, picture, record, series }: WinnerCard): number {
  const edge = 77;
  const name = 232 + (lane ? 27 : 0);
  const tiles = 221;
  const parts = [
    name,
    tiles,
    ...(picture ? [140] : []),
    ...(record ? [48] : []),
    ...(series > 0 ? [60 + 36 * Math.ceil(series / 2)] : []),
  ];
  return edge + parts.reduce((sum, part) => sum + part, 0) + GAP * (parts.length - 1);
}

/** The height the list of all needs: from eight lines on they get smaller
 * themselves. */
export function listNeeds(entries: number): number {
  return 80 + 80 * Math.min(entries, 8);
}
