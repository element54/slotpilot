// The block `ghost`: the ghost bar of the driver views (GhostBar.svelte,
// lib/views/ghost.ts) for each lane the display shows. A layout with this
// block may show the ghost (`layoutCapabilities`), so the display's setup
// offers it; it drives in practice and qualifying only.

import type { MessageKey } from '../i18n';
import type { SessionKind } from '../protocol';
import type { GhostSetup } from '../views/ghost';
import { sectorsRun } from './sectors';

/** What the block says in place of the bars, if anything: the ghost is
 * off on the display, or the run has none. */
export function ghostNote(kind: SessionKind, ghost: GhostSetup | null): MessageKey | null {
  if (ghost === null) return 'blocks.ghost.off';
  // The runs that tell the lap under way, as `ghostRuns` (lib/views/ghost.ts,
  // not imported: it reads the directory of the views, which reads this
  // one's through the capabilities of a layout).
  return sectorsRun(kind) ? null : 'blocks.ghost.not_now';
}
