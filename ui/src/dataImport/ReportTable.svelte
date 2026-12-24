<script lang="ts">
  // What an import did or would do: per kind how many are new, completed
  // and there already; with `onkind` each kind can be left out.
  import type { DataImportKind, DataImportReport, DataImportStatus } from '../lib/api';
  import { sortedKinds } from '../lib/dataImport';
  import { formatNumber } from '../lib/format';
  import type { Language, Translate } from '../lib/i18n';

  let {
    t,
    language,
    report,
    kinds,
    chosen,
    onkind,
    stale = false,
    label,
  }: {
    t: Translate;
    language: Language;
    report: DataImportReport | null;
    /** The kinds shown, also those the report has nothing of. */
    kinds: readonly DataImportKind[];
    chosen?: readonly DataImportKind[];
    onkind?: (kind: DataImportKind, on: boolean) => void;
    /** The numbers are being counted anew. */
    stale?: boolean;
    label: string;
  } = $props();

  const always = ['new', 'completed', 'there'] as const;
  /** Only there if something of it was changed or deleted here. */
  const sometimes = ['changed', 'deleted', 'removed'] as const;
  const columns = $derived<DataImportStatus[]>([
    ...always,
    ...sometimes.filter((status) =>
      Object.values(report?.kinds ?? {}).some((tally) => (tally[status] ?? 0) > 0),
    ),
  ]);

  function shown(kind: DataImportKind, status: DataImportStatus): string {
    if (report === null || (chosen && !chosen.includes(kind))) return '–';
    return formatNumber(report.kinds?.[kind]?.[status] ?? 0, language);
  }
</script>

<div class="table-frame compact">
  <table aria-label={label} class:stale aria-busy={stale}>
    <thead>
      <tr>
        <th scope="col">{t('data_import.choice.kind')}</th>
        {#each columns as status (status)}
          <th scope="col" class="num">{t(`data_import.status.${status}`)}</th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each sortedKinds(kinds) as kind (kind)}
        <tr>
          <th scope="row">
            {#if onkind}
              <label class="check">
                <input
                  type="checkbox"
                  checked={chosen?.includes(kind)}
                  onchange={(event) => onkind(kind, event.currentTarget.checked)}
                />
                <span>{t(`data_import.kind.${kind}`)}</span>
              </label>
            {:else}
              {t(`data_import.kind.${kind}`)}
            {/if}
          </th>
          {#each columns as status (status)}
            <td class="num">{shown(kind, status)}</td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</div>
{#if columns.includes('changed') || columns.includes('deleted')}
  <p class="hint">{t('data_import.status_help')}</p>
{/if}

<style>
  .stale td {
    opacity: 0.5;
  }

  tbody th {
    color: var(--fg);
    font-weight: 400;
    white-space: normal;
  }

  tbody th label.check {
    color: inherit;
    font-weight: inherit;
  }
</style>
