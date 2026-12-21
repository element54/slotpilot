<script lang="ts">
  // The block `standings`: the standings as a list, leader first, of the
  // lanes the display shows: the place, the lane's colour, the driver and
  // the columns its settings choose (lib/blocks/standings.ts), with a
  // heading. The text is as large as lets the list fit its field, at most
  // 28 design pixels. Best laps in the colours of the lane cards; the
  // finish and the marks of a knock-out race in the place of the gap.
  import { formatLapTime } from '../../lib/format';
  import type { FormValues } from '../../lib/form/described';
  import { raceMark } from '../../lib/knockout';
  import { columnHeading, listColumns, shownColumns } from '../../lib/blocks/standings';
  import { laneViewName } from '../../lib/views/names';
  import type { ViewProps } from '../../lib/views/props';
  import { raceGapText, rowLaps, viewRows } from '../../lib/views/standings';
  import DriverName from '../DriverName.svelte';
  import FinishMark from '../FinishMark.svelte';
  import BlockList from './BlockList.svelte';

  let {
    snapshot,
    lanes,
    options,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 't'> & { options: Readonly<FormValues> } = $props();

  const rows = $derived(viewRows(snapshot.standings, lanes, snapshot.kind));
  const columns = $derived(shownColumns(options, snapshot.kind));
  const consistency = $derived(rows.some((row) => row.consistency !== null));
  const ranked = $derived(snapshot.state !== 'setup');
</script>

<BlockList columns={listColumns(columns)} lines={rows.length}>
  <div class="list-line list-heading">
    <span></span><span></span><span class="caption">{t('view.driver')}</span>
    {#each columns as column (column)}
      <span class="caption number">{t(columnHeading(column, consistency))}</span>
    {/each}
  </div>
  {#each rows as row (row.lane)}
    {@const mark = raceMark(row)}
    <div class="list-line" class:out={mark === 'out'}>
      <span class="place mono">{ranked ? row.position : ''}</span>
      <span class="lane" style:background={snapshot.track.lanes[row.lane]?.color}></span>
      <span class="name">
        <DriverName name={laneViewName(snapshot, row.lane, t)} lines={1} />
      </span>
      {#each columns as column (column)}
        {#if column === 'laps'}
          <span class="number mono">{rowLaps(row)}</span>
        {:else if column === 'last'}
          <span class="number mono">{formatLapTime(row.last_lap_ms)}</span>
        {:else if column === 'best'}
          <span
            class="number mono"
            class:fastest={row.fastest}
            class:personal={!row.fastest && row.best_lap_ms !== null}
          >
            {formatLapTime(row.best_lap_ms)}
          </span>
        {:else if mark}
          <span class="mark"><FinishMark {mark} {t} /></span>
        {:else}
          <span class="number mono">{raceGapText(snapshot.kind, row, t) || '–'}</span>
        {/if}
      {/each}
    </div>
  {/each}
</BlockList>

<style>
  .mark {
    min-width: 0;
    --finish-size: 0.6em;
  }
</style>
