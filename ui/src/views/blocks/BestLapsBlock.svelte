<script lang="ts">
  // The block `best-laps`: the best lap of each lane the display shows,
  // fastest first, with its place among every lane and the gap to the
  // fastest (lib/blocks/bestLaps.ts), as a list of a block
  // (BlockList.svelte), in the colours of best laps on the lane cards; a
  // narrow field leaves out the gap, and a tall, narrow one puts the times
  // below the name (`fittingBestLaps`).
  import { formatLapTime } from '../../lib/format';
  import type { FormValues } from '../../lib/form/described';
  import { bestLapRows, bestLapsColumns, fittingBestLaps } from '../../lib/blocks/bestLaps';
  import { spanningName } from '../../lib/blocks/list';
  import { isOn } from '../../lib/blocks/settings';
  import { formatDelta } from '../../lib/views/cockpit';
  import { laneViewName } from '../../lib/views/names';
  import { lanesOfEveryone, withEveryone } from '../../lib/views/practice';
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

  /** Also who waits for a lane in a practice whose drivers take turns. */
  const everyone = $derived(withEveryone(snapshot));
  const rows = $derived(
    bestLapRows(everyone.standings, lanesOfEveryone(snapshot, everyone, lanes)),
  );
  const form = $derived(fittingBestLaps(isOn(options, 'gap'), rows.length, area, unit));
  const gap = $derived(form.gap);
  const two = $derived(form.rows === 2);
  const columns = $derived(bestLapsColumns(gap));
</script>

<BlockList {columns} lines={rows.length * form.rows} name={two ? spanningName(columns) : undefined}>
  <div class="list-line list-heading">
    <span></span><span></span><span class="caption">{two ? '' : t('view.driver')}</span>
    <span class="caption number">{t('view.best_lap')}</span>
    {#if gap}<span class="caption number">{t('view.gap')}</span>{/if}
  </div>
  {#each rows as row (row.lane)}
    <div class="list-line" class:two>
      <span class="place mono">{row.place ?? ''}</span>
      <span class="lane" style:background={everyone.track.lanes[row.lane]?.color}></span>
      <span class="name">
        <DriverName name={laneViewName(everyone, row.lane, t)} lines={1} />
      </span>
      {#if two}<span></span><span></span>{/if}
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
