<script lang="ts">
  // The firmware tab of an OSRP device's page: an image checked and sent
  // as an update, over USB only, followed until the device kept the new
  // firmware. Shown only for a device that can be updated; nothing changes
  // while a run is under way.
  import FilePicker from './FilePicker.svelte';
  import HelpTip from './HelpTip.svelte';
  import {
    type Api,
    type ControllerDevice,
    type FirmwareCheck,
    type FirmwareUpdate,
    failureText,
  } from './lib/api';
  import { confirmDialog } from './lib/confirm';
  import { Latest } from './lib/latest';
  import { showsFirmware, updatesHere, versionFromFileName } from './lib/controllerPage';
  import type { MessageKey, Params } from './lib/i18n';
  import { poll } from './lib/poll';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import Upload from '@lucide/svelte/icons/upload';
  import Notice from './Notice.svelte';
  import { fail, ok, type Outcome } from './lib/notice';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    device: ControllerDevice;
    /** The device shown (its link); `null`: the track profile's main device. */
    chosen?: string | null;
    /** Whether anything may change now: no run, no countdown. */
    mayChange: boolean;
    /** Called when the device may have changed. */
    onchanged: () => void;
    onloginchange: () => void;
    /** Whether an update of this device is under way: sent, or waiting
     * for the device to keep the new firmware. */
    updating?: boolean;
  }

  let {
    api,
    t,
    device,
    chosen = null,
    mayChange,
    onchanged,
    onloginchange,
    updating = $bindable(false),
  }: Props = $props();

  /** How often a running update is asked about. */
  const POLL_MS = 500;

  let message = $state<Outcome | null>(null);
  let busy = $state(false);
  let image = $state<File | null>(null);
  let check = $state<FirmwareCheck | null>(null);
  let update = $state<FirmwareUpdate | null>(null);

  const serial = $derived(updatesHere(device));
  const version = $derived(
    check?.image.version ?? (image ? versionFromFileName(image.name) : null),
  );
  const going = (state: string | undefined) => state === 'running' || state === 'confirming';
  const running = $derived(going(update?.state));
  $effect(() => {
    updating = running && update?.uid === device.uid;
  });

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  async function act(work: () => Promise<unknown>, done: MessageKey) {
    busy = true;
    message = null;
    try {
      await work();
      message = ok(t(done));
      onchanged();
    } catch (problem) {
      message = fail(failed(problem));
    } finally {
      busy = false;
    }
  }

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
    await act(
      () => api.updateFirmware(image!, version, chosen),
      'controller_page.firmware.started',
    );
    await follow();
  }

  async function follow() {
    try {
      const next = await api.firmwareUpdate();
      const ended = going(update?.state) && !going(next.state);
      update = next;
      if (ended) onchanged();
    } catch (problem) {
      message = fail(failed(problem));
    }
  }

  $effect(() => poll(follow, POLL_MS));

  const updateError = (code: string): string =>
    ({
      update_failed: t('controller_page.firmware.error.update_failed'),
      rolled_back: t('controller_page.firmware.error.rolled_back', {
        before: update?.firmware_before ?? '–',
      }),
      busy: t('api_error.foreign_configuration'),
      not_in_setup: t('api_error.not_in_setup'),
      too_large: t('api_error.image_too_large'),
      too_long: t('api_error.image_too_large'),
      not_connected: t('controller_page.firmware.error.not_connected'),
      on_trial: t('api_error.firmware_on_trial'),
      not_kept: t('controller_page.firmware.error.not_kept', {
        after: update?.firmware_after ?? '–',
      }),
    })[code] ?? t('api_error.device_refused');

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
            disabled={busy ||
              running ||
              !mayChange ||
              !serial ||
              device.trial ||
              !check.fits ||
              check.image.old_osrp ||
              check.image.update_image === false ||
              (check.board_matches === false && check.image.board !== null)}
            onclick={startUpdate}
          >
            <Upload />{t('controller_page.firmware.update')}
          </button>
        </div>
      {/if}
      {#if update && update.state !== 'idle' && update.uid === device.uid}
        <div role="status">
          {#if update.state === 'confirming'}
            <p class="hint">
              {t('controller_page.firmware.confirming', { after: update.firmware_after ?? '–' })}
            </p>
            {#if update.keep_in_s !== null}
              <p class="hint">
                {t('controller_page.firmware.keep_in', { seconds: update.keep_in_s })}
              </p>
            {/if}
          {:else if update.state === 'running'}
            <progress max={update.total} value={update.sent}></progress>
            <p class="hint">
              {t('controller_page.firmware.progress', {
                sent: kib(update.sent),
                total: kib(update.total),
                attempt: update.attempt,
              })}
            </p>
          {:else if update.state === 'done'}
            <p class="success">
              {t('controller_page.firmware.done', {
                before: update.firmware_before ?? '–',
                after: update.firmware_after ?? '–',
              })}
            </p>
            {#if update.warning}
              <p class="hint">
                {t(
                  update.warning === 'firmware_unchanged'
                    ? 'controller_page.firmware.warning.unchanged'
                    : 'controller_page.firmware.warning.other_version',
                  { version: update.version ?? '–' },
                )}
              </p>
            {/if}
          {:else}
            <p class="error">
              {updateError(update.error ?? '')}{#if update.detail}<br /><code>
                  {update.detail}
                </code>{/if}
            </p>
          {/if}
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

  code {
    overflow-wrap: anywhere;
  }

  progress {
    width: 100%;
  }
</style>
