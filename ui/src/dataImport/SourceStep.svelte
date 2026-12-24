<script lang="ts">
  // The second step of a data import: a folder, single files or a ZIP
  // archive, of which only what the format needs is sent, and what the
  // service found in it.
  import FilePicker from '../FilePicker.svelte';
  import type { SourceFormat } from '../lib/api';
  import type { SourceFolder } from '../lib/dataImport';
  import type { ImportWizard } from '../lib/dataImportWizard.svelte';
  import { canPickFolders } from '../lib/files';
  import { formatNumber, formatSize } from '../lib/format';
  import type { Language, Translate } from '../lib/i18n';
  import { limitParams } from '../lib/limits';
  import FileArchive from '@lucide/svelte/icons/file-archive';
  import Files from '@lucide/svelte/icons/files';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import Upload from '@lucide/svelte/icons/upload';
  import X from '@lucide/svelte/icons/x';

  let { t, language, wizard }: { t: Translate; language: Language; wizard: ImportWizard } =
    $props();

  const id = $props.id();
  const busy = $derived(wizard.sending !== null || wizard.reading);
  const check = $derived(wizard.check);
  const folders = $derived(check?.kind === 'folders' ? check.folders : []);
  /** The folder chosen of several; the one with most files at first. */
  let folder = $state.raw<SourceFolder | null>(null);
  const chosenFolder = $derived(folders.find((each) => each === folder) ?? folders[0]);
  const also = $derived(wizard.formats?.find((format) => format.id === wizard.draft.also));

  /** Takes the files picked and sends them at once if there is nothing
   * left to ask. */
  function pick(files: File[]) {
    folder = null;
    wizard.pick(files);
    const found = wizard.check;
    if (found?.kind === 'archive' || (found?.kind === 'folders' && found.folders.length === 1)) {
      void wizard.send();
    }
  }

  async function switchTo(format: SourceFormat) {
    await wizard.setFormat(format);
    if (wizard.draft.upload === null) pick([...wizard.files]);
  }
</script>

<p class="hint">
  {t('data_import.source.hint')}
  {t('data_import.format.folder')} <code>{wizard.format?.folder}</code>.
</p>
{#if wizard.expired}
  <p class="error" role="alert">{t('data_import.source.expired', limitParams)}</p>
{/if}

<div class="buttons">
  {#if canPickFolders()}
    <FilePicker
      label={t('data_import.source.folder')}
      icon={FolderOpen}
      accept=""
      folder
      multiple
      disabled={busy}
      onpick={pick}
    />
  {/if}
  <FilePicker
    label={t('data_import.source.files')}
    icon={Files}
    accept=""
    multiple
    disabled={busy}
    onpick={pick}
  />
  <FilePicker
    label={t('data_import.source.zip')}
    icon={FileArchive}
    accept="application/zip,.zip"
    disabled={busy}
    onpick={pick}
  />
</div>
<p class="hint">{t('data_import.source.limits', limitParams)}</p>

{#if wizard.sending}
  {@const { done, total } = wizard.sending}
  {@const percent = total > 0 ? Math.floor((done / total) * 100) : 100}
  <div>
    <progress max="100" value={percent} aria-label={t('data_import.source.sending')}></progress>
    <p class="progress-amount">
      <span>{formatNumber(percent, language)} %</span>
      <span class="muted">{formatSize(done, language)} / {formatSize(total, language)}</span>
    </p>
  </div>
  <div class="buttons">
    <button type="button" onclick={() => wizard.cancelSending()}>
      <X />{t('data_import.source.cancel')}
    </button>
  </div>
{:else if wizard.reading}
  <p class="muted" role="status">{t('data_import.source.reading')}</p>
{:else if wizard.draft.upload !== null}
  {#if wizard.fit}
    <p class="success" role="status">
      {t('data_import.source.ready', { sent: wizard.draft.sent })}
    </p>
    {#if wizard.fit.missing.length > 0}
      <p class="warning">
        {t('data_import.source.missing', { files: wizard.fit.missing.join(', ') })}
      </p>
    {/if}
    {#if also}
      <p>{t('data_import.source.also', { name: also.name })}</p>
    {/if}
  {:else if wizard.fitsInstead.length > 0}
    {@render others(wizard.fitsInstead)}
  {:else}
    <p class="error" role="alert">{t('data_import.source.nothing')}</p>
  {/if}
{:else if check?.kind === 'too_large'}
  <p class="error" role="alert">{t('data_import.source.too_large', limitParams)}</p>
{:else if check?.kind === 'nothing'}
  <p class="error" role="alert">{t('data_import.source.nothing')}</p>
{:else if check?.kind === 'other'}
  {@render others(check.formats)}
{:else if check !== null}
  {#if folders.length > 1}
    <fieldset>
      <legend>{t('data_import.source.several')}</legend>
      {#each folders as each (each.folder)}
        <label class="check">
          <input
            type="radio"
            name={id}
            checked={each === chosenFolder}
            onchange={() => (folder = each)}
          />
          <span class="folder">
            {each.folder || t('data_import.source.no_folder')}
            <small class="muted">
              {t('data_import.source.folder_files', {
                count: each.files.length,
                size: formatSize(each.bytes, language),
              })}
            </small>
          </span>
        </label>
      {/each}
    </fieldset>
  {/if}
  <div class="buttons">
    <button type="button" class="primary" onclick={() => void wizard.send(chosenFolder)}>
      <Upload />{t('data_import.source.send')}
    </button>
  </div>
{/if}

{#snippet others(formats: readonly SourceFormat[])}
  <p class="error" role="alert">{t('data_import.source.other')}</p>
  <div class="buttons">
    {#each formats as format (format.id)}
      <button type="button" class="primary" onclick={() => void switchTo(format)}>
        {t('data_import.source.switch', { name: format.name })}
      </button>
    {/each}
  </div>
{/snippet}

<style>
  .success,
  .folder {
    overflow-wrap: anywhere;
  }
</style>
