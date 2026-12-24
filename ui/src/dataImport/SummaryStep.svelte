<script lang="ts">
  // The last step of a data import: what it will do, the import itself with
  // its progress, and what came of it.
  import type { SourceFormat } from '../lib/api';
  import { changesNothing, reportRows, sortedKinds } from '../lib/dataImport';
  import { noteTexts, periodText } from '../lib/dataImportTexts';
  import type { ImportWizard } from '../lib/dataImportWizard.svelte';
  import { localNumber, type Language, type Translate } from '../lib/i18n';
  import { pageUrl } from '../lib/menu';
  import ImportProgress from './ImportProgress.svelte';
  import ReportTable from './ReportTable.svelte';

  let {
    t,
    language,
    wizard,
    onclose,
    onagain,
  }: {
    t: Translate;
    language: Language;
    wizard: ImportWizard;
    /** Done with the import made. */
    onclose: () => void;
    /** On with another format of the same source. */
    onagain: (format: SourceFormat) => void;
  } = $props();

  const report = $derived(wizard.made?.report ?? wizard.preview?.report ?? null);
  const notes = $derived(report ? noteTexts(t, report) : []);
  const also = $derived(wizard.formats?.find((format) => format.id === wizard.draft.also));
</script>

{#snippet numbers()}
  {#if report}
    <ReportTable
      {t}
      {language}
      {report}
      kinds={reportRows(report).map(({ kind }) => kind)}
      stale={wizard.previewing}
      label={t('data_import.summary.title')}
    />
    {#if (report.laps ?? 0) > 0}
      <p>{t('data_import.summary.laps', { count: localNumber(report.laps ?? 0) })}</p>
    {/if}
  {/if}
  {#if notes.length > 0}
    <h3>{t('data_import.report.notes')}</h3>
    <ul>
      {#each notes as text (text)}
        <li>{text}</li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#if wizard.progress}
  <ImportProgress
    {t}
    {language}
    progress={wizard.progress}
    label={t('data_import.summary.running')}
  />
  <p class="hint">{t('data_import.summary.goes_on')}</p>
{:else if wizard.made}
  <p class="success" role="status">
    <strong>{t('data_import.done.title')}.</strong>
    {t('data_import.done.text')}
  </p>
  {@render numbers()}
  {#if also}
    <p>{t('data_import.source.also', { name: also.name })}</p>
  {/if}
  <p class="links">
    <a href={pageUrl('results')}>{t('data_import.done.results')}</a>
    <a href={pageUrl('lap_log')}>{t('data_import.done.lap_log')}</a>
    <a href={pageUrl('data_import', { kind: 'view', id: String(wizard.made.id) })}>
      {t('data_import.done.view')}
    </a>
  </p>
  <div class="buttons">
    {#if also}
      <button type="button" class="primary" onclick={() => onagain(also)}>
        {t('data_import.done.also', { name: also.name })}
      </button>
    {/if}
    <button type="button" class:primary={!also} onclick={onclose}>
      {t('data_import.done.close')}
    </button>
  </div>
{:else}
  {#if wizard.lost}
    <p class="error" role="alert">{t('data_import.summary.lost')}</p>
  {/if}
  <h3>{t('data_import.summary.title')}</h3>
  <p>
    {wizard.format?.name} · {wizard.draft.sent} ·
    {periodText(t, language, wizard.draft.from, wizard.draft.to)}
  </p>
  {#if wizard.format?.preview === false}
    <p>
      {t('data_import.summary.blind')}
      {sortedKinds(wizard.draft.kinds)
        .map((kind) => t(`data_import.kind.${kind}`))
        .join(', ')}
    </p>
  {:else if report === null}
    <p class="muted" role="status">
      {wizard.previewing ? t('data_import.choice.updating') : ''}
    </p>
  {:else}
    {#if changesNothing(report) && !wizard.previewing}
      <p class="warning">{t('data_import.summary.nothing')}</p>
    {/if}
    {@render numbers()}
  {/if}
  <p class="hint">{t('data_import.summary.backup')}</p>
{/if}

<style>
  h3 {
    margin: 4px 0 0;
  }

  ul {
    margin: 0;
    padding-left: 24px;
  }

  p,
  li {
    overflow-wrap: anywhere;
  }

  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 20px;
  }
</style>
