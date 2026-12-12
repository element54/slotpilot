<script lang="ts">
  // The parts of an OSRP device's page that need the device's key, each a
  // tab of its own (`part`): the key itself (set over USB, entered, shown,
  // cleared), or firmware updates and the bootloader. Shown only for what
  // the device reports; nothing changes while a run is under way.
  import {
    type Api,
    type ControllerDevice,
    type FirmwareCheck,
    type FirmwareUpdate,
    failureText,
  } from './lib/api';
  import { confirmDialog } from './lib/confirm';
  import {
    isKey,
    keyState,
    showsFirmware,
    showsKeys,
    versionFromFileName,
  } from './lib/controllerPage';
  import type { MessageKey, Params } from './lib/i18n';
  import { poll } from './lib/poll';
  import Copy from '@lucide/svelte/icons/copy';
  import Eye from '@lucide/svelte/icons/eye';
  import KeyRound from '@lucide/svelte/icons/key-round';
  import Upload from '@lucide/svelte/icons/upload';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    device: ControllerDevice;
    /** Which part to show. */
    part: 'key' | 'firmware';
    /** The device found shown (its link); `null`: the track profile's. */
    chosen?: string | null;
    /** Whether anything may change now: no run, no countdown. */
    mayChange: boolean;
    /** Called when the device or what is kept of it may have changed. */
    onchanged: () => void;
    onloginchange: () => void;
  }

  let {
    api,
    t,
    device,
    part,
    chosen = null,
    mayChange,
    onchanged,
    onloginchange,
  }: Props = $props();

  /** How often a running update is asked about. */
  const POLL_MS = 500;

  /** What the key panel says for each `keyState`. */
  const keyText: Record<ReturnType<typeof keyState>, MessageKey> = {
    both: 'controller_page.key.both',
    device_only: 'controller_page.key.device_only',
    stored_only: 'controller_page.key.stored_only',
    none: 'controller_page.key.none_anywhere',
    stored: 'controller_page.key.stored',
    not_stored: 'controller_page.key.none',
  };

  let message = $state<{ text: string; ok: boolean } | null>(null);
  let entered = $state('');
  let shownKey = $state<string | null>(null);
  let busy = $state(false);
  let image = $state<File | null>(null);
  let check = $state<FirmwareCheck | null>(null);
  let update = $state<FirmwareUpdate | null>(null);

  const serial = $derived(device.transport === 'serial');
  const version = $derived(
    check?.image.version ?? (image ? versionFromFileName(image.name) : null),
  );
  const going = (state: string | undefined) => state === 'running' || state === 'confirming';
  const running = $derived(going(update?.state));

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  async function act(work: () => Promise<unknown>, done: MessageKey) {
    busy = true;
    message = null;
    try {
      await work();
      message = { text: t(done), ok: true };
      onchanged();
    } catch (problem) {
      message = { text: failed(problem), ok: false };
    } finally {
      busy = false;
    }
  }

  async function setKey() {
    const text = device.key_stored
      ? t('controller_page.key.replace_confirm')
      : t('controller_page.key.set_confirm');
    if (!(await confirmDialog(t, text))) return;
    shownKey = null;
    await act(() => api.setControllerKey(null, chosen), 'controller_page.key.set_done');
  }

  async function keepEntered(event: SubmitEvent) {
    event.preventDefault();
    if (!isKey(entered)) return;
    await act(() => api.storeControllerKey(entered.trim(), chosen), 'controller_page.key.kept');
    entered = '';
  }

  async function showKey() {
    message = null;
    try {
      shownKey = await api.controllerKey(chosen);
    } catch (problem) {
      message = { text: failed(problem), ok: false };
    }
  }

  async function copyKey() {
    if (shownKey) await navigator.clipboard?.writeText(shownKey).catch(() => {});
  }

  async function clearKey() {
    const sure = await confirmDialog(t, t('controller_page.key.clear_confirm'), { danger: true });
    if (!sure) return;
    shownKey = null;
    await act(() => api.clearControllerKey(chosen), 'controller_page.key.cleared');
  }

  async function forgetKey() {
    const sure = await confirmDialog(t, t('controller_page.key.forget_confirm'), { danger: true });
    if (!sure) return;
    shownKey = null;
    await act(() => api.forgetControllerKey(chosen), 'controller_page.key.forgotten');
  }

  async function chooseImage(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    image = input.files?.[0] ?? null;
    check = null;
    message = null;
    if (!image) return;
    try {
      check = await api.checkFirmware(image, chosen);
    } catch (problem) {
      message = { text: failed(problem), ok: false };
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
      message = { text: failed(problem), ok: false };
    }
  }

  $effect(() => {
    if (part === 'firmware') return poll(follow, POLL_MS);
  });

  async function bootloader() {
    if (!(await confirmDialog(t, t('controller_page.bootloader.confirm'), { danger: true }))) {
      return;
    }
    await act(() => api.controllerBootloader(chosen), 'controller_page.bootloader.done');
  }

  const updateError = (code: string): string =>
    ({
      update_failed: t('controller_page.firmware.error.update_failed'),
      rolled_back: t('controller_page.firmware.error.rolled_back', {
        before: update?.firmware_before ?? '–',
      }),
      device_has_key: t('api_error.device_has_key'),
      device_has_no_key: t('api_error.device_has_no_key'),
      not_in_setup: t('api_error.not_in_setup'),
      too_large: t('api_error.image_too_large'),
      not_connected: t('controller_page.firmware.error.not_connected'),
      on_trial: t('api_error.firmware_on_trial'),
      not_kept: t('controller_page.firmware.error.not_kept', {
        after: update?.firmware_after ?? '–',
      }),
      interrupted: t('controller_page.firmware.error.interrupted'),
    })[code] ?? t('api_error.device_refused');

  const kib = (bytes: number) => `${Math.ceil(bytes / 1024)} KiB`;
