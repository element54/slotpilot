<script lang="ts">
  // Network settings: the address displays and phones reach the service at,
  // for the links and QR codes of the race views and the tray's menu.
  // Worked out by the service (shown here to compare) or fixed by
  // administrators. Administrators only.
  import { type Api, type DisplayAddressSettings, failureText } from './lib/api';
  import { displayAddressToSave, modeOf, type AddressMode } from './lib/networkSettings';
  import type { MessageKey, Params } from './lib/i18n';
  import Check from '@lucide/svelte/icons/check';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onloginchange }: Props = $props();

  /** The settings as the service has them; `null` until read. */
  let settings = $state<DisplayAddressSettings | null>(null);
  let mode = $state<AddressMode>('automatic');
  let fixed = $state('');
  let message = $state<{ text: string; ok: boolean } | null>(null);

  const toSave = $derived(settings === null ? null : displayAddressToSave(mode, fixed));
  const automatic = $derived(settings?.automatic ?? null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  function show(read: DisplayAddressSettings) {
    settings = read;
    mode = modeOf(read);
    if (read.fixed !== null) fixed = read.fixed;
  }

  async function load() {
    try {
      show(await api.displayAddressSettings());
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }
  void load();

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (toSave === null) return;
    message = null;
    try {
      show(await api.setDisplayAddressSettings(toSave));
      message = { text: t('settings.saved'), ok: true };
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }
</script>

<form class="panel" onsubmit={save}>
  <h2>{t('network_settings.title')}</h2>
  <fieldset class="plain" disabled={settings === null}>
    <legend>{t('network_settings.display_address')}</legend>
    <label class="check">
      <input type="radio" value="automatic" bind:group={mode} />
      {t('network_settings.automatic')}
    </label>
    {#if automatic}
      <p class="muted indent">
        {#if automatic.address !== null}
          {t('network_settings.automatic_now', { address: automatic.address })}
        {:else}
          {t('network_settings.automatic_none', {
            reason: t(`display_address.reason.${automatic.reason ?? 'no_network'}`),
          })}
        {/if}
      </p>
    {/if}
    <label class="check">
      <input type="radio" value="fixed" bind:group={mode} />
      {t('network_settings.fixed')}
    </label>
    {#if mode === 'fixed'}
      <label class="address indent">
        <span>{t('network_settings.fixed_label')}</span>
        <input
          bind:value={fixed}
          placeholder="http://192.168.1.20:8080"
          autocomplete="off"
          spellcheck="false"
        />
      </label>
      {#if toSave === null && settings !== null}
        <p class="muted indent">{t('network_settings.fixed_missing')}</p>
      {/if}
    {/if}
  </fieldset>
  <p class="muted">{t('network_settings.hint')}</p>
  {#if message}
    <p class={message.ok ? 'success' : 'error'} role={message.ok ? 'status' : 'alert'}>
      {message.text}
    </p>
  {/if}
  <div>
    <button class="primary" type="submit" disabled={toSave === null}>
      <Check />{t('action.save')}
    </button>
  </div>
</form>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 640px;
  }

  .indent {
    margin: 0 0 0 28px;
  }

  .address {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .address input {
    font-family: var(--font-mono);
  }
</style>
