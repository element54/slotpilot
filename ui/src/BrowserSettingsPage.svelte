<script lang="ts">
  // Settings of the browser on the service machine: what opens there once
  // the service has started (nothing, the start page or a saved preset).
  // Administrators only; `--no-browser` on the command line overrides it.
  import { ApiError, apiErrorText, type Api, type BrowserSettings, type Preset } from './lib/api';
  import { browserSettingsToSave, chosenPreset } from './lib/browserSettings';
  import type { MessageKey, Params } from './lib/i18n';
  import Check from '@lucide/svelte/icons/check';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onloginchange }: Props = $props();

  /** The choice; `null` until read. */
  let open = $state<BrowserSettings['open'] | null>(null);
  let preset = $state<string | null>(null);
  let presets = $state<Preset[]>([]);
  let message = $state<{ text: string; ok: boolean } | null>(null);

  const toSave = $derived(open === null ? null : browserSettingsToSave(open, preset));

  function failed(error: unknown): string {
    if (error instanceof ApiError && error.code === 'unauthorized') onloginchange();
    return apiErrorText(error, t);
  }

  async function load() {
    try {
      const [settings, list] = await Promise.all([api.browserSettings(), api.presets()]);
      presets = list;
      open = settings.open;
      preset = chosenPreset(settings.preset, list) ?? list[0]?.slug ?? null;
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
      const saved = await api.setBrowserSettings(toSave);
      open = saved.open;
      if (saved.preset !== null) preset = saved.preset;
      message = { text: t('settings.saved'), ok: true };
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }
</script>

<form class="panel" onsubmit={save}>
  <h2>{t('browser_settings.title')}</h2>
  <fieldset disabled={open === null}>
    <legend>{t('browser_settings.on_start')}</legend>
    <label class="choice">
      <input type="radio" value="off" bind:group={open} />
      {t('browser_settings.open_off')}
    </label>
    <label class="choice">
      <input type="radio" value="home" bind:group={open} />
      {t('browser_settings.open_home')}
    </label>
    <label class="choice">
      <input type="radio" value="preset" bind:group={open} disabled={presets.length === 0} />
      {t('browser_settings.open_preset')}
    </label>
    {#if open === 'preset'}
      <label class="preset">
        <span>{t('browser_settings.preset')}</span>
        <select bind:value={preset}>
          {#each presets as item (item.slug)}
            <option value={item.slug}>{item.name}</option>
          {/each}
        </select>
      </label>
    {/if}
    {#if presets.length === 0 && open !== null}
      <p class="muted">{t('browser_settings.no_presets')}</p>
    {/if}
  </fieldset>
  <p class="muted">{t('browser_settings.hint')}</p>
  {#if message}
    <p class={message.ok ? 'success' : 'error'} role="status">{message.text}</p>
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

  fieldset {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    border: none;
  }

  legend {
    margin-bottom: 8px;
    font-weight: 600;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .preset {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-left: 28px;
  }

  .muted {
    color: var(--muted);
  }
</style>
