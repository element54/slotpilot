<script lang="ts">
  // The block `laps`: the lap counter as large as its field allows, the
  // laps to drive smaller after it (lib/blocks/laps.ts), as on a lane card.
  import type { FormValues } from '../../lib/form/described';
  import { lapCount } from '../../lib/blocks/laps';
  import type { ViewProps } from '../../lib/views/props';
  import BlockBox from './BlockBox.svelte';

  let {
    snapshot,
    options,
    t,
  }: Pick<ViewProps, 'snapshot' | 't'> & { options: Readonly<FormValues> } = $props();

  const count = $derived(lapCount(snapshot, options));
</script>

<BlockBox>
  {#if count.caption}<div class="caption">{t(count.caption)}</div>{/if}
  <div class="laps mono">
    {count.laps}{#if count.total !== null}<span class="total">/ {count.total}</span>{/if}
  </div>
</BlockBox>

<style>
  .laps {
    font-size: min(62cqh, 30cqw);
    font-weight: 800;
    line-height: 1;
    white-space: nowrap;
  }

  .total {
    margin-left: 0.2em;
    font-size: 0.45em;
    color: var(--faint);
  }
</style>
