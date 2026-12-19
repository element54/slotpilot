<script lang="ts">
  // The block `sectors`: the sector times of each lane the display shows,
  // in practice and qualifying (lib/blocks/sectors.ts), as a list of a
  // block (BlockList.svelte): a line per lane with the sectors of the lap
  // under way, those not yet driven of the lap before faded; below it, if
  // wished, the sectors of the best lap. Sectors as fast as the best of
  // every lane's best lap in the fastest lap's colour, as fast as the
  // driver's own best lap in the personal best's.
  import { untrack } from 'svelte';
  import { formatLapTime } from '../../lib/format';
  import type { FormValues } from '../../lib/form/described';
  import { LANE_EM, TIME_EM, type ListColumn } from '../../lib/blocks/list';
  import {
    followSectors,
    sectorRows,
    sectorsRun,
    type SectorCell,
    type SeenSectors,
  } from '../../lib/blocks/sectors';
  import { isOn } from '../../lib/blocks/settings';
  import { laneViewName } from '../../lib/views/names';
  import type { ViewProps } from '../../lib/views/props';
  import DriverName from '../DriverName.svelte';
  import BlockBox from './BlockBox.svelte';
  import BlockList from './BlockList.svelte';

  let {
    snapshot,
    lanes,
    options,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 't'> & { options: Readonly<FormValues> } = $props();

  let seen = $state<Record<number, SeenSectors>>({});
  $effect.pre(() => {
    const standings = snapshot.standings;
    seen = followSectors(
      untrack(() => seen),
      standings,
    );
  });

  const running = $derived(sectorsRun(snapshot.kind));
  const list = $derived(sectorRows(snapshot.standings, lanes, seen));
  const best = $derived(isOn(options, 'best'));
  const sectors = $derived(Array.from({ length: list.count }, (_, index) => index));
  const columns = $derived<ListColumn[]>([LANE_EM, 'name', ...sectors.map(() => TIME_EM)]);
</script>

{#snippet cells(row: SectorCell[])}
  {#each row as cell, index (index)}
    <span
      class="number mono"
      class:dim={cell.before}
      class:fastest={cell.mark === 'fastest'}
      class:personal={cell.mark === 'personal'}
    >
      {cell.ms === null ? '' : formatLapTime(cell.ms)}
    </span>
  {/each}
{/snippet}

{#if !running || list.count === 0}
  <BlockBox>
    <p class="block-note">{t(running ? 'blocks.sectors.none' : 'blocks.sectors.not_now')}</p>
  </BlockBox>
{:else}
  <BlockList {columns} lines={list.rows.length * (best ? 2 : 1)}>
    <div class="list-line list-heading">
      <span></span><span class="caption">{t('view.driver')}</span>
      {#each sectors as sector (sector)}
        <span class="caption number">{t('analysis.sector', { sector: sector + 1 })}</span>
      {/each}
    </div>
    {#each list.rows as row (row.lane)}
      <div class="list-line">
        <span class="lane" style:background={snapshot.track.lanes[row.lane]?.color}></span>
        <span class="name">
          <DriverName name={laneViewName(snapshot, row.lane, t)} lines={1} />
        </span>
        {@render cells(row.cells)}
      </div>
      {#if best}
        <div class="list-line best">
          <span></span><span class="name">{t('view.best_lap')}</span>
          {@render cells(row.best)}
        </div>
      {/if}
    {/each}
  </BlockList>
{/if}

<style>
  /* The best lap's sectors, smaller and muted below the lane's line. */
  .best {
    font-size: 0.8em;
    color: var(--muted);
  }

  .best .name {
    font-weight: 600;
  }
</style>
