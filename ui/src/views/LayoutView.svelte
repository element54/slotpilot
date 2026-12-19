<script lang="ts">
  // A layout drawn as a race view: the variant for the screen's shape, as a
  // grid of fields filling the page (every layout of a package), or, for a
  // view built in so marked, as a stack of its blocks in the view's old
  // root, whose styles are global ones of its class (layoutRoots.css).
  // Each block is mounted in its own field (BlockHost.svelte); a block of
  // another variant is unmounted when the screen turns. Blocks of commands
  // give them where the view's entry says race control's buttons are. A package's files
  // are where its blocks find the images it names. See docs/development/views.md,
  // "Drawing a layout".
  import {
    layoutDrawing,
    type BlockModuleOf,
    type DrawnLayout,
    type LayoutFiles,
  } from '../lib/blockLayouts/hosting';
  import { blockEntry, type BlockType } from '../lib/views/blockEntries';
  import { viewEntry } from '../lib/views/directory';
  import type { BuiltinViewApi } from '../lib/views/viewContext.svelte';
  import BlockHost from './BlockHost.svelte';
  import { builtinBlock } from './builtinBlocks';
  import './layoutRoots.css';

  let {
    layout,
    view,
    files = {},
    blocks = builtinBlock,
  }: {
    layout: DrawnLayout;
    view: BuiltinViewApi;
    /** Where the files of a package's layout are served, by path
     * (`LayoutDetail.files`); none for a layout built in. */
    files?: LayoutFiles;
    /** The module of a block by its type; `null`: there is none. */
    blocks?: (type: BlockType) => BlockModuleOf | null;
  } = $props();

  const drawing = $derived(layoutDrawing(layout, view.area));
  /** Where the view's entry has race control's buttons, as the frame shows
   * them: its blocks of commands follow it. */
  const controls = $derived(viewEntry(view.id)?.controls ?? 'overlay');
</script>

{#snippet fields(stack: boolean)}
  {#each drawing.cells as cell (cell.key)}
    <BlockHost
      {view}
      {cell}
      {stack}
      {files}
      unit={drawing.unit}
      {controls}
      module={blocks(cell.block.block)}
      entry={blockEntry(cell.block.block)}
    />
  {/each}
{/snippet}

{#if drawing.arrangement === 'stack'}
  <div class={drawing.root}>{@render fields(true)}</div>
{:else}
  <div class="layout" style={drawing.style}>{@render fields(false)}</div>
{/if}

<style>
  /* The whole page, as the TV big screen fills it. */
  .layout {
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    font-family: var(--font-view);
    background: var(--page-bg);
    color: var(--fg);
  }
</style>
