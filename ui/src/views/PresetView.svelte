<script lang="ts">
  // Opens a preset saved in the service (`/preset/<slug>`) as a race view.
  // Needs no login. A display that starts before the service keeps trying.
  import { Api, ApiError } from '../lib/api';
  import { translate, type MessageKey, type Params } from '../lib/i18n';
  import { browserLanguage, browserScheme, showPageIn } from '../lib/look';
  import { viewFromPreset, type ViewSettings } from '../lib/views/route';
  import ViewPage from './ViewPage.svelte';

  let { slug }: { slug: string } = $props();

  const RETRY_MS = 3_000;

  // Until the preset is there, the page uses this browser's settings.
  const language = browserLanguage();
  const t = (key: MessageKey, params?: Params) => translate(language, key, params);
  showPageIn(language, browserScheme());

  const api = new Api();
  let settings = $state<ViewSettings | null>(null);
  let missing = $state(false);

  async function load() {
    try {
      const preset = await api.preset(slug);
      settings = viewFromPreset(preset.settings);
    } catch (error) {
      if (error instanceof ApiError && error.code === 'unknown_preset') missing = true;
      else setTimeout(load, RETRY_MS);
    }
  }
  void load();
</script>

{#if settings}
  <ViewPage {settings} />
{:else}
  <p class="view-message">{missing ? t('view.preset_missing') : t('view.preset_loading')}</p>
{/if}
