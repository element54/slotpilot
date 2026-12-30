<script lang="ts">
  // Marks a result not driven here. One brought by a data import leads
  // administrators, who may see the imports, to that; one from a series
  // package or a result file came with none.
  import type { Role } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { pageUrl } from './lib/menu';
  import { can } from './lib/permissions';

  interface Props {
    /** Of a result driven here nothing is shown. */
    result: { imported?: boolean; data_import?: number | null };
    role: Role | null;
    t: (key: MessageKey, params?: Params) => string;
  }

  let { result, role, t }: Props = $props();

  /** The import's number. */
  const number = $derived(result.data_import ?? null);
</script>

{#if number !== null && can(role, 'import_data')}
  <a
    class="tag"
    href={pageUrl('data_import', { kind: 'view', id: String(number) })}
    title={t('data_import.marked_link')}
    aria-label={t('data_import.marked_link')}
  >
    {t('data_import.marked')}
  </a>
{:else if number !== null || result.imported}
  <span class="tag">{t('data_import.marked')}</span>
{/if}
