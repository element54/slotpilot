<script lang="ts">
  // Marks a result brought by a data import; for administrators, who may
  // see the imports, it leads to the one the result came with.
  import type { Role } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { pageUrl } from './lib/menu';
  import { can } from './lib/permissions';

  interface Props {
    /** The import's number, as the result has it (`data_import`). */
    number: number;
    role: Role | null;
    t: (key: MessageKey, params?: Params) => string;
  }

  let { number, role, t }: Props = $props();
</script>

{#if can(role, 'import_data')}
  <a
    class="tag"
    href={pageUrl('data_import', { kind: 'view', id: String(number) })}
    title={t('data_import.marked_link')}
    aria-label={t('data_import.marked_link')}
  >
    {t('data_import.marked')}
  </a>
{:else}
  <span class="tag">{t('data_import.marked')}</span>
{/if}
