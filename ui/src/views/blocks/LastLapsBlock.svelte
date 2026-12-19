<script lang="ts">
  // The block `last-laps`: the latest laps of each lane the display shows,
  // in the order of the race, newest first and bold, marked as the driver
  // cockpit marks them (lib/blocks/lastLaps.ts), as a list of a block
  // (BlockList.svelte); as many laps as its field fits.
  import { formatLapTime } from '../../lib/format';
  import type { FormValues } from '../../lib/form/described';
  import { fittingLaps, lastLapRows, lastLapsColumns } from '../../lib/blocks/lastLaps';
  import type { ViewArea } from '../../lib/views/viewApi';
  import { laneViewName } from '../../lib/views/names';
  import type { ViewProps } from '../../lib/views/props';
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

  const list = $derived(lastLapRows(snapshot, lanes, options));
  const count = $derived(fittingLaps(list.columns, list.rows.length, area, unit));
  const laps = $derived(Array.from({ length: count }, (_, index) => index));
  const columns = $derived(lastLapsColumns(count));
</script>

<BlockList {columns} lines={list.rows.length}>
  <div class="list-line list-heading">
    <span></span><span class="caption">{t('view.driver')}</span>
    <span class="caption number" style:grid-column="span {count}">
      {t('blocks.last_laps.title')}
    </span>
  </div>
  {#each list.rows as row (row.lane)}
    <div class="list-line">
      <span class="lane" style:background={snapshot.track.lanes[row.lane]?.color}></span>
      <span class="name">
        <DriverName name={laneViewName(snapshot, row.lane, t)} lines={1} />
      </span>
      {#each laps as index (index)}
        {@const lap = row.laps[index]}
        <span
          class="number mono"
          class:newest={index === 0}
          class:fastest={lap?.mark === 'fastest'}
          class:personal={lap?.mark === 'personal'}
          class:slow={lap?.mark === 'slow'}
        >
          {lap ? formatLapTime(lap.ms) : ''}
        </span>
      {/each}
    </div>
  {/each}
</BlockList>

<style>
  .newest {
    font-weight: 700;
  }
</style>
