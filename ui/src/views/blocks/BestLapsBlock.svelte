<script lang="ts">
  // The block `best-laps`: the best lap of each lane the display shows,
  // fastest first, with its place among every lane and the gap to the
  // fastest (lib/blocks/bestLaps.ts), as a list of a block
  // (BlockList.svelte), in the colours of best laps on the lane cards; a
  // narrow field leaves out the gap (`fittingGap`).
  import { formatLapTime } from '../../lib/format';
  import type { FormValues } from '../../lib/form/described';
  import { bestLapRows, bestLapsColumns, fittingGap } from '../../lib/blocks/bestLaps';
  import { isOn } from '../../lib/blocks/settings';
  import { formatDelta } from '../../lib/views/cockpit';
  import { laneViewName } from '../../lib/views/names';
  import type { ViewProps } from '../../lib/views/props';
  import type { ViewArea } from '../../lib/views/viewApi';
  import DriverName from '../DriverName.svelte';
  import BlockList from './BlockList.svelte';

  let {
    snapshot,
    lanes,
    options,
    area,
    unit,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 't'> & {
    options: Readonly<FormValues>;
    /** The block's field, in CSS pixels, and the CSS pixels of a design
     * pixel. */
    area: ViewArea;
    unit: number;
  } = $props();

  const rows = $derived(bestLapRows(snapshot.standings, lanes));
  const gap = $derived(fittingGap(isOn(options, 'gap'), rows.length, area, unit));
  const columns = $derived(bestLapsColumns(gap));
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
