<script lang="ts">
  // A list of a block built in (the standings, the last and best laps, the
  // sector times, the tank and the tires, the series): a box at the top of
  // its field (BlockBox.svelte) with lines of the columns given
  // (lib/blocks/list.ts), its text as large as lets the list fit the field,
  // at most 28 design pixels. The lines are the caller's, the children of
  // the list with the shared classes: `.list-line` (a line of the columns),
  // `.list-heading` (its captions smaller), and on a line's cells `.place`,
  // `.lane` (the lane's colour), `.name`, `.number` (right-aligned, cut with
  // an ellipsis), `.fastest` and `.personal` (the colours of best laps on
  // the lane cards) and `.slow`; `.out` and `.dim` fade a line or a cell.
  // They hold for the lines and cells only, not for what a cell holds.
  // Every list looks the same.
  import type { Snippet } from 'svelte';
  import { listSize, listTemplate, NAME_EM, type ListColumn } from '../../lib/blocks/list';
  import BlockBox from './BlockBox.svelte';

  let {
    columns,
    lines,
    name = NAME_EM,
    children,
  }: {
    columns: readonly ListColumn[];
    /** How many lines it has below its heading. */
    lines: number;
    /** The least width of the name, in `em`. */
    name?: number;
    children: Snippet;
  } = $props();

  const size = $derived(listSize(columns, lines, name));
</script>

<BlockBox top>
  <div
    class="block-list"
    style:--columns={listTemplate(columns)}
    style:--width={size.width}
    style:--height={size.height}
  >
    {@render children()}
  </div>
</BlockBox>

<style>
  .block-list {
    /* As large as the list fits its field, by its size in em. */
    font-size: min(calc(100cqw / var(--width)), calc(100cqh / var(--height)), calc(28 * var(--v)));
    display: flex;
    flex-direction: column;
  }

  /* Only the list's own lines and their cells, never what a cell holds
     (a driver's name, a tank). */
  .block-list > :global(.list-line) {
    display: grid;
    grid-template-columns: var(--columns);
    gap: 0.6em;
    align-items: center;
    height: 1.7em;
  }

  .block-list > :global(.list-heading > .caption) {
    font-size: 0.6em;
  }

  .block-list > :global(.list-line.out),
  .block-list > :global(.list-line.dim),
  .block-list > :global(.list-line > .dim) {
    opacity: 0.5;
  }

  .block-list > :global(.list-line > .place) {
    font-weight: 800;
    text-align: right;
  }

  .block-list > :global(.list-line > .lane) {
    height: 1.2em;
    border-radius: 0.1em;
  }

  .block-list > :global(.list-line > .name) {
    min-width: 0;
    font-weight: 700;
  }

  .block-list > :global(.list-line > .number) {
    text-align: right;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .block-list > :global(.list-line > .fastest) {
    color: var(--fastest);
  }

  .block-list > :global(.list-line > .personal) {
    color: var(--personal-best);
  }

  .block-list > :global(.list-line > .slow) {
    color: var(--muted);
  }
</style>
