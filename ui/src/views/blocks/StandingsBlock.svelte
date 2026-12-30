<script lang="ts">
  // The block `standings`: the standings as a list, leader first, of the
  // lanes the display shows: the place, the lane's colour, the driver and
  // the columns its settings choose (lib/blocks/standings.ts), with a
  // heading; of a practice whose drivers take turns everyone who drove. The
  // list grows with its field (BlockList.svelte): the text as
  // large as lets it fit, and with few drivers larger and the lines higher;
  // a narrow field leaves out the columns that give way first, for larger
  // text, and a tall, narrow one puts the numbers below the name, two rows
  // a line, the lane's colour beside both (`fittingStandings`). Best laps
  // in the colours of the lane cards; the finish and the marks of a
  // knock-out race in the place of the gap.
  import { formatLapTime } from '../../lib/format';
  import type { FormValues } from '../../lib/form/described';
  import { raceMark } from '../../lib/knockout';
  import {
    columnHeading,
    fittingStandings,
    listColumns,
    shownColumns,
    standingsName,
  } from '../../lib/blocks/standings';
  import { laneViewName } from '../../lib/views/names';
  import type { ViewProps } from '../../lib/views/props';
  import type { ViewArea } from '../../lib/views/viewApi';
  import { lanesOfEveryone, withEveryone } from '../../lib/views/practice';
  import { raceGapText, rowsOf } from '../../lib/views/standings';
  import { metreLapWidth, runMetreLapDigits } from '../../lib/metreLaps';
  import LapsCount from '../../LapsCount.svelte';
  import DriverName from '../DriverName.svelte';
  import FinishMark from '../FinishMark.svelte';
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
  const rows = $derived(rowsOf(snapshot, lanesOfEveryone(snapshot, everyone, lanes)));
  const metreDigits = $derived(runMetreLapDigits(snapshot));
  /** The digits the laps need room for; 0 without a metre lap. */
  const metreWidth = $derived(
    metreLapWidth(
      metreDigits,
      rows.map((row) => row.metre_lap),
    ),
  );
  const form = $derived(
    fittingStandings(
      shownColumns(options, snapshot.kind),
      snapshot.kind,
      rows.length,
      metreWidth,
      area,
      unit,
    ),
  );
  const columns = $derived(form.columns);
  const two = $derived(form.rows === 2);
  const consistency = $derived(rows.some((row) => row.consistency !== null));
  const ranked = $derived(snapshot.state !== 'setup');
</script>

<BlockList
  columns={listColumns(columns, metreWidth)}
  lines={rows.length * form.rows}
  name={standingsName(columns, metreWidth, form.rows)}
>
  <div class="list-line list-heading">
    <span></span><span></span>
    <!-- In two rows the name has no column of its own to head. -->
    <span class="caption">{two ? '' : t('view.driver')}</span>
    {#each columns as column (column)}
      <span class="caption number">{t(columnHeading(column, consistency))}</span>
    {/each}
  </div>
  {#each rows as row (row.lane)}
    {@const mark = raceMark(row)}
    <div class="list-line" class:out={mark === 'out'} class:two>
      <span class="place mono">{ranked ? row.position : ''}</span>
      <span class="lane" style:background={everyone.track.lanes[row.lane]?.color}></span>
      <span class="name">
        <DriverName name={laneViewName(everyone, row.lane, t)} lines={1} />
      </span>
      {#if two}
        <!-- The numbers' row starts below the place and the name. -->
        <span></span><span></span>
      {/if}
      {#each columns as column (column)}
        {#if column === 'laps'}
          <span class="number mono">
            <LapsCount laps={row.laps} metreLap={row.metre_lap} digits={metreDigits} {t} />
          </span>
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
