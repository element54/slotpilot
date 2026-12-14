<script lang="ts">
  // How the download of a Piper voice goes, from the click until it is
  // installed or failed. The service downloads, so closing the dialog does
  // not stop it.
  import type { VoiceDownload } from './lib/api';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { downloadPercent, downloadStep, formatSize } from './lib/speechSettings';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The id of the voice asked for. */
    voice: string;
    /** The service's download, maybe still the one before. */
    download: VoiceDownload | null;
    /** Why the service did not start it or cannot be asked. */
    error: string | null;
    onclose: () => void;
  }

  let { t, language, voice, download, error, onclose }: Props = $props();

  const step = $derived(downloadStep(voice, download));
  const going = $derived(error === null && (step === 'starting' || step === 'running'));

  let dialog: HTMLDialogElement;

  $effect(() => dialog.showModal());
</script>

<!-- Keys stay in the dialog: Escape closes it and is no pause shortcut. -->
<dialog
  bind:this={dialog}
  class="modal"
  aria-labelledby="voice-download-title"
  oncancel={(event) => {
    event.preventDefault();
    onclose();
  }}
  onkeydown={(event) => event.stopPropagation()}
>
  <h2 id="voice-download-title">{t('voice_install.dialog_title')}</h2>
  <p class="mono">{voice}</p>
  {#if error !== null}
    <p class="error" role="alert">{error}</p>
  {:else if step === 'done'}
    <p class="success" role="status">{t('voice_install.downloaded', { voice })}</p>
  {:else if step === 'failed' && download !== null}
    <p class="error" role="alert">
      {t(`voice_install.failed.${download.error ?? 'network'}`, { voice })}
      {#if download.detail}<small class="muted">({download.detail})</small>{/if}
    </p>
  {:else if step === 'running' && download !== null}
    <progress max="100" value={downloadPercent(download)} aria-labelledby="voice-download-title"
    ></progress>
    <p class="amount">
      <span>{downloadPercent(download)} %</span>
      <span class="muted">
        {formatSize(download.done_bytes, language)} / {formatSize(download.total_bytes, language)}
      </span>
    </p>
  {:else}
    <progress aria-labelledby="voice-download-title"></progress>
    <p class="muted" role="status">{t('voice_install.starting')}</p>
  {/if}
  {#if going}
    <p class="muted">{t('voice_install.background_hint')}</p>
  {/if}
  <div class="buttons">
    <button type="button" class:primary={!going} onclick={onclose}>
      {t(going ? 'voice_install.to_background' : 'action.close')}
    </button>
  </div>
</dialog>

<style>
  h2 {
    margin: 0 0 8px;
  }

  progress {
    width: 100%;
  }

  .mono {
    overflow-wrap: anywhere;
  }

  .amount {
    display: flex;
    justify-content: space-between;
    font-variant-numeric: tabular-nums;
  }
</style>
