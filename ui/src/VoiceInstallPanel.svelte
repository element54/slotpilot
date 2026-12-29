<script lang="ts">
  // Installing and removing Piper voices (administrators): the voices in
  // the service's voices folder, the Piper catalogue on the internet in
  // the languages of the UI (the service downloads them), and uploading a
  // model with its config for a service without internet.
  import { formatSize } from './lib/format';
  import { confirmDelete } from './lib/confirm';
  import DataTable from './DataTable.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import FilePicker from './FilePicker.svelte';
  import VoiceDownloadDialog from './VoiceDownloadDialog.svelte';
  import {
    type Api,
    type CatalogVoice,
    type InstalledVoice,
    type VoiceDownload,
    failureText,
  } from './lib/api';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { downloadPercent, languageName, uiCatalog, uploadPair } from './lib/speechSettings';
  import { placesOfVoice, type SpeechEntry } from './lib/speechTable';
  import type { Column } from './lib/table';
  import { poll } from './lib/poll';
  import Download from '@lucide/svelte/icons/download';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Upload from '@lucide/svelte/icons/upload';
  import Notice from './Notice.svelte';
  import { fail, ok, type Outcome } from './lib/notice';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The speech table as it stands, to say which entries a voice is for. */
    entries: SpeechEntry[];
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
    /** Called when voices were installed or removed. */
    onchange: () => void;
  }

  let { api, t, language, entries, onloginchange, onchange }: Props = $props();

  let installed = $state<InstalledVoice[]>([]);
  let download = $state<VoiceDownload | null>(null);
  /** The catalogue; `null` until asked for. */
  let catalog = $state<CatalogVoice[] | null>(null);
  let loadingCatalog = $state(false);
  let files = $state<File[] | null>(null);
  let uploading = $state(false);
  let message = $state<Outcome | null>(null);

  /** The voice whose download the dialog shows; `null`: no dialog. */
  let asked = $state<string | null>(null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  async function refresh() {
    try {
      const reply = await api.installedVoices();
      const wasRunning = download?.state === 'running';
      installed = reply.voices;
      download = reply.download;
      // The service answers again.
      if (asked !== null) message = null;
      if (wasRunning && download?.state === 'done') onchange();
    } catch (error) {
      message = fail(failed(error));
    }
  }
  void refresh();

  // Asks how far a download got while one runs.
  $effect(() => {
    if (download?.state !== 'running') return;
    return poll(refresh, 500, { immediately: false });
  });

  async function loadCatalog() {
    message = null;
    loadingCatalog = true;
    try {
      catalog = uiCatalog(await api.voiceCatalog());
    } catch (error) {
      message = fail(failed(error));
    } finally {
      loadingCatalog = false;
    }
  }

  async function startDownload(voice: CatalogVoice) {
    message = null;
    // A download of the same voice that failed before is not this one.
    download = null;
    asked = voice.id;
    try {
      download = await api.downloadVoice(voice.id);
    } catch (error) {
      message = fail(failed(error));
    }
  }

  async function remove(voice: InstalledVoice) {
    const places = placesOfVoice(entries, voice.id);
    const kept =
      places.length === 0
        ? undefined
        : t('voice_install.delete_kept', {
            count: places.length,
            places: new Intl.ListFormat(language).format(places.map(String)),
          });
    if (!(await confirmDelete(t, voice.id, kept))) return;
    message = null;
    try {
      await api.deleteVoice(voice.id);
      message = ok(t('voice_install.deleted', { voice: voice.id }));
      onchange();
      await refresh();
    } catch (error) {
      message = fail(failed(error));
    }
  }

  const pair = $derived(files === null ? null : uploadPair(files));

  async function upload() {
    if (pair === null) return;
    message = null;
    uploading = true;
    try {
      const voice = await api.uploadVoice(pair.model, pair.config);
      message = ok(t('voice_install.uploaded', { voice: voice.id }));
      files = null;

      onchange();
      await refresh();
    } catch (error) {
      message = fail(failed(error));
    } finally {
      uploading = false;
    }
  }

  const isInstalled = (id: string) => installed.some((voice) => voice.id === id);
  const running = $derived(download?.state === 'running');

  const installedColumns = $derived<Column<InstalledVoice>[]>([
    {
      id: 'language',
      label: t('speech_settings.language'),
      sort: (v) => languageName(v.language, language),
    },
    { id: 'voice', label: t('speech_settings.voice'), sort: (v) => v.id },
    { id: 'size', label: t('voice_install.size'), sort: (v) => v.size_bytes, numeric: true },
    { id: 'actions', label: '' },
  ]);

  const catalogColumns = $derived<Column<CatalogVoice>[]>([
    { id: 'language', label: t('speech_settings.language'), sort: (v) => v.locale || v.language },
    { id: 'voice', label: t('speech_settings.voice'), sort: (v) => v.id },
    { id: 'quality', label: t('voice_install.quality'), sort: (v) => v.quality },
    { id: 'speakers', label: t('voice_install.speakers'), sort: (v) => v.speakers, numeric: true },
    { id: 'size', label: t('voice_install.size'), sort: (v) => v.size_bytes, numeric: true },
    { id: 'actions', label: '' },
  ]);
</script>

{#if asked !== null}
  <VoiceDownloadDialog
    {t}
    {language}
    voice={asked}
    {download}
    error={message !== null && !message.ok ? message.text : null}
    onclose={() => (asked = null)}
  />
{/if}

{#if download !== null}
  <div class="download" role="status">
    {#if download.state === 'running'}
      <span>{t('voice_install.downloading', { voice: download.id })}</span>
      <progress max="100" value={downloadPercent(download)}></progress>
      <span class="muted">
        {formatSize(download.done_bytes, language)} / {formatSize(download.total_bytes, language)}
      </span>
    {:else if download.state === 'done'}
      <p class="success" role="status">{t('voice_install.downloaded', { voice: download.id })}</p>
    {:else}
      <p class="error" role="alert">
        {t(`voice_install.failed.${download.error ?? 'network'}`, { voice: download.id })}
        {#if download.detail}<small class="muted">({download.detail})</small>{/if}
      </p>
    {/if}
  </div>
{/if}

<Notice notice={message} />

<h3 class="subhead">{t('voice_install.installed')}</h3>
<p class="hint">{t('voice_install.folder_hint')}</p>
<DataTable
  rows={installed}
  columns={installedColumns}
  key={(voice) => `${voice.language}:${voice.id}`}
  {t}
  label={t('voice_install.installed')}
  empty={t('voice_install.none_installed')}
>
  {#snippet cell(voice, column)}
    {#if column.id === 'language'}
      {languageName(voice.language, language)}
    {:else if column.id === 'voice'}
      <span class="mono">{voice.id}</span>
    {:else if column.id === 'size'}
      {formatSize(voice.size_bytes, language)}
    {:else}
      <div class="row-actions">
        <DeleteButton label={t('roster.delete')} onclick={() => remove(voice)} />
      </div>
    {/if}
  {/snippet}
</DataTable>

<h3 class="subhead">{t('voice_install.catalog')}</h3>
<p class="hint">{t('voice_install.catalog_hint')}</p>
{#if catalog === null}
  <div>
    <button type="button" onclick={loadCatalog} disabled={loadingCatalog}>
      <RefreshCw />{loadingCatalog ? '…' : t('voice_install.load_catalog')}
    </button>
  </div>
{:else}
  <DataTable
    rows={catalog}
    columns={catalogColumns}
    key={(voice) => voice.id}
    {t}
    label={t('voice_install.catalog')}
    empty={t('voice_install.catalog_empty')}
  >
    {#snippet cell(voice, column)}
      {#if column.id === 'language'}
        {languageName(voice.language, language)}{voice.locale ? ` (${voice.locale})` : ''}
      {:else if column.id === 'voice'}
        <span class="mono">{voice.id}</span>
      {:else if column.id === 'quality'}
        {voice.quality}
      {:else if column.id === 'speakers'}
        {voice.speakers}
      {:else if column.id === 'size'}
        {formatSize(voice.size_bytes, language)}
      {:else if isInstalled(voice.id)}
        <span class="muted">{t('voice_install.is_installed')}</span>
      {:else}
        <div class="row-actions">
          <button type="button" disabled={running} onclick={() => startDownload(voice)}>
            <Download />{t('voice_install.download')}
          </button>
        </div>
      {/if}
    {/snippet}
  </DataTable>
{/if}

<h3 class="subhead">{t('voice_install.upload')}</h3>
<!-- Not a form of its own: the page around it is one. -->
<div class="upload">
  <p class="hint">{t('voice_install.upload_hint')}</p>
  <div>
    <FilePicker
      label={t('voice_install.choose')}
      icon={FolderOpen}
      accept=".onnx,.json"
      multiple
      disabled={uploading}
      chosen={files === null ? null : files.map((file) => file.name).join(', ')}
      onpick={(picked) => (files = picked)}
    />
  </div>
  {#if files !== null && files.length > 0 && pair === null}
    <p class="error" role="alert">{t('voice_install.upload_pair')}</p>
  {/if}
  <div>
    <button type="button" onclick={upload} disabled={pair === null || uploading}>
      <Upload />{uploading ? '…' : t('voice_install.upload_button')}
    </button>
  </div>
</div>

<style>
  .download {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }

  .download p {
    margin: 0;
  }

  progress {
    flex: 1;
    min-width: 160px;
  }

  .upload {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
</style>
