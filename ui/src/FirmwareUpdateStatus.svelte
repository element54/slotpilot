<script lang="ts">
  // How the firmware update of an OSRP device stands, from the click until
  // its result: a step with its progress, what to leave alone meanwhile,
  // then how it ended. Screen readers hear each new step and the result,
  // not every percent.
  import type { FirmwareUpdate } from './lib/api';
  import { aboutLeft, sentPercent, updatePhase, type UpdatePhase } from './lib/firmwareUpdate';
  import type { MessageKey, Params } from './lib/i18n';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The update of this device; `null` before the service has it. */
    update: FirmwareUpdate | null;
    /** The file is still on its way to the service. */
    uploading?: boolean;
  }

  let { t, update, uploading = false }: Props = $props();

  const phase = $derived(updatePhase(update, uploading));

  const steps: Partial<Record<UpdatePhase, MessageKey>> = {
    uploading: 'controller_page.firmware.step.uploading',
    sending: 'controller_page.firmware.step.sending',
    checking: 'controller_page.firmware.step.checking',
    restarting: 'controller_page.firmware.step.restarting',
    trial: 'controller_page.firmware.step.trial',
  };
  const step = $derived(phase === null ? undefined : steps[phase]);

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

{#if phase !== null}
  <section aria-label={t('controller_page.firmware.progress_title')}>
    <div role="status">
      {#if step !== undefined}
        <strong>{t(step)}</strong>
      {:else if phase === 'done' && update !== null}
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
      {:else if update !== null}
        <p class="error">
          {updateError(update.error ?? '')}{#if update.detail}<br /><code>
              {update.detail}
            </code>{/if}
        </p>
      {/if}
    </div>
    {#if step !== undefined}
      {#if phase === 'sending' && update !== null}
        <progress
          max="100"
          value={sentPercent(update)}
          aria-label={t('controller_page.firmware.progress_title')}
        ></progress>
        <p class="progress-amount">
          <span>{sentPercent(update)} %</span>
          {#if update.sending_left_s !== null}
            <span>{aboutLeft(update.sending_left_s, t)}</span>
          {/if}
          <span class="muted">{kib(update.sent)} / {kib(update.total)}</span>
        </p>
        {#if update.attempt > 1}
          <p class="hint">
            {t('controller_page.firmware.again', { attempt: update.attempt })}
          </p>
        {/if}
      {:else}
        <progress aria-label={t('controller_page.firmware.progress_title')}></progress>
        {#if phase === 'trial' && update !== null}
          <p class="progress-amount">
            <span>
              {update.keep_in_s
                ? t('controller_page.firmware.keep_in', { seconds: update.keep_in_s })
                : t('controller_page.firmware.keep_soon')}
            </span>
          </p>
          <p class="hint">
            {t('controller_page.firmware.confirming', { after: update.firmware_after ?? '–' })}
          </p>
        {/if}
      {/if}
      <p class="hint">
        {#if phase === 'uploading' || phase === 'sending'}
          {t('controller_page.firmware.takes_minutes')}
        {/if}
        {t('controller_page.firmware.leave_alone')}
      </p>
    {/if}
  </section>
{/if}

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  code {
    overflow-wrap: anywhere;
  }
</style>
