<script lang="ts">
  // Taking a series to another installation and back, below the buttons of
  // its page: its package to download, what is in it, and taking one over.
  import FileArchive from '@lucide/svelte/icons/file-archive';
  import Import from '@lucide/svelte/icons/import';
  import Notice from './Notice.svelte';
  import type { Api, Evening, Series } from './lib/api';
  import type { Translate } from './lib/i18n';
  import { fail, ok, type Outcome } from './lib/notice';
  import { downloadBlob } from './lib/transfer';

  let {
    series,
    days,
    api,
    failed,
    onimport,
    t,
  }: {
    series: Series;
    /** Its race days. */
    days: readonly Evening[];
    api: Api;
    failed: (problem: unknown) => string;
    onimport: () => void;
    t: Translate;
  } = $props();

  let making = $state(false);
  let outcome = $state<Outcome | null>(null);
  const underWay = $derived(days.some((day) => day.status === 'under_way'));

  async function download() {
    making = true;
    outcome = null;
    try {
      const { file, name } = await api.seriesPackage(series.id);
      downloadBlob(name, file);
      outcome = ok(t('series_package.exported', { name }));
    } catch (problem) {
      outcome = fail(failed(problem));
    } finally {
      making = false;
    }
  }
</script>

<div class="package no-print">
  <div class="buttons">
    <button disabled={underWay || making} aria-busy={making} onclick={download}>
      <FileArchive />{t(making ? 'series_package.exporting' : 'series_package.export')}
    </button>
    <button onclick={onimport}><Import />{t('series_package.import')}</button>
  </div>
  <p class="hint">
    {t(underWay ? 'series_package.export_under_way' : 'series_package.export_hint')}
  </p>
</div>
<Notice notice={outcome} />

<style>
  .package {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
  }

  .package > .hint {
    flex: 1 1 20em;
    margin: 0;
  }
</style>
