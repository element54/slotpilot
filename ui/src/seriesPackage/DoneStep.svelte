<script lang="ts">
  // What came of an import: what was taken over, and the backup made before.
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import type { SeriesPackageImported } from '../lib/api';
  import type { Translate } from '../lib/i18n';
  import { nothingToDo, sumsDone } from '../lib/seriesPackage';
  import { noteText, sumsText } from '../lib/seriesPackageTexts';

  let {
    t,
    done,
    onseries,
  }: { t: Translate; done: SeriesPackageImported; onseries: (id: number) => void } = $props();

  const sums = $derived(sumsDone(done.counts));
</script>

<p class="success" role="status">
  <strong>{t('series_package.done')}: {done.series.name}.</strong>
  {nothingToDo(sums) ? t('series_package.nothing') : `${sumsText(t, sums)}.`}
</p>
{#each done.notes as note, index (index)}
  <p class="hint">{noteText(t, note)}</p>
{/each}
<p>{t('series_package.backup', { name: done.backup })}</p>
<div class="buttons">
  <button type="button" class="primary" onclick={() => onseries(done.series.id)}>
    {t('series_package.to_series')}<ArrowRight />
  </button>
</div>

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .primary > :global(svg.lucide) {
    margin-inline: 0.4em 0;
  }
</style>
