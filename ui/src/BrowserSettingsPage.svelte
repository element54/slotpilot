<script lang="ts">
  // Settings of the browser on the service machine: what opens there once
  // the service has started (nothing, the start page or a saved preset).
  // Administrators only; `--no-browser` on the command line overrides it.
  import { type Api, type BrowserSettings, type Preset, failureText } from './lib/api';
  import { browserSettingsToSave, chosenPreset } from './lib/browserSettings';
  import { EditorForm } from './lib/editorForm.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import SettingsForm from './SettingsForm.svelte';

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
  const form = new EditorForm(() => ({ open, preset: open === 'preset' ? preset : null }));

  const toSave = $derived(open === null ? null : browserSettingsToSave(open, preset));

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  async function load() {
    const [settings, list] = await Promise.all([api.browserSettings(), api.presets()]);
    presets = list;
    open = settings.open;
    preset = chosenPreset(settings.preset, list) ?? list[0]?.slug ?? null;
  }

  async function save() {
    if (toSave === null) return null;
    const saved = await api.setBrowserSettings(toSave);
    open = saved.open;
    if (saved.preset !== null) preset = saved.preset;
  }
</script>

<SettingsForm
  {t}
  title={t('browser_settings.title')}
  {load}
  onsave={save}
  {failed}
  {form}
  saveDisabled={toSave === null}
>
  <fieldset class="plain">
    <legend>{t('browser_settings.on_start')}</legend>
    <label class="check">
      <input type="radio" value="off" bind:group={open} />
      {t('browser_settings.open_off')}
    </label>
    <label class="check">
      <input type="radio" value="home" bind:group={open} />
      {t('browser_settings.open_home')}
    </label>
    <label class="check">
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
  <p class="hint">{t('browser_settings.hint')}</p>
</SettingsForm>

<style>
  .preset {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-left: 28px;
  }
</style>
