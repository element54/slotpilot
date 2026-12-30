<script lang="ts">
  // The stored plans: what is driven in which order, to take over into a
  // series or a race day, which then has its own copy.
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import DataTable from './DataTable.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import IconButton from './IconButton.svelte';
  import type { EveningTemplate } from './lib/api';
  import type { Translate } from './lib/i18n';
  import type { Editor } from './lib/menu';
  import { planText } from './lib/raceDay';
  import type { Column } from './lib/table';

  let {
    templates,
    raceName,
    mayEdit,
    loading,
    onopen,
    onremove,
    t,
  }: {
    templates: readonly EveningTemplate[];
    raceName: (id: string) => string;
    mayEdit: boolean;
    loading: boolean;
    onopen: (editor: Editor) => void;
    onremove: (template: EveningTemplate) => void;
    t: Translate;
  } = $props();

  const columns = $derived<Column<EveningTemplate>[]>([
    { id: 'name', label: t('evening.name'), sort: (row) => row.name },
    {
      id: 'sections',
      label: t('evening.sections'),
      text: (row) => planText(row.sections, raceName, t),
    },
    { id: 'actions', label: '' },
  ]);
  const edit = (row: EveningTemplate) => onopen({ kind: 'edit', id: String(row.id) });
</script>

{#snippet tools()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <Plus />{t('evening.template_new')}
  </button>
{/snippet}

<p class="hint">{t('race_days.plans_hint')}</p>
<DataTable
  rows={templates}
  {columns}
  key={(row) => row.id}
  {t}
  label={t('race_days.tab.plans')}
  empty={t('evening.templates_none')}
  {loading}
  toolbar={mayEdit ? tools : undefined}
  rowOpen={mayEdit ? edit : undefined}
  search={false}
>
  {#snippet cell(template, column)}
    {#if column.id === 'name'}
      {template.name}
    {:else if column.text}
      {column.text(template)}
    {:else if mayEdit}
      <div class="row-actions">
        <IconButton
          icon={Pencil}
          label={t('evening.template_edit')}
          onclick={() => edit(template)}
        />
        <DeleteButton label={t('evening.template_delete')} onclick={() => onremove(template)} />
      </div>
    {/if}
  {/snippet}
</DataTable>
