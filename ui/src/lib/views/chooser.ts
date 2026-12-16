// The view chooser's two tabs: the saved views (presets), which anyone may
// open or show as a QR code, and setting up a view; and the groups its
// designs are offered in as tiles.

import type { Design } from './route';

export type ChooserTab = 'saved' | 'setup';

export const chooserTabs: readonly ChooserTab[] = ['saved', 'setup'];

/** The tab shown first: the saved views, unless there are none or they
 * could not be loaded (`null`). */
export function initialTab(presets: readonly unknown[] | null): ChooserTab {
  return presets !== null && presets.length > 0 ? 'saved' : 'setup';
}

/** The groups of designs, in the order the chooser shows them: big
 * screens, the drivers' own, the analog ones and the others. */
export const designGroups = [
  { id: 'big', designs: ['tv', 'tower'] },
  { id: 'driver', designs: ['cockpit', 'columns', 'phone'] },
  { id: 'analog', designs: ['sport', 'chrono', 'vintage'] },
  { id: 'other', designs: ['chaos', 'bracket'] },
] as const satisfies readonly { id: string; designs: readonly Design[] }[];

export type DesignGroupId = (typeof designGroups)[number]['id'];

// Fails to compile when a design is in no group; the tests check that none
// is in two.
type Ungrouped = Exclude<Design, (typeof designGroups)[number]['designs'][number]>;
const allGrouped: [Ungrouped] extends [never] ? true : Ungrouped = true;
void allGrouped;

/** Every design of the groups, in the order the chooser shows them. */
export const groupedDesigns: readonly Design[] = designGroups.flatMap((group) => group.designs);
