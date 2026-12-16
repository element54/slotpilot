// The view chooser's two tabs: the saved views (presets), which anyone may
// open or show as a QR code, and setting up a view; and the groups its
// designs are offered in as tiles.

import type { MessageKey, Params } from '../i18n';
import { hasGhost } from './ghost';
import { showsLanes, type Design, type ViewSettings } from './route';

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

/** A part of the short line that sums up a view, as a text to translate. */
export interface SummaryPart {
  key: MessageKey;
  params?: Params;
}

/** What the action bar says about the view being set up, besides its
 * design: its lanes, the winner screen and whether it plays sound, for
 * designs with lanes. */
export function viewSummary(settings: ViewSettings): SummaryPart[] {
  if (!showsLanes(settings.design)) return [];
  const { lanes } = settings;
  const parts: SummaryPart[] = [
    lanes === null
      ? { key: 'view.summary.all_lanes' }
      : lanes.length === 0
        ? { key: 'view.summary.no_lanes' }
        : {
            key: 'view.summary.lanes',
            params: { count: lanes.length, lanes: lanes.map((lane) => lane + 1).join(', ') },
          },
  ];
  if (settings.winner) parts.push({ key: 'view.summary.winner' });
  if (settings.ghost !== 'off' && hasGhost(settings.design)) {
    parts.push({ key: 'view.summary.ghost' });
  }
  parts.push({ key: settings.sound ? 'view.summary.sound_on' : 'view.summary.sound_off' });
  return parts;
}
