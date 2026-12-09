<script lang="ts">
  // Opens a preset saved in the service (`/preset/<slug>`) as a race view.
  // Needs no login. A display that starts before the service keeps trying.
  import { Api, ApiError } from '../lib/api';
  import { detectLanguage, translate, type MessageKey, type Params } from '../lib/i18n';
  import { initialTheme } from '../lib/theme';
  import { viewFromPreset, type ViewSettings } from '../lib/views/route';
  import ViewPage from './ViewPage.svelte';

  let { slug }: { slug: string } = $props();

  const RETRY_MS = 3_000;

  // Until the preset is there, the page uses this browser's settings.
  const language = detectLanguage(localStorage.getItem('language'), navigator.languages);
  const t = (key: MessageKey, params?: Params) => translate(language, key, params);
  document.documentElement.lang = language;
  document.documentElement.dataset.theme = initialTheme(
    localStorage.getItem('theme'),
    window.matchMedia('(prefers-color-scheme: dark)').matches,
  );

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
  <p class="message">{missing ? t('view.preset_missing') : t('view.preset_loading')}</p>
{/if}

<style>
  .message {
    margin: 0;
    height: 100vh;
    display: grid;
    place-items: center;
    padding: 24px;
    box-sizing: border-box;
    text-align: center;
    font-family: var(--font-view);
    font-size: 28px;
    color: var(--muted);
  }
</style>
