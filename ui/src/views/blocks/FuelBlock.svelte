<script lang="ts">
  // The block `fuel`: the tank of each lane the display shows, in the
  // order of the race, as the lane cards show it (FuelBar.svelte), the pit
  // stops (`pitBadge`) and below it, if wished, what the cockpit says of it
  // (lib/blocks/fuel.ts), as a list of a block (BlockList.svelte); a narrow
  // field leaves out the pit stops, and a tall, narrow one puts the tank
  // below the name (`fittingFuel`). A run without fuel says so.
  import FuelBar from '../../FuelBar.svelte';
  import type { FormValues } from '../../lib/form/described';
  import { fittingFuel, fuelColumns, fuelRows } from '../../lib/blocks/fuel';
  import { spanningName } from '../../lib/blocks/list';
  import { isOn } from '../../lib/blocks/settings';
  import { pitBadge } from '../../lib/pits';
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

  const rows = $derived(fuelRows(snapshot, lanes, options));
  const hint = $derived(isOn(options, 'hint'));
  const hints = $derived(hint ? rows.length : 0);
  const form = $derived(fittingFuel(isOn(options, 'pits'), rows.length, hints, area, unit));
  const pits = $derived(form.pits);
  const two = $derived(form.rows === 2);
  const columns = $derived(fuelColumns(pits));
  const pitText = (made: number, open: number | null) =>
    pitBadge({ pit_stops: made, pit_stops_open: open }, t) ?? '';
</script>

{#if rows.length === 0}
  <BlockBox><p class="block-note">{t('blocks.fuel.none')}</p></BlockBox>
{:else}
  <BlockList
    {columns}
    lines={rows.length * form.rows + hints}
    name={two ? spanningName(columns) : undefined}
  >
    <div class="list-line list-heading">
      <span></span><span class="caption">{two ? '' : t('view.driver')}</span>
      <span class="caption">{t('column.fuel')}</span>
      {#if pits}<span class="caption number">{t('pits.title')}</span>{/if}
    </div>
    {#each rows as row (row.lane)}
      <div class="list-line" class:two>
        <span class="lane" style:background={snapshot.track.lanes[row.lane]?.color}></span>
        <span class="name">
          <DriverName name={laneViewName(snapshot, row.lane, t)} lines={1} />
        </span>
        {#if two}<span></span>{/if}
        <span class="tank">
          {#if row.fuel}<FuelBar fuel={row.fuel} {t} />{/if}
        </span>
        {#if pits && row.pits}<span class="number">
            {pitText(row.pits.made, row.pits.open)}
          </span>{/if}
      </div>
      {#if hint}
        <div class="list-line hint">
          <span></span>
          <span class="said">{row.hint ? t(row.hint.key, row.hint.params) : ''}</span>
        </div>
      {/if}
    {/each}
  </BlockList>
{/if}

<style>
  .tank {
    min-width: 0;
    --fuel-bar-min: 4em;
  }

  /* What the cockpit says, smaller and muted below the lane's line. */
  .hint {
    font-size: 0.8em;
    color: var(--muted);
  }

  .said {
    grid-column: 2 / -1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
