<script lang="ts">
  // Settings of the speech output for every display, in tabs: who speaks
  // (automatic, the service, the browser, or nobody), which race events
  // none speaks, and the service's voice of each language (a Piper model or
  // eSpeak NG), with one save for these three; installing Piper voices,
  // which acts at once; and a test of the speech in this browser, with the
  // choices as they stand, saved or not. Administrators only.
  import DataTable from './DataTable.svelte';
  import SpeechTestPanel from './SpeechTestPanel.svelte';
  import VoiceInstallPanel from './VoiceInstallPanel.svelte';
  import {
    ApiError,
    apiErrorText,
    voicesFor,
    type Api,
    type SpeechCache,
    type SpeechChoice,
    type SpeechSettingsReply,
    type Voice,
  } from './lib/api';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import type { SpeechOutput } from './lib/protocol';
  import { hasShortForm, shortKinds } from './lib/speech';
  import {
    defaultVoice,
    formatSize,
    missingVoice,
    speechTabs,
    toggleKindIn,
    voiceLanguages,
    withVoice,
    type SpeechTab,
  } from './lib/speechSettings';
  import type { Column } from './lib/table';
  import { serverKinds } from './lib/views/say';
  import Check from '@lucide/svelte/icons/check';
  import Eraser from '@lucide/svelte/icons/eraser';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, language, onloginchange }: Props = $props();

  let tab = $state<SpeechTab>('general');
  /** The choice being edited; `null` until read. */
  let choice = $state<SpeechChoice | null>(null);
  let engines = $state<SpeechSettingsReply['engines'] | null>(null);
  let voices = $state<Voice[]>([]);
  let message = $state<{ text: string; ok: boolean } | null>(null);

  const languages = $derived(voiceLanguages(voices));

  const outputs: readonly SpeechOutput[] = ['auto', 'server', 'browser', 'off'];

  function failed(error: unknown): string {
    if (error instanceof ApiError && error.code === 'unauthorized') onloginchange();
    return apiErrorText(error, t);
  }

  function take(reply: SpeechSettingsReply) {
    choice = {
      output: reply.output,
      muted: reply.muted,
      short: reply.short,
      prepare: reply.prepare,
      voices: reply.voices,
    };
    engines = reply.engines;
  }

  async function load() {
    try {
      const [settings, list] = await Promise.all([api.speechSettings(), api.voices()]);
      voices = list;
      take(settings);
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }
  void load();

  /** How much the speech cache holds; `null` until read. */
  let cache = $state<SpeechCache | null>(null);

  async function loadCache() {
    try {
      cache = await api.speechCache();
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }

  // Shown on the general tab, read again while the preparation goes on.
  $effect(() => {
    if (tab !== 'general') return;
    void loadCache();
    const timer = setInterval(() => void loadCache(), 3_000);
    return () => clearInterval(timer);
  });

  async function clearCache() {
    if (!window.confirm(t('speech_settings.cache_confirm'))) return;
    try {
      await api.clearSpeechCache();
      message = { text: t('speech_settings.cache_cleared'), ok: true };
      await loadCache();
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }

  /** Reads the voices again, once some were installed or removed. */
  async function reloadVoices() {
    try {
      const [settings, list] = await Promise.all([api.speechSettings(), api.voices()]);
      voices = list;
      // Keeps unsaved changes; a removed voice is no longer chosen.
      if (choice !== null) choice.voices = settings.voices;
      engines = settings.engines;
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (choice === null) return;
    message = null;
    try {
      take(await api.setSpeechSettings(choice));
      message = { text: t('settings.saved'), ok: true };
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }

  function languageName(language: string): string {
    return language === 'de' || language === 'en' ? t(`language.${language}`) : language;
  }

  function voiceLabel(voice: Voice): string {
    return voice.engine === 'espeak-ng' ? 'eSpeak NG' : voice.id;
  }

  /** The default choice of `language`, naming the voice that speaks then. */
  function defaultLabel(language: string): string {
    const voice = defaultVoice(voices, language);
    return t('speech_settings.default', { voice: voice === null ? '–' : voiceLabel(voice) });
  }

  function setVoice(language: string, voice: string | null) {
    if (choice !== null) choice = withVoice(choice, language, voice);
  }

  function toggleKind(kind: string) {
    if (choice !== null) choice.muted = toggleKindIn(choice.muted, kind);
  }

  function setMuted(muted: string[]) {
    if (choice !== null) choice.muted = muted;
  }

  function toggleShort(kind: string) {
    if (choice !== null) choice.short = toggleKindIn(choice.short, kind);
  }

  function setShort(short: string[]) {
    if (choice !== null) choice.short = short;
  }

  /** A row of the voices: a voice of a language, or its default (`null`). */
  interface VoiceRow {
    language: string;
    voice: Voice | null;
  }

  const voiceRows = $derived(
    languages.flatMap((language): VoiceRow[] => [
      { language, voice: null },
      ...voicesFor(voices, language).map((voice) => ({ language, voice })),
    ]),
  );

  const engineName = (voice: Voice | null) =>
    voice === null ? '' : voice.engine === 'piper' ? 'Piper' : 'eSpeak NG';

  const voiceColumns = $derived<Column<VoiceRow>[]>([
    { id: 'chosen', label: t('speech_settings.chosen') },
    {
      id: 'language',
      label: t('speech_settings.language'),
      sort: (row) => languageName(row.language),
    },
    {
      id: 'voice',
      label: t('speech_settings.voice'),
      sort: (row) => (row.voice === null ? defaultLabel(row.language) : voiceLabel(row.voice)),
    },
    {
      id: 'engine',
      label: t('speech_settings.engine'),
      sort: (row) => engineName(row.voice) || null,
    },
  ]);

  const eventColumns = $derived<Column<(typeof serverKinds)[number]>[]>([
    { id: 'event', label: t('speech_settings.event'), sort: (kind) => t(`view.say.${kind}`) },
    { id: 'spoken', label: t('speech_settings.spoken') },
    { id: 'short', label: t('speech_settings.short') },
  ]);

  /** Moves between tabs with the arrow keys, as tab lists do. */
  function tabKey(event: KeyboardEvent) {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (step === 0) return;
    event.preventDefault();
    const index = (speechTabs.indexOf(tab) + step + speechTabs.length) % speechTabs.length;
    tab = speechTabs[index];
    document.getElementById(`speech-tab-${tab}`)?.focus();
  }
</script>

<form class="panel" onsubmit={save}>
  <h2>{t('speech_settings.title')}</h2>
  <div
    class="tabs"
    role="tablist"
    aria-label={t('speech_settings.tabs')}
    tabindex="-1"
    onkeydown={tabKey}
  >
    {#each speechTabs as item (item)}
      <button
        type="button"
        role="tab"
        id={`speech-tab-${item}`}
        aria-selected={tab === item}
        aria-controls="speech-tab-panel"
        tabindex={tab === item ? 0 : -1}
        onclick={() => (tab = item)}
      >
        {t(`speech_settings.tab.${item}`)}
      </button>
    {/each}
  </div>

  <div id="speech-tab-panel" role="tabpanel" aria-labelledby={`speech-tab-${tab}`}>
    {#if choice === null}
      <p class="muted">…</p>
    {:else if tab === 'general'}
      <fieldset class="outputs">
        <legend>{t('speech_settings.output')}</legend>
        {#each outputs as output (output)}
          <label class="choice">
            <input type="radio" name="output" value={output} bind:group={choice.output} />
            <span>
              {t(`speech_settings.output.${output}`)}
              <small class="muted">{t(`speech_settings.output.${output}_hint`)}</small>
            </span>
          </label>
        {/each}
      </fieldset>
      <p class="muted">{t('speech_settings.output_hint')}</p>
      <h3>{t('speech_settings.cache')}</h3>
      <label class="choice">
        <input type="checkbox" bind:checked={choice.prepare} />
        {t('speech_settings.prepare')}
      </label>
      <p class="muted">{t('speech_settings.prepare_hint')}</p>
      {#if cache !== null}
        <ul class="engines">
          <li>
            {t('speech_settings.cache_size', {
              files: cache.files,
              size: formatSize(cache.bytes, language),
            })}
          </li>
          {#if cache.prepared.enabled}
            <li>
              {t('speech_settings.prepared', {
                done: cache.prepared.done,
                total: cache.prepared.total,
              })}
            </li>
          {:else}
            <li>{t('speech_settings.prepared_off')}</li>
          {/if}
        </ul>
      {/if}
      <div>
        <button type="button" onclick={clearCache}>
          <Eraser />{t('speech_settings.cache_clear')}
        </button>
      </div>
      {#if engines !== null}
        <h3>{t('speech_settings.engines')}</h3>
        <ul class="engines">
          <li>Piper: {t(engines.piper ? 'speech_settings.found' : 'speech_settings.not_found')}</li>
          <li>
            eSpeak NG: {t(engines.espeak ? 'speech_settings.found' : 'speech_settings.not_found')}
          </li>
        </ul>
        {#if !engines.piper && !engines.espeak && choice.output === 'server'}
          <p class="error">{t('view.voice.none')}</p>
        {/if}
      {/if}
    {:else if tab === 'events'}
      <p class="muted">{t('speech_settings.events_hint')}</p>
      {#if choice.output === 'off'}
        <p class="warning">{t('speech_settings.events_off')}</p>
      {/if}
      <div class="row">
        <button type="button" onclick={() => setMuted([])}>
          {t('speech_settings.all_on')}
        </button>
        <button type="button" onclick={() => setMuted([...serverKinds])}>
          {t('speech_settings.all_off')}
        </button>
        <button type="button" onclick={() => setShort([...shortKinds])}>
          {t('speech_settings.all_short')}
        </button>
        <button type="button" onclick={() => setShort([])}>
          {t('speech_settings.all_long')}
        </button>
      </div>
      <DataTable
        rows={serverKinds}
        columns={eventColumns}
        key={(kind) => kind}
        {t}
        label={t('speech_settings.tab.events')}
        empty=""
      >
        {#snippet cell(kind, column)}
          {@const label = t(`view.say.${kind}`)}
          {#if column.id === 'event'}
            {label}
          {:else if column.id === 'short'}
            {#if hasShortForm(kind)}
              <input
                type="checkbox"
                aria-label={`${label}: ${t('speech_settings.short')}`}
                checked={choice?.short.includes(kind)}
                onchange={() => toggleShort(kind)}
              />
            {:else}
              <span class="muted">–</span>
            {/if}
          {:else}
            <input
              type="checkbox"
              aria-label={label}
              checked={!choice?.muted.includes(kind)}
              onchange={() => toggleKind(kind)}
            />
          {/if}
        {/snippet}
      </DataTable>
    {:else if tab === 'test'}
      <SpeechTestPanel
        {api}
        {t}
        {language}
        {voices}
        chosen={choice.voices}
        short={choice.short}
        output={choice.output}
        {onloginchange}
      />
    {:else if tab === 'install'}
      <VoiceInstallPanel {api} {t} {language} {onloginchange} onchange={reloadVoices} />
    {:else}
      <p class="muted">{t('speech_settings.voices_hint')}</p>
      {#if choice.output !== 'server'}
        <p class="muted">{t('speech_settings.voices_browser')}</p>
      {/if}
      {#if engines !== null && !engines.piper}
        <p class="warning">{t('speech_settings.no_piper')}</p>
      {/if}
      {#each languages as language (language)}
        {@const missing = missingVoice(choice.voices, voices, language)}
        {#if missing !== null}
          <div class="row missing">
            <p class="warning">
              {languageName(language)}: {t('speech_settings.missing', { voice: missing })}
            </p>
            <button type="button" onclick={() => setVoice(language, null)}>
              {defaultLabel(language)}
            </button>
          </div>
        {/if}
      {/each}
      <DataTable
        rows={voiceRows}
        columns={voiceColumns}
        key={(row) => `${row.language}:${row.voice?.id ?? ''}`}
        {t}
        label={t('speech_settings.tab.voices')}
        empty={t('speech_settings.no_voice')}
      >
        {#snippet cell(row, column)}
          {#if column.id === 'chosen'}
            <input
              type="radio"
              name={`voice-${row.language}`}
              aria-label={row.voice === null ? defaultLabel(row.language) : voiceLabel(row.voice)}
              checked={row.voice === null
                ? choice?.voices[row.language] === undefined
                : choice?.voices[row.language] === row.voice.id}
              onchange={() => setVoice(row.language, row.voice?.id ?? null)}
            />
          {:else if column.id === 'language'}
            {languageName(row.language)}
          {:else if column.id === 'voice'}
            {#if row.voice === null}
              {defaultLabel(row.language)}
            {:else}
              <span class={row.voice.engine === 'piper' ? 'model' : ''}>
                {voiceLabel(row.voice)}
              </span>
            {/if}
          {:else}
            {engineName(row.voice)}
          {/if}
        {/snippet}
      </DataTable>
    {/if}
  </div>

  {#if tab !== 'install' && tab !== 'test'}
    {#if message}
      <p class={message.ok ? 'success' : 'error'} role="status">{message.text}</p>
    {/if}
    <div>
      <button class="primary" type="submit" disabled={choice === null}>
        <Check />{t('action.save')}
      </button>
    </div>
  {/if}
</form>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: none;
  }

  .tabs {
    display: flex;
    gap: 4px;
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    margin-bottom: -1px;
    border: 1px solid transparent;
    border-radius: 6px 6px 0 0;
    background: none;
    color: var(--muted);
  }

  .tabs button[aria-selected='true'] {
    border-color: var(--border);
    border-bottom-color: var(--bg);
    background: var(--bg);
    color: var(--fg);
    font-weight: 600;
  }

  [role='tabpanel'] {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  h3 {
    margin: 8px 0 0;
    font-size: 1rem;
  }

  .engines {
    margin: 0;
    padding-left: 20px;
  }

  .choice {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }

  .outputs {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .outputs .choice {
    align-items: flex-start;
  }

  .outputs small {
    display: block;
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .missing {
    align-items: center;
    flex-wrap: wrap;
  }

  .model {
    font-family: var(--font-mono);
  }

  .muted {
    margin: 0;
    color: var(--muted);
  }

  .warning {
    margin: 0;
    color: var(--fuel-low);
  }
</style>
