<script lang="ts">
  // The block `bracket`: the tournament bracket of the race under way, the
  // tree the view `bracket` shows (BracketTree.svelte in its display look,
  // lib/blocks/bracket.ts), scaled to the field: its design pixels are
  // those of a field of 1200 × 700, a little narrower than the view gives
  // it, so that it stays readable in a smaller field. Without a bracket it
  // says so.
  import BracketTree from '../../BracketTree.svelte';
  import { bracketOf } from '../../lib/blocks/bracket';
  import type { ViewProps } from '../../lib/views/props';
  import BlockBox from './BlockBox.svelte';

  let { snapshot, t }: Pick<ViewProps, 'snapshot' | 't'> = $props();

  const columns = $derived(bracketOf(snapshot));
</script>

{#if columns}
  <div class="bracket-block">
    <div class="fit"><BracketTree {columns} display {t} /></div>
  </div>
{:else}
  <BlockBox><p class="block-note">{t('bracket.none')}</p></BlockBox>
{/if}

<style>
  .bracket-block {
    flex: 1;
    min-width: 0;
    min-height: 0;
    container-type: size;
  }

  .fit {
    --v: min(100cqw / 1200, 100cqh / 700);
    height: 100%;
    display: flex;
    flex-direction: column;
  }
</style>
