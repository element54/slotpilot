<script lang="ts">
  // Data imports, for administrators: the imports made, each to be looked
  // at and taken back, and the dialog that imports the data of another
  // race program step by step (dataImport/).
  import DataTable from './DataTable.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import IconButton from './IconButton.svelte';
  import Notice from './Notice.svelte';
  import ReportTable from './dataImport/ReportTable.svelte';
  import UndoDialog from './dataImport/UndoDialog.svelte';
  import Wizard from './dataImport/Wizard.svelte';
  import type { Api, DataImport } from './lib/api';
  import { sortedKinds } from './lib/dataImport';
  import { importFailureText, noteTexts, periodText } from './lib/dataImportTexts';
  import { ImportWizard } from './lib/dataImportWizard.svelte';
  import { formatNumber, formatWhen } from './lib/format';
  import { localNumber, type Language, type Translate } from './lib/i18n';
  import { ListPage } from './lib/listPage.svelte';
  import { pageUrl, type Editor } from './lib/menu';
  import type { Column } from './lib/table';
  import Import from '@lucide/svelte/icons/import';
  import Undo2 from '@lucide/svelte/icons/undo-2';

  interface Props {
    api: Api;
    t: Translate;
    language: Language;
    /** What is shown instead of the table, as the address names it. */
    editor: Editor | null;
    onopen: (editor: Editor) => void;
    onclose: () => void;
    /** Whether the service waits in setup, so data can be imported and
     * imports taken back; `null` while it is not known yet. */
    inSetup: boolean | null;
    onloginchange: () => void;
  }

  let { api, t, language, editor, onopen, onclose, inSetup, onloginchange }: Props = $props();

  let imports = $state.raw<DataImport[]>([]);
  /** The import asked about before it is taken back. */
  let undoing = $state.raw<DataImport | null>(null);
  let wizard = $state.raw<ImportWizard | null>(null);

  const failed = (reason: unknown) => importFailureText(reason, t, onloginchange);
  const lists = new ListPage(async () => {
    imports = await api.dataImports();
  }, failed);

  // The dialog begins where it was left, and the list is as new as its end.
  $effect(() => {
    if (editor?.kind === 'new') {
      const own = new ImportWizard(api);
      wizard = own;
      return () => own.close();
    }
    wizard = null;
    void lists.refresh();
  });

  const shown = $derived(
    editor?.kind === 'view' ? imports.find((each) => String(each.id) === editor.id) : undefined,
  );

  $effect(() => {
    if (editor?.kind !== 'view' || !lists.loaded || shown) return;
    lists.error = t('table.not_found');
    onclose();
  });

  const period = (made: DataImport) => periodText(t, language, made.from, made.to);
  /** The races an import brought or completed. */
  const racesOf = ({ report }: DataImport) =>
    (report.kinds?.races?.new ?? 0) + (report.kinds?.races?.completed ?? 0);

  const columns = $derived<Column<DataImport>[]>([
    {
      id: 'made_at',
      label: t('data_import.made_at'),
      sort: (made) => made.made_at,
      text: (made) => formatWhen(made.made_at, language),
    },
    { id: 'format', label: t('data_import.format'), sort: (made) => made.format_name },
    { id: 'period', label: t('data_import.period'), sort: period },
    {
      id: 'races',
      label: t('data_import.kind.races'),
      sort: racesOf,
      numeric: true,
    },
    {
      id: 'laps',
      label: t('data_import.races.laps'),
      sort: (made) => made.report.laps ?? 0,
      numeric: true,
    },
    { id: 'made_by', label: t('data_import.made_by'), sort: (made) => made.made_by },
    { id: 'actions', label: '' },
  ]);

  const undoLabel = (made: DataImport) =>
    t('data_import.undo_of', { when: formatWhen(made.made_at, language) });

  function askUndo(made: DataImport) {
    // What was said of another import before.
    lists.notice = null;
    undoing = made;
  }

  async function undone() {
    undoing = null;
    await lists.change();
    lists.notice = t('data_import.undo.done');
    if (editor !== null) onclose();
  }
</script>

