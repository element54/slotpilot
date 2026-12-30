<script lang="ts">
  // The first step: the package, chosen or dropped, and how far it got.
  import Upload from '@lucide/svelte/icons/upload';
  import X from '@lucide/svelte/icons/x';
  import FilePicker from '../FilePicker.svelte';
  import { formatNumber, formatSize } from '../lib/format';
  import type { Language, Translate } from '../lib/i18n';
  import type { PackageImport } from '../lib/seriesPackageImport.svelte';

  let {
    t,
    language,
    work,
    enabled,
  }: { t: Translate; language: Language; work: PackageImport; enabled: boolean } = $props();

  let over = $state(false);
  const busy = $derived(work.sending !== null);

  function dropped(event: DragEvent) {
    event.preventDefault();
    over = false;
    const file = event.dataTransfer?.files[0];
    if (file && enabled && !busy) void work.send(file);
  }
</script>

<p class="hint">{t('series_package.file.hint')}</p>
<div
  class="drop"
  class:over
  role="group"
  aria-label={t('series_package.step.file')}
  ondragover={(event) => {
    event.preventDefault();
    over = enabled && !busy;
  }}
  ondragleave={() => (over = false)}
  ondrop={dropped}
>
  {#if work.sending}
    {@const { done, total } = work.sending}
    {@const percent = total > 0 ? Math.floor((done / total) * 100) : 100}
    {#if work.reading}
      <progress aria-label={t('series_package.file.reading')}></progress>
      <p class="muted" role="status">{t('series_package.file.reading')}</p>
    {:else}
      <progress max="100" value={percent} aria-label={t('series_package.file.sending')}></progress>
      <p class="progress-amount">
        <span>{formatNumber(percent, language)} %</span>
        <span class="muted">{formatSize(done, language)} / {formatSize(total, language)}</span>
      </p>
    {/if}
    <button type="button" onclick={() => work.cancelSending()}>
      <X />{t('action.cancel')}
    </button>
  {:else}
    {#if work.upload !== null}<p class="name">{work.file}</p>{/if}
    <FilePicker
      label={t(work.upload === null ? 'series_package.file.choose' : 'series_package.file.other')}
      icon={Upload}
      accept="application/zip,.zip"
      disabled={!enabled}
      onpick={(files) => void work.send(files[0])}
    />
    <p class="muted mouse">{t('series_package.file.drop')}</p>
  {/if}
</div>

<style>
  .drop {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    max-width: 640px;
    box-sizing: border-box;
    padding: 24px 16px;
    border: 2px dashed var(--border);
    border-radius: 10px;
  }

  .drop.over {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }

  .drop > p {
    margin: 0;
  }

  .drop > .progress-amount {
    align-self: stretch;
  }

  .name {
    overflow-wrap: anywhere;
    font-weight: 600;
  }

  /* Nothing is dropped with a finger. */
  @media (pointer: coarse) and (hover: none) {
    .mouse {
      display: none;
    }
  }
</style>
