<script lang="ts">
  // The block `series`: the table of the race series the race counts for,
  // read from the service (`load`, without a login) whenever the series,
  // its round or the race's state changes (lib/blocks/series.ts): the
  // place, the competitor and the points, the best first, the drivers of
  // the lanes the display chose standing out, under the series' name and
  // round if wished, as a list of a block (BlockList.svelte). Without a
  // series, or when the table cannot be read, it says so.
  import type { SeriesDetail } from '../../lib/api';
  import type { FormValues } from '../../lib/form/described';
  import { PLACE_EM, type ListColumn } from '../../lib/blocks/list';
  import { seriesLines, seriesTitle, seriesWanted } from '../../lib/blocks/series';
  import { isOn } from '../../lib/blocks/settings';
  import type { ViewProps } from '../../lib/views/props';
  import BlockBox from './BlockBox.svelte';
  import BlockList from './BlockList.svelte';

  let {
    snapshot,
    lanes,
    options,
    load,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 't'> & {
    options: Readonly<FormValues>;
    /** Reads a series with its table. */
    load: (id: number) => Promise<SeriesDetail>;
  } = $props();

  const wanted = $derived(seriesWanted(snapshot));
  const id = $derived(wanted?.id ?? null);
  const key = $derived(wanted?.key ?? null);
  let detail = $state<SeriesDetail | null>(null);
  let failed = $state(false);
  $effect(() => {
    if (id === null || key === null) return;
    let current = true;
    load(id).then(
      (read) => {
        if (!current) return;
        detail = read;
        failed = false;
      },
      () => {
        if (current) failed = true;
      },
    );
    return () => {
      current = false;
    };
  });

  /** The table of the series wanted, not of one before. */
  const shown = $derived(detail !== null && detail.series.id === id ? detail : null);
  const lines = $derived(shown ? seriesLines(shown, lanes, snapshot.track.lanes) : []);
  const columns: ListColumn[] = [PLACE_EM, 'name', 4];
</script>

{#if id === null || failed}
  <BlockBox>
    <p class="block-note">{t(id === null ? 'blocks.series.none' : 'blocks.series.failed')}</p>
  </BlockBox>
{:else if shown === null}
  <BlockBox>{''}</BlockBox>
{:else}
  <BlockList {columns} lines={lines.length}>
    <div class="list-line list-heading">
      <span></span>
      <span class="caption">
        {isOn(options, 'title')
          ? seriesTitle(shown, snapshot.series_choice?.round ?? null, t)
          : t('view.driver')}
      </span>
      <span class="caption number">{t('series.total')}</span>
    </div>
    {#each lines as line (line.id)}
      <div class="list-line" class:own={line.own}>
        <span class="place mono">{line.place}</span>
        <span class="name">{line.name}</span>
        <span class="number mono">{line.total}</span>
      </div>
    {/each}
  </BlockList>
{/if}

<style>
  .name {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .own .name,
  .own .place {
    color: var(--accent);
  }
</style>