</script>

{#if part === 'key' && showsKeys(device)}
  <section>
    <p>{t(keyText[keyState(device)])}</p>
    <p class="hint">{t('controller_page.key.hint')}</p>
    {#if !serial}
      <p class="hint">{t('controller_page.key.needs_cable')}</p>
    {/if}
    <div class="buttons">
      <button type="button" disabled={busy || !mayChange || !serial} onclick={setKey}>
        <KeyRound />{t('controller_page.key.set')}
      </button>
      {#if device.key_stored}
        <button type="button" onclick={showKey}><Eye />{t('controller_page.key.show')}</button>
        <button type="button" disabled={busy || !mayChange || !serial} onclick={clearKey}>
          {t('controller_page.key.clear')}
        </button>
        <button type="button" disabled={busy} onclick={forgetKey}>
          {t('controller_page.key.forget')}
        </button>
      {/if}
    </div>
    {#if shownKey}
      <p class="key">
        <code>{shownKey}</code>
        <button type="button" onclick={copyKey}><Copy />{t('controller_page.key.copy')}</button>
      </p>
      <p class="hint">{t('controller_page.key.secret_hint')}</p>
    {/if}
    <form class="form" onsubmit={keepEntered}>
      <label>
        <span>{t('controller_page.key.enter')}</span>
        <input
          type="password"
          autocomplete="off"
          spellcheck="false"
          placeholder={t('controller_page.key.enter_placeholder')}
          bind:value={entered}
        />
      </label>
      {#if entered && !isKey(entered)}
        <p class="error" role="alert">{t('api_error.invalid_key')}</p>
      {/if}
      <div class="buttons">
        <button type="submit" disabled={busy || !isKey(entered)}>
          {t('controller_page.key.keep')}
        </button>
      </div>
    </form>
  </section>
{/if}

{#if part === 'firmware' && showsFirmware(device)}
  <section>
    {#if device.update_max !== null}
      <p class="hint">
        {t('controller_page.firmware.hint', { now: device.firmware, max: kib(device.update_max) })}
      </p>
      {#if !device.key_stored}
        <p class="hint">{t('controller_page.firmware.needs_key')}</p>
      {/if}
      <label>
        <span>{t('controller_page.firmware.file')}</span>
        <input type="file" accept=".bin,application/octet-stream" onchange={chooseImage} />
      </label>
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
              !check.fits ||
              !device.key_stored ||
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
    {#if device.bootloader}
      <p class="hint">{t('controller_page.bootloader.hint')}</p>
      <div class="buttons">
        <button
          type="button"
          disabled={busy || running || !mayChange || !device.key_stored}
          onclick={bootloader}
        >
          {t('controller_page.bootloader.button')}
        </button>
      </div>
    {/if}
  </section>
{/if}

{#if message}
  <p class={message.ok ? 'success' : 'error'} role={message.ok ? 'status' : 'alert'}>
    {message.text}
  </p>
{/if}

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .key {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  code {
    font-family: var(--font-mono);
    overflow-wrap: anywhere;
  }

  progress {
    width: 100%;
  }
</style>
