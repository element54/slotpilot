<script lang="ts">
  // Network settings: the address displays and phones reach the service at,
  // for the links and QR codes of the race views and the tray's menu.
  // Worked out by the service (shown here to compare) or fixed by
  // administrators. Administrators only.
  import { type Api, type DisplayAddressSettings, failureText } from './lib/api';
  import { EditorForm } from './lib/editorForm.svelte';
  import { displayAddressToSave, modeOf, type AddressMode } from './lib/networkSettings';
  import type { MessageKey, Params } from './lib/i18n';
  import SettingsForm from './SettingsForm.svelte';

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
  const form = new EditorForm(() => ({ mode, fixed }));

  const toSave = $derived(settings === null ? null : displayAddressToSave(mode, fixed));
  const automatic = $derived(settings?.automatic ?? null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  function show(read: DisplayAddressSettings) {
    settings = read;
    mode = modeOf(read);
    if (read.fixed !== null) fixed = read.fixed;
  }

  async function load() {
    show(await api.displayAddressSettings());
  }

  async function save() {
    if (toSave === null) return null;
    show(await api.setDisplayAddressSettings(toSave));
  }
</script>

<SettingsForm
  {t}
  title={t('network_settings.title')}
  {load}
  onsave={save}
  {failed}
  {form}
  saveDisabled={toSave === null}
>
  <fieldset class="plain">
    <legend>{t('network_settings.display_address')}</legend>
    <label class="check">
      <input type="radio" value="automatic" bind:group={mode} />
      {t('network_settings.automatic')}
    </label>
    {#if automatic}
      <p class="hint indent">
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
        <p class="hint indent">{t('network_settings.fixed_missing')}</p>
      {/if}
    {/if}
  </fieldset>
  <p class="hint">{t('network_settings.hint')}</p>
</SettingsForm>

<style>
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
