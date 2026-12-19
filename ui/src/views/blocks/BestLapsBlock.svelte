<script lang="ts">
  // The block `best-laps`: the best lap of each lane the display shows,
  // fastest first, with its place among every lane and the gap to the
  // fastest (lib/blocks/bestLaps.ts), as a list of a block
  // (BlockList.svelte), in the colours of best laps on the lane cards.
  import { formatLapTime } from '../../lib/format';
  import type { FormValues } from '../../lib/form/described';
  import { bestLapRows } from '../../lib/blocks/bestLaps';
  import { LANE_EM, PLACE_EM, TIME_EM, type ListColumn } from '../../lib/blocks/list';
  import { isOn } from '../../lib/blocks/settings';
  import { formatDelta } from '../../lib/views/cockpit';
  import { laneViewName } from '../../lib/views/names';
  import type { ViewProps } from '../../lib/views/props';
  import DriverName from '../DriverName.svelte';
  import BlockList from './BlockList.svelte';

  let {
    snapshot,
    lanes,
    options,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 't'> & { options: Readonly<FormValues> } = $props();

  const rows = $derived(bestLapRows(snapshot.standings, lanes));
  const gap = $derived(isOn(options, 'gap'));
  const columns = $derived<ListColumn[]>([
    PLACE_EM,
    LANE_EM,
    'name',
    TIME_EM,
    ...(gap ? [TIME_EM] : []),
  ]);
</script>

<BlockList {columns} lines={rows.length}>
  <div class="list-line list-heading">
    <span></span><span></span><span class="caption">{t('view.driver')}</span>
    <span class="caption number">{t('view.best_lap')}</span>
    {#if gap}<span class="caption number">{t('view.gap')}</span>{/if}
  </div>
  {#each rows as row (row.lane)}
    <div class="list-line">
      <span class="place mono">{row.place ?? ''}</span>
      <span class="lane" style:background={snapshot.track.lanes[row.lane]?.color}></span>
      <span class="name">
        <DriverName name={laneViewName(snapshot, row.lane, t)} lines={1} />
      </span>
      <span
        class="number mono"
        class:fastest={row.fastest}
        class:personal={!row.fastest && row.ms !== null}
      >
        {formatLapTime(row.ms)}
      </span>
      {#if gap}
        <span class="number mono">{row.gap === null ? '' : formatDelta(row.gap)}</span>
      {/if}
    </div>
  {/each}
</BlockList>
