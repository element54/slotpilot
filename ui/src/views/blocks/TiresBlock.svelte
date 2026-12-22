<script lang="ts">
  // The block `tires`: the tires of each lane the display shows, in the
  // order of the race, as the lane cards show them (TireBar.svelte), and
  // above them, if wished, the weather as the TV's head shows it
  // (WeatherBanner.svelte), as a list of a block (BlockList.svelte;
  // lib/blocks/tires.ts); a tall, narrow field puts the tires below the
  // name (`fittingTireRows`). A run without tires (neither tire wear nor
  // rain) says so.
  import TireBar from '../../TireBar.svelte';
  import WeatherBanner from '../../WeatherBanner.svelte';
  import type { FormValues } from '../../lib/form/described';
  import { spanningName } from '../../lib/blocks/list';
  import { isOn } from '../../lib/blocks/settings';
  import { fittingTireRows, tireColumns, tireRows } from '../../lib/blocks/tires';
  import { tireWeather, weatherBanner } from '../../lib/tires';
  import { laneViewName } from '../../lib/views/names';
  import type { ViewProps } from '../../lib/views/props';
  import type { ViewArea } from '../../lib/views/viewApi';
  import DriverName from '../DriverName.svelte';
  import BlockBox from './BlockBox.svelte';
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

  const rows = $derived(tireRows(snapshot, lanes));
  const weather = $derived(isOn(options, 'weather') && weatherBanner(snapshot.weather) !== null);
  const columns = tireColumns;
  const lineRows = $derived(fittingTireRows(rows.length, weather, area, unit));
  const two = $derived(lineRows === 2);
</script>

{#if rows.length === 0}
  <BlockBox><p class="block-note">{t('blocks.tires.none')}</p></BlockBox>
{:else}
  <BlockList
    {columns}
    lines={rows.length * lineRows + (weather ? 1 : 0)}
    name={two ? spanningName(columns) : undefined}
  >
    <div class="list-line list-heading">
      <span></span><span class="caption">{two ? '' : t('view.driver')}</span>
      <span class="caption">{t('tires.label')}</span>
    </div>
    {#if weather}
      <div class="list-line weather">
        <span class="banner"><WeatherBanner weather={snapshot.weather} {t} /></span>
      </div>
    {/if}
    {#each rows as row (row.lane)}
      <div class="list-line" class:two>
        <span class="lane" style:background={snapshot.track.lanes[row.lane]?.color}></span>
        <span class="name">
          <DriverName name={laneViewName(snapshot, row.lane, t)} lines={1} />
        </span>
        {#if two}<span></span>{/if}
        <span class="tires">
          {#if row.tires}<TireBar
              tires={row.tires}
              rules={snapshot.tires}
              weather={tireWeather(snapshot)}
              {t}
            />{/if}
        </span>
      </div>
    {/each}
  </BlockList>
{/if}

<style>
  .tires {
    min-width: 0;
    --fuel-bar-min: 4em;
  }

  .banner {
    grid-column: 1 / -1;
    min-width: 0;
    font-size: 0.8em;
  }

  /* The pill on the box's surface: on the page's colour. */
  .banner :global(.state-badge) {
    background: var(--bg);
  }
</style>
