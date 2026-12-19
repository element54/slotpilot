<script lang="ts">
  // Settings of the browser on the service machine: what opens there once
  // the service has started, a box to tick for the start page and for each
  // saved preset; nothing ticked opens nothing. Administrators only;
  // `--no-browser` on the command line overrides it.
  import { type Api, type BrowserSettings, type Preset, failureText } from './lib/api';
  import { browserSettingsToSave, checkedTargets } from './lib/browserSettings';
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

  /** Whether the start page opens. */
  let home = $state(false);
  /** The presets ticked, by slug. */
  let checked = $state<string[]>([]);
  let presets = $state<Preset[]>([]);
  /** The settings were read. */
  let loaded = $state(false);

  const toSave = $derived(browserSettingsToSave(home, checked, presets));
  const form = new EditorForm(() => toSave);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  function show(settings: BrowserSettings) {
    const ticked = checkedTargets(settings, presets);
    home = ticked.home;
    checked = ticked.presets;
  }

  async function load() {
    const [settings, list] = await Promise.all([api.browserSettings(), api.presets()]);
    presets = list;
    show(settings);
    loaded = true;
  }

  async function save() {
    show(await api.setBrowserSettings(toSave));
  }
</script>

<SettingsForm {t} title={t('browser_settings.title')} {load} onsave={save} {failed} {form}>
  <fieldset class="plain">
    <legend>{t('browser_settings.on_start')}</legend>
    <label class="check">
      <input type="checkbox" bind:checked={home} />
      {t('browser_settings.open_home')}
    </label>
    {#each presets as item (item.slug)}
      <label class="check">
        <input type="checkbox" value={item.slug} bind:group={checked} />
        {t('browser_settings.open_preset', { name: item.name })}
      </label>
    {/each}
    {#if loaded && presets.length === 0}
      <p class="muted">{t('browser_settings.no_presets')}</p>
    {/if}
    {#if loaded && toSave.open.length === 0}
      <p class="muted">{t('browser_settings.nothing')}</p>
    {/if}
  </fieldset>
  <p class="hint">{t('browser_settings.hint')}</p>
</SettingsForm>
