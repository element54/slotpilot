<script lang="ts">
  // The field of one block of a layout (LayoutView.svelte): an element the
  // frame owns, in which the block is mounted through its interface
  // (`BlockContext`, lib/blockLayouts/hosting.ts `BlockHosting`). In a grid
  // it is a cell that keeps its content in, measured for the block's area,
  // with `--v` in pixels; in a stack it is `display: contents`, so the
  // block lays itself out as a child of the view's old root, as before. A
  // plugin's block is mounted once its module came. A block that fails to
  // load or mount, or that there is none of, leaves its field empty; an
  // administrator sees a small hint at a missing or failed one. The image
  // the layout gives the block is served from the package's files. A block
  // gets only the commands its entry gives (`blockCommands`), and a
  // plugin's block its plugin.
  import { untrack } from 'svelte';
  import Puzzle from '@lucide/svelte/icons/puzzle';
  import {
    BlockHosting,
    blockHint,
    blockImage,
    type HostedBlockModule,
    type BlockState,
    type LayoutCell,
    type LayoutFiles,
  } from '../lib/blockLayouts/hosting';
  import { BlockContext } from '../lib/views/blockContext.svelte';
  import type { BlockEntry } from '../lib/views/blockEntries';
  import type { ViewArea } from '../lib/views/viewApi';
  import type { ViewEntry } from '../lib/views/directory';
  import type { BuiltinViewApi } from '../lib/views/viewContext.svelte';

  let {
    view,
    cell,
    unit,
    stack,
    module,
    entry,
    files,
    controls,
  }: {
    view: BuiltinViewApi;
    cell: LayoutCell;
    /** The CSS pixels of a design pixel. */
    unit: number;
    /** Whether the block is one of a stack, in the view's old root. */
    stack: boolean;
    /** The block's module and entry; `null`: there is no such block. */
    module: HostedBlockModule | null;
    entry: BlockEntry | null;
    /** Where the files of the layout's package are served, by path. */
    files: LayoutFiles;
    /** Where the view has race control's buttons (`ViewEntry.controls`). */
    controls: ViewEntry['controls'];
  } = $props();

  let field: HTMLElement | undefined = $state();
  // Bound in either branch below, there before the effects run.
  let target: HTMLElement | undefined = $state();
  let measured = $state<ViewArea>({ width: 0, height: 0 });
  let blockState = $state<BlockState>('empty');
  let hosting: BlockHosting | null = null;

  // A block of a stack has no field of its own: its area is the view's.
  const block = untrack(
    () =>
      new BlockContext(view, {
        area: () => (stack ? view.area : measured),
        unit: () => unit,
        settings: () => entry?.settings ?? [],
        options: () => cell.block.settings ?? {},
        plugin: () => entry?.source?.plugin ?? null,
        image: () => blockImage(cell.block, files),
        // Only the commands the block gives, as the login allows.
        commands: () => entry?.commands ?? 'none',
        controls: () => controls,
      }),
  );

  // The cell's size before the block mounts, then as it changes.
  $effect(() => {
    const cellElement = field;
    if (cellElement === undefined) return;
    const { width, height } = cellElement.getBoundingClientRect();
    untrack(() => (measured = { width, height }));
    const observer = new ResizeObserver(([seen]) => {
      measured = { width: seen.contentRect.width, height: seen.contentRect.height };
    });
    observer.observe(cellElement);
    return () => observer.disconnect();
  });

  $effect(() => {
    const shown = entry === null ? null : module;
    // What the block reads while it mounts is its own to follow.
    untrack(() => {
      hosting ??= new BlockHosting(target!, (next) => (blockState = next));
      hosting.show(shown, block);
    });
  });
  $effect(() => () => hosting?.clear());

  const hint = $derived(blockHint(blockState, view.login, view.preview));
  const hintText = $derived(
    view.t(hint === 'failed' ? 'view.block_failed' : 'view.block_missing', {
      type: cell.block.block,
    }),
  );
</script>

{#if stack}
  <div class="stacked" bind:this={target}></div>
  {#if hint}
    <span class="missing" title={hintText} role="img" aria-label={hintText}><Puzzle /></span>
  {/if}
{:else}
  <div class="cell" style={cell.style} bind:this={field}>
    <div class="block" style:--v="{unit}px" bind:this={target}></div>
    {#if hint}
      <span class="missing" title={hintText} role="img" aria-label={hintText}><Puzzle /></span>
    {/if}
  </div>
{/if}

<style>
  .stacked {
    display: contents;
  }

  .cell {
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    position: relative;
  }

  /* A block is a column filling its field, so that a part made as a child
     of a view's column (`flex: 1`) fills it as it did there. */
  .block {
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .missing {
    position: absolute;
    top: 0.25rem;
    right: 0.25rem;
    display: inline-flex;
    padding: 0.2rem;
    border-radius: 0.25rem;
    color: var(--muted);
    background: var(--surface);
    opacity: 0.7;
  }

  .missing :global(svg) {
    width: 1rem;
    height: 1rem;
  }
</style>
