<script lang="ts">
  // The series of the Series tab: those open, or those closed.
  import Eye from '@lucide/svelte/icons/eye';
  import Import from '@lucide/svelte/icons/import';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import DataTable from './DataTable.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import IconButton from './IconButton.svelte';
  import type { Series } from './lib/api';
  import type { Translate } from './lib/i18n';
  import { seriesUrl } from './lib/menu';
  import type { Editor } from './lib/menu';
  import { ANY_SERIES } from './lib/seriesPackage';
  import type { Column } from './lib/table';

  let {
    rows,
    mayEdit,
    label,
    empty,
    loading = false,
    withNew = false,
    onopen,
    onremove,
    t,
  }: {
    rows: readonly Series[];
    mayEdit: boolean;
    label: string;
    empty: string;
    loading?: boolean;
    /** With the buttons for a new one and for one another track wrote. */
    withNew?: boolean;
    onopen: (editor: Editor) => void;
    onremove: (series: Series) => void;
    t: Translate;
  } = $props();

  const view = (series: Series) => onopen({ kind: 'view', id: String(series.id) });
  const columns = $derived<Column<Series>[]>([
    { id: 'name', label: t('series.name'), sort: (row) => row.name },
    { id: 'kind', label: t('series.kind'), text: (row) => t(`series.kind.${row.kind}`) },
    {
      id: 'rounds',
      label: t('series.rounds'),
      numeric: true,
      text: (row) =>
        t('series.rounds_driven', {
          driven: row.rounds.filter((round) => round.race !== null).length,
          planned: row.rounds.length,
        }),
    },
    { id: 'actions', label: '' },
  ]);
</script>

{#snippet tools()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <Plus />{t('series.new')}
  </button>
  <button onclick={() => onopen({ kind: 'import', id: ANY_SERIES })}>
    <Import />{t('series_package.import')}
  </button>
{/snippet}

<DataTable
  {rows}
  {columns}
  key={(row) => row.id}
  {t}
  {label}
  {empty}
  {loading}
  toolbar={withNew && mayEdit ? tools : undefined}
  rowOpen={view}
  search={false}
>
  {#snippet cell(series, column)}
    {#if column.id === 'name'}
      <a
        class="title"
        href={seriesUrl(series.id)}
        onclick={(event) => {
          event.preventDefault();
          view(series);
        }}
      >
        {series.name}
      </a>
    {:else if column.text}
      {column.text(series)}
    {:else}
      <div class="row-actions">
        <IconButton icon={Eye} label={t('series.open')} onclick={() => view(series)} />
        {#if mayEdit && !series.closed}
          <IconButton
            icon={Pencil}
            label={t('series.edit')}
            onclick={() => onopen({ kind: 'edit', id: String(series.id) })}
          />
        {/if}
        {#if mayEdit}
          <DeleteButton label={t('series.delete')} onclick={() => onremove(series)} />
        {/if}
      </div>
    {/if}
  {/snippet}
</DataTable>
