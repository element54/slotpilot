<script lang="ts">
  // The firmware tab of an OSRP device's page: an image checked and handed
  // over as an update, over USB only; the page itself follows the update
  // (FirmwareUpdateStatus.svelte), as the device is gone meanwhile. Shown only for a device that can be updated; nothing changes
  // while a run is under way.
  import FilePicker from './FilePicker.svelte';
  import HelpTip from './HelpTip.svelte';
  import { type Api, type ControllerDevice, type FirmwareCheck, failureText } from './lib/api';
  import { confirmDialog } from './lib/confirm';
  import { Latest } from './lib/latest';
  import {
    showsFirmware,
    takesUpdate,
    updatesHere,
    versionFromFileName,
  } from './lib/controllerPage';
  import type { MessageKey, Params } from './lib/i18n';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import Upload from '@lucide/svelte/icons/upload';
  import Notice from './Notice.svelte';
  import { fail, type Outcome } from './lib/notice';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    device: ControllerDevice;
    /** The device shown (its link); `null`: the track profile's main device. */
    chosen?: string | null;
    /** Whether anything may change now: no run, no countdown. */
    mayChange: boolean;
    /** Whether an update runs, of whichever device. */
    running: boolean;
    /** Begins the update with the image; fails if the service refuses. */
    onupdate: (image: File, version: string | null) => Promise<void>;
    onloginchange: () => void;
  }

  let {
    api,
    t,
    device,
    chosen = null,
    mayChange,
    running,
    onupdate,
    onloginchange,
  }: Props = $props();

  let message = $state<Outcome | null>(null);
  let busy = $state(false);
  let image = $state<File | null>(null);
  let check = $state<FirmwareCheck | null>(null);

  const serial = $derived(updatesHere(device));
  const version = $derived(
    check?.image.version ?? (image ? versionFromFileName(image.name) : null),
  );

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  /** The checks asked for: only the answer for the image chosen last
   * counts, as an earlier one's may come after it. */
  const checks = new Latest();

  async function chooseImage(file: File) {
    image = file;
    check = null;
    message = null;
    const latest = checks.begin();
    if (!image) return;
    try {
      const checked = await api.checkFirmware(image, chosen);
      if (latest()) check = checked;
    } catch (problem) {
      if (latest()) message = fail(failed(problem));
    }
  }

  async function startUpdate() {
    if (!image || !check) return;
    const sure = await confirmDialog(
      t,
      t('controller_page.firmware.confirm', {
        from: device.firmware,
        to: version ?? image.name,
      }),
    );
    if (!sure) return;
    busy = true;
    message = null;
    try {
      await onupdate(image, version);
    } catch (problem) {
      message = fail(failed(problem));
    } finally {
      busy = false;
    }
  }

  const kib = (bytes: number) => `${Math.ceil(bytes / 1024)} KiB`;
</script>

{#if showsFirmware(device)}
  <section>
    {#if device.update_max !== null}
      <p class="hint">
        {t('controller_page.firmware.hint', {
          now: device.firmware,
          max: kib(device.update_max),
        })}<HelpTip {t} text={t('controller_page.firmware.trial_hint')} />
      </p>
      {#if !serial}
        <p class="hint">{t('controller_page.firmware.needs_usb')}</p>
      {/if}
      {#if device.trial}
        <p class="hint">{t('api_error.firmware_on_trial')}</p>
      {/if}
      {#if device.foreign_cfg}
        <p class="hint">{t('api_error.foreign_configuration')}</p>
      {/if}
      <div>
        <FilePicker
          label={t('controller_page.firmware.choose')}
          icon={FolderOpen}
          accept=".bin,application/octet-stream"
          disabled={!serial}
          chosen={image?.name ?? null}
          onpick={(files) => void chooseImage(files[0])}
        />
      </div>
      {#if check}
        <dl class="facts">
          <dt>{t('controller_page.firmware.size')}</dt>
          <dd>
            {kib(check.size)}{#if check.max !== null}&nbsp;/ {kib(check.max)}{/if}
          </dd>
          <dt>{t('controller_page.firmware.versions')}</dt>
          <dd>{check.firmware} → {version ?? '–'}</dd>
          {#if check.image.project}
            <dt>{t('controller_page.firmware.project')}</dt>
            <dd>{check.image.project}</dd>
          {/if}
          {#if check.image.chip}
            <dt>{t('controller_page.firmware.chip')}</dt>
            <dd>{check.image.chip} ({check.board})</dd>
          {/if}
          {#if check.image.board}
            <dt>{t('controller_page.firmware.board')}</dt>
            <dd>{check.image.board}</dd>
          {/if}
        </dl>
        {#if !check.fits}
          <p class="error" role="alert">{t('api_error.image_too_large')}</p>
        {/if}
        {#if check.image.old_osrp}
          <p class="error" role="alert">{t('api_error.old_osrp_image')}</p>
        {/if}
        {#if check.image.update_image === false}
          <p class="error" role="alert">{t('api_error.not_update_image')}</p>
        {/if}
        {#if check.board_matches === false && check.image.board}
          <p class="error" role="alert">
            {t('controller_page.firmware.wrong_board', {
              image: check.image.board,
              board: check.board,
            })}
          </p>
        {:else if check.board_matches === false}
          <p class="error" role="alert">
            {t('controller_page.firmware.other_board', {
              chip: check.image.chip ?? '',
              board: check.board,
            })}
          </p>
        {:else if check.board_matches === null}
          <p class="hint">{t('controller_page.firmware.board_unknown')}</p>
        {/if}
        <div class="buttons">
          <button
            type="button"
            class="primary"
            disabled={busy || running || !mayChange || !takesUpdate(device, check)}
            onclick={startUpdate}
          >
            <Upload />{t('controller_page.firmware.update')}
          </button>
        </div>
      {/if}
    {/if}
  </section>
{/if}

<Notice notice={message} />

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
</style>
