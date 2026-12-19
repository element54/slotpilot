// The blocks built into SlotPilot as block modules (blockApi.ts): each
// component behind a small adapter, as the views built in are
// (builtinViews.ts, both with mounting.ts), mounted with Svelte and handed
// its props as getters over the block's interface, so it follows the
// snapshot, the lanes, the log and the language as a view's child does.
// Their entries, with names, sizes and settings, are in
// lib/views/blockEntries.ts; a test holds the two to the same types. See docs/development/views.md, "Drawing a
// layout".

import type { LogEntry } from '../lib/views/events';
import type { BlockModuleOf } from '../lib/blockLayouts/hosting';
import type { BlockType } from '../lib/views/blockApi';
import type { BuiltinBlockApi } from '../lib/views/viewContext.svelte';
import { getters, svelteView, type SvelteMounting } from './mounting';
import LaneCards from './blocks/LaneCards.svelte';
import TvFooter from './blocks/TvFooter.svelte';
import TvHeader from './blocks/TvHeader.svelte';

/** The blocks built in, by type; `svelte` mounts them. */
export function builtinBlocks(svelte?: SvelteMounting): ReadonlyMap<BlockType, BlockModuleOf> {
  const byType: Record<BlockType, BlockModuleOf> = {
    // The three parts of the TV big screen, with the props they have as
    // the view's children.
    header: svelteView(
      TvHeader,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          trackLogo: () => block.look.trackLogo,
          t: () => block.t,
        }),
      svelte,
    ),
    'lane-cards': svelteView(
      LaneCards,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          // The interface's lanes as they are, without a copy.
          lanes: () => block.lanes.shown as number[],
          speed: () => block.speed,
          t: () => block.t,
        }),
      svelte,
    ),
    footer: svelteView(
      TvFooter,
      (block: BuiltinBlockApi) =>
        getters({
          snapshot: () => block.snapshot,
          log: () => block.log as LogEntry[],
          t: () => block.t,
        }),
      svelte,
    ),
  };
  return new Map(Object.entries(byType));
}

const blocks = builtinBlocks();

/** The module of the block built in of `type`; `null` for none. */
export function builtinBlock(type: BlockType): BlockModuleOf | null {
  return blocks.get(type) ?? null;
}
