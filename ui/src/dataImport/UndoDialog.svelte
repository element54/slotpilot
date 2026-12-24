<script lang="ts">
  // Asks before an import is taken back: what goes, what stays and why, and
  // what is lost; then does it.
  import Modal from '../Modal.svelte';
  import type { Api, DataImport, DataImportProgress, DataImportReport } from '../lib/api';
  import { reportRows } from '../lib/dataImport';
  import { importFailureText } from '../lib/dataImportTexts';
  import { formatWhen } from '../lib/format';
  import { localNumber, type Language, type Translate } from '../lib/i18n';
  import { poll } from '../lib/poll';
  import Undo2 from '@lucide/svelte/icons/undo-2';
  import ImportProgress from './ImportProgress.svelte';

  let {
    api,
    t,
    language,
    of,
    inSetup,
    onclose,
    onundone,
    onloginchange,
  }: {
    api: Api;
    t: Translate;
    language: Language;
    /** The import to take back. */
    of: DataImport;
    inSetup: boolean;
    onclose: () => void;
    onundone: () => void;
    onloginchange: () => void;
  } = $props();

  let report = $state.raw<DataImportReport | null>(null);
  let progress = $state.raw<DataImportProgress | null>(null);
  let error = $state<string | null>(null);
  let cancel = $state<HTMLButtonElement>();

  const failed = (reason: unknown) => (error = importFailureText(reason, t, onloginchange));

  // svelte-ignore state_referenced_locally
  api.previewUndoDataImport(of.id).then((found) => (report = found), failed);

  const rows = $derived(report ? reportRows(report) : []);
  const removed = $derived(rows.filter(({ tally }) => (tally.removed ?? 0) > 0));
  /** What another import brought too, by kind. */
  const restored = $derived(
    rows
      .filter(({ tally }) => (tally.completed ?? 0) > 0)
      .map(({ kind, tally }) =>
        t('data_import.undo.item', {
          kind: t(`data_import.kind.${kind}`),
          count: localNumber(tally.completed ?? 0),
        }),
      ),
  );
  /** The races corrected, penalised or put into a series here. */
  const changed = $derived(rows.reduce((total, { tally }) => total + (tally.changed ?? 0), 0));
  const lapsGone = $derived(Math.max(-(report?.laps ?? 0), 0));
  const kept = $derived(report?.kept ?? []);

  $effect(() => {
    if (progress === null) return;
    return poll(
      async () => {
        const now = await api.dataImportProgress();
        if (progress !== null && now.running) progress = now;
      },
      500,
      { immediately: false },
    );
  });

  async function undo() {
    error = null;
    progress = { running: true, done: 0, total: 0 };
    try {
      await api.undoDataImport(of.id);
      onundone();
    } catch (reason) {
      failed(reason);
    } finally {
      progress = null;
    }
  }
</script>

<Modal
  title={t('data_import.undo.title')}
  onclose={() => progress === null && onclose()}
  initialFocus={() => cancel}
>
  <p>{of.format_name}, {formatWhen(of.made_at, language)}</p>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if progress}
    <ImportProgress {t} {language} {progress} label={t('data_import.summary.undoing')} />
  {:else if report === null}
    {#if error === null}<p class="muted" role="status">{t('data_import.undo.loading')}</p>{/if}
  {:else}
    <h3>{t('data_import.undo.goes')}</h3>
    {#if removed.length === 0 && lapsGone === 0}
      <p>{t('data_import.undo.goes_nothing')}</p>
    {:else}
      <ul>
        {#each removed as { kind, tally } (kind)}
          <li>
            {t('data_import.undo.item', {
              kind: t(`data_import.kind.${kind}`),
              count: localNumber(tally.removed ?? 0),
            })}
          </li>
        {/each}
        {#if lapsGone > 0}
          <li>{t('data_import.undo.laps', { count: localNumber(lapsGone) })}</li>
        {/if}
      </ul>
    {/if}
    {#if restored.length > 0}
      <p>{t('data_import.undo.completed', { what: restored.join(' · ') })}</p>
    {/if}
    {#if changed > 0}
      <p class="warning">
        {t('data_import.undo.changed', { count: localNumber(changed) })}
      </p>
    {/if}
    {#if kept.length > 0}
      <h3>{t('data_import.undo.stays')}</h3>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <ul class="kept" tabindex="0" aria-label={t('data_import.undo.stays')}>
        {#each kept as { kind, name, because }, index (index)}
          <li>
            {t(because === 'used' ? 'data_import.undo.used' : 'data_import.undo.kept_changed', {
              name,
              kind: t(`data_import.kind.${kind}`),
            })}
          </li>
        {/each}
      </ul>
    {/if}
    <p class="hint">{t('data_import.undo.mapping')} {t('data_import.summary.backup')}</p>
    {#if !inSetup}
      <p class="muted">{t('data_import.not_in_setup')}</p>
    {/if}
  {/if}
  <div class="buttons">
    <button type="button" bind:this={cancel} disabled={progress !== null} onclick={onclose}>
      {t('action.cancel')}
    </button>
    <button
      type="button"
      class="danger"
      disabled={report === null || progress !== null || !inSetup}
      onclick={undo}
    >
      <Undo2 />{t('data_import.undo.confirm')}
    </button>
  </div>
</Modal>

<style>
  h3,
  p {
    margin: 0;
  }

  ul {
    margin: 0;
    padding-left: 24px;
  }

  .kept {
    max-height: 200px;
    overflow-y: auto;
  }

  li {
    overflow-wrap: anywhere;
  }
</style>