{#snippet tools()}
  <button class="primary" disabled={inSetup !== true} onclick={() => onopen({ kind: 'new' })}>
    <Import />{t('data_import.new')}
  </button>
{/snippet}

{#if editor?.kind === 'new'}
  {#if wizard}
    <Wizard {api} {t} {language} {wizard} {inSetup} {onclose} {onloginchange} />
  {/if}
{:else if shown}
  {@const notes = noteTexts(t, shown.report)}
  <Notice notice={lists.message} overEditor />
  <EditorPanel
    {t}
    title={t('data_import.view', { when: formatWhen(shown.made_at, language) })}
    onback={onclose}
  >
    <dl class="facts">
      <dt>{t('data_import.format')}</dt>
      <dd>{shown.format_name}</dd>
      <dt>{t('data_import.period')}</dt>
      <dd>{period(shown)}</dd>
      <dt>{t('data_import.kinds')}</dt>
      <dd>
        {sortedKinds(shown.kinds)
          .map((kind) => t(`data_import.kind.${kind}`))
          .join(', ')}
      </dd>
      {#if shown.made_by}
        <dt>{t('data_import.made_by')}</dt>
        <dd>{shown.made_by}</dd>
      {/if}
      <dt>{t('data_import.zone')}</dt>
      <dd>{shown.zone}</dd>
      {#if shown.backup}
        <dt>{t('data_import.backup')}</dt>
        <dd><a href={pageUrl('backup')}>{shown.backup}</a></dd>
      {/if}
    </dl>
    <ReportTable
      {t}
      {language}
      report={shown.report}
      kinds={shown.kinds}
      label={t('data_import.kinds')}
    />
    {#if (shown.report.laps ?? 0) > 0}
      <p>{t('data_import.summary.laps', { count: localNumber(shown.report.laps ?? 0) })}</p>
    {/if}
    {#if notes.length > 0}
      <h3>{t('data_import.report.notes')}</h3>
      <ul>
        {#each notes as text (text)}
          <li>{text}</li>
        {/each}
      </ul>
    {/if}
    {#if inSetup === false}
      <p class="muted">{t('data_import.not_in_setup')}</p>
    {/if}
    <div class="buttons">
      <button type="button" disabled={inSetup !== true} onclick={() => shown && askUndo(shown)}>
        <Undo2 />{t('data_import.undo')}
      </button>
    </div>
  </EditorPanel>
{:else}
  <Notice notice={lists.message} />
  <section class="list-page">
    <h2>{t('data_import.title')}</h2>
    <p class="hint">{t('data_import.intro')}</p>
    {#if inSetup === false}
      <p class="warning" role="status">{t('data_import.not_in_setup')}</p>
    {/if}
    <DataTable
      rows={imports}
      {columns}
      key={(made) => made.id}
      {t}
      label={t('data_import.title')}
      empty={t('data_import.none')}
      loading={!lists.loaded && lists.error === null}
      toolbar={tools}
      search={false}
      rowOpen={(made) => onopen({ kind: 'view', id: String(made.id) })}
      initialSort={{ column: 'made_at', direction: 'desc' }}
    >
      {#snippet cell(made, column)}
        {#if column.id === 'made_at'}
          <a class="title" href={pageUrl('data_import', { kind: 'view', id: String(made.id) })}>
            {formatWhen(made.made_at, language)}
          </a>
        {:else if column.id === 'format'}
          {made.format_name}
        {:else if column.id === 'period'}
          {period(made)}
        {:else if column.id === 'races'}
          {formatNumber(racesOf(made), language)}
        {:else if column.id === 'laps'}
          {formatNumber(made.report.laps ?? 0, language)}
        {:else if column.id === 'made_by'}
          {made.made_by ?? ''}
        {:else}
          <div class="row-actions">
            <IconButton
              icon={Undo2}
              label={undoLabel(made)}
              disabled={inSetup !== true}
              onclick={() => askUndo(made)}
            />
          </div>
        {/if}
      {/snippet}
    </DataTable>
  </section>
{/if}

{#if undoing}
  <UndoDialog
    {api}
    {t}
    {language}
    of={undoing}
    inSetup={inSetup === true}
    onclose={() => (undoing = null)}
    onundone={undone}
    {onloginchange}
  />
{/if}

<style>
  h3 {
    margin: 4px 0 0;
  }

  ul {
    margin: 0;
    padding-left: 24px;
  }
</style>
