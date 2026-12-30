<script lang="ts">
  // A layout drawn as a race view: the variant for the screen's shape, as a
  // grid of fields filling the page (every layout of a package), or, for a
  // view built in so marked, as a stack of its blocks in the view's old
  // root, whose styles are global ones of its class (layoutRoots.css).
  // Each block is mounted in its own field (BlockHost.svelte), a plugin's
  // once its module came; a block of
  // another variant is unmounted when the screen turns. Blocks of commands
  // give them where the view's entry says race control's buttons are. A package's files
  // are where its blocks find the images it names. With `onmeasure` (the
  // layout editor's preview) a grid reports where it drew its columns, rows
  // and blocks, whenever that changes. See docs/development/views.md,
  // "Drawing a layout".
  import {
    layoutDrawing,
    type DrawnLayout,
    type HostedBlockModule,
    type LayoutFiles,
  } from '../lib/blockLayouts/hosting';
  import type { PreviewMeasure } from '../lib/layoutEditor';
  import { trackSpans } from '../lib/preview';
  import { blockEntry, type BlockType } from '../lib/views/blockEntries';
  import { viewEntry } from '../lib/views/directory';
  import { pluginBlockModule } from '../lib/views/pluginModules';
  import type { BuiltinViewApi } from '../lib/views/viewContext.svelte';
  import BlockHost from './BlockHost.svelte';
  import { builtinBlock } from './builtinBlocks';
  import './layoutRoots.css';

  let {
    layout,
    view,
    files = {},
    blocks = (type: BlockType) => builtinBlock(type) ?? pluginBlockModule(type),
    onmeasure,
  }: {
    layout: DrawnLayout;
    view: BuiltinViewApi;
    /** Where the files of a package's layout are served, by path
     * (`LayoutDetail.files`); none for a layout built in. */
    files?: LayoutFiles;
    /** The module of a block by its type, built in or a plugin's; `null`:
     * there is none. */
    blocks?: (type: BlockType) => HostedBlockModule | null;
    /** Told where a grid drew its tracks and blocks, in CSS pixels of the
     * page; only the layout editor's preview asks. */
    onmeasure?: (measure: PreviewMeasure) => void;
  } = $props();

  const drawing = $derived(layoutDrawing(layout, view.area));
  /** Where the view's entry has race control's buttons, as the frame shows
   * them: its blocks of commands follow it. */
  const controls = $derived(viewEntry(view.id)?.controls ?? 'overlay');

  let grid = $state<HTMLElement | null>(null);

  /** Where `element`, the grid, drew its columns, rows and blocks (its
   * children, one per block); `null` for tracks not given in pixels. */
  function measured(element: HTMLElement, variant: PreviewMeasure['variant']) {
    const style = getComputedStyle(element);
    const box = element.getBoundingClientRect();
    const px = (value: string) => Number.parseFloat(value) || 0;
    const left = box.left + px(style.borderLeftWidth) + px(style.paddingLeft);
    const top = box.top + px(style.borderTopWidth) + px(style.paddingTop);
    const columns = trackSpans(style.gridTemplateColumns, left, px(style.columnGap));
    const rows = trackSpans(style.gridTemplateRows, top, px(style.rowGap));
    if (columns === null || rows === null) return null;
    const blocks = [...element.children].map((child) => {
      const { x, y, width, height } = child.getBoundingClientRect();
      return { x, y, width, height };
    });
    return { variant, columns, rows, blocks };
  }

  // Measures the grid once it is drawn, and again whenever it or a field
  // changes size (a row that fits its content grows with it).
  $effect(() => {
    const report = onmeasure;
    const element = grid;
    const variant = drawing.variant;
    void drawing.cells;
    if (report === undefined || element === null) return;
    let frame = 0;
    const measure = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const found = measured(element, variant);
        if (found !== null) report(found);
      });
    };
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    for (const child of element.children) observer.observe(child);
    measure();
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
    };
  });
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
  <div class="layout" style={drawing.style} bind:this={grid}>{@render fields(false)}</div>
{/if}

<style>
  /* The whole page, as the TV big screen fills it; its fields end above
     race control's buttons and the bar of a replay. A border, as the grid
     has a padding of its own. */
  .layout {
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    border-bottom: var(--room-below, 0px) solid transparent;
    font-family: var(--font-view);
    background: var(--page-bg);
    color: var(--fg);
  }
</style>
