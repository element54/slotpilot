<script lang="ts">
  // The block `start-lights`: the start lights of the start mode
  // (StartLightsPanel.svelte, as the race views show them over the screen)
  // as large as its field allows, also while dark if set so, and below them
  // the start marks of the lanes the display shows (LaneStartMark.svelte),
  // each after its lane in the lane's colour (lib/blocks/startLights.ts).
  import StartLightsPanel from '../../StartLightsPanel.svelte';
  import type { FormValues } from '../../lib/form/described';
  import { startLightsShown } from '../../lib/blocks/startLights';
  import { laneLabel } from '../../lib/lanes';
  import type { ViewProps } from '../../lib/views/props';
  import LaneStartMark from '../LaneStartMark.svelte';

  let {
    snapshot,
    lanes,
    options,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 't'> & { options: Readonly<FormValues> } = $props();

  const shown = $derived(startLightsShown(snapshot, lanes, options));
</script>

<div class="start-lights-block">
  <div class="lights">
    {#if snapshot.start_lights}
      <StartLightsPanel lights={snapshot.start_lights} {t} size="fill" dark={shown.dark} />
    {/if}
  </div>
  {#if shown.marks.length > 0}
    <div class="marks">
      {#each shown.marks as { lane, start } (lane)}
        <div class="mark" style:--lane-color={snapshot.track.lanes[lane]?.color}>
          <span class="lane">{laneLabel(snapshot.track.lanes, lane, t)}</span>
          <LaneStartMark {start} {t} />
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .start-lights-block {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: calc(12 * var(--v));
  }

  .lights {
    flex: 1;
    min-height: 0;
    container-type: size;
    display: grid;
    place-items: center;
  }

  .marks {
    display: flex;
    flex-direction: column;
    gap: calc(8 * var(--v));
    --finish-size: calc(22 * var(--v));
  }

  .mark {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 2fr);
    align-items: center;
    gap: calc(12 * var(--v));
    padding-left: calc(10 * var(--v));
    border-left: calc(6 * var(--v)) solid var(--lane-color);
  }

  .lane {
    font-size: calc(22 * var(--v));
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
