<script lang="ts">
  // The box of a block built in that fills its field with a single value or
  // a list (the clock, the lap counter, the standings): a card in the
  // surface colour, with corner and padding in the layout's design pixels
  // (`--v`) as the boxes of the timing tower. It is a size container, so
  // that its content sizes itself to the field (`cqw`, `cqh`); in a row of
  // `fit_rows` it has no height of its own. Its content stands in the
  // middle, a list at the top (`top`). Its captions (`.caption`), bars of
  // progress (`.progress`) and the note of what there is nothing to show
  // of now (`.block-note`) look the same in every such block.
  import type { Snippet } from 'svelte';

  let { children, top = false }: { children: Snippet; top?: boolean } = $props();
</script>

<div class="block-box" class:top>{@render children()}</div>

<style>
  .block-box {
    flex: 1;
    min-width: 0;
    min-height: 0;
    box-sizing: border-box;
    container-type: size;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: calc(8 * var(--v));
    overflow: hidden;
    padding: calc(20 * var(--v));
    border-radius: calc(12 * var(--v));
    background: var(--surface);
    color: var(--fg);
  }

  .top {
    justify-content: flex-start;
  }

  /* Never lower than its text, which it would cut off (`overflow`): what
     does not fit a low field reaches into the padding. */
  .block-box :global(.caption) {
    flex: none;
    font-size: min(18cqh, 7cqw, calc(28 * var(--v)));
    line-height: 1.1;
    color: var(--muted);
    font-weight: 600;
    text-transform: uppercase;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .block-box > :global(.block-note) {
    margin: auto;
    font-size: min(14cqh, 6cqw, calc(26 * var(--v)));
    line-height: 1.2;
    color: var(--muted);
    text-align: center;
  }

  .block-box :global(.progress) {
    flex: none;
    height: min(6cqh, calc(10 * var(--v)));
    background: var(--bg);
    border-radius: 999px;
    overflow: hidden;
  }

  .block-box :global(.progress > div) {
    height: 100%;
    background: var(--accent);
    border-radius: 999px;
  }
</style>
