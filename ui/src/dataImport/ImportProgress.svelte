<script lang="ts">
  // How far an import, or taking one back, got: first a backup is written,
  // which has no measure, then results are counted.
  import type { DataImportProgress } from '../lib/api';
  import { formatNumber } from '../lib/format';
  import type { Language, Translate } from '../lib/i18n';

  let {
    t,
    language,
    progress,
    label,
  }: { t: Translate; language: Language; progress: DataImportProgress; label: string } = $props();

  const percent = $derived(Math.floor((progress.done / Math.max(progress.total, 1)) * 100));
</script>

{#if progress.total > 0}
  <div>
    <progress max="100" value={percent} aria-label={label}></progress>
    <p class="progress-amount">
      <span>{label}</span>
      <span class="muted">{formatNumber(percent, language)} %</span>
    </p>
  </div>
{:else}
  <progress aria-label={label}></progress>
  <p class="muted" role="status">{t('data_import.summary.backing_up')}</p>
{/if}
