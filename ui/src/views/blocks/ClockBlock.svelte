<script lang="ts">
  // The block `clock`: the race clock as large as its field allows, what it
  // counts above it and the bar of the time done below it
  // (lib/blocks/clock.ts).
  import type { FormValues } from '../../lib/form/described';
  import { clockFace } from '../../lib/blocks/clock';
  import type { ViewProps } from '../../lib/views/props';
  import BlockBox from './BlockBox.svelte';

  let {
    snapshot,
    options,
    t,
  }: Pick<ViewProps, 'snapshot' | 't'> & { options: Readonly<FormValues> } = $props();

  const face = $derived(clockFace(snapshot, options));
</script>

<BlockBox>
  {#if face.caption}<div class="caption">{t(face.caption)}</div>{/if}
  <div class="clock mono">{face.text}</div>
  {#if face.progress !== null}
    <div class="progress"><div style:width="{face.progress * 100}%"></div></div>
  {/if}
</BlockBox>

<style>
  .clock {
    font-size: min(52cqh, 18cqw);
    font-weight: 700;
    line-height: 1.1;
    white-space: nowrap;
  }
</style>
