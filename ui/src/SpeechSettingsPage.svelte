<script lang="ts">
  // Settings of the speech output for every display, in three tabs:
  // whether displays speak at all, which race events none speaks, and the
  // voice of each language (a Piper model or eSpeak NG). Administrators
  // only; one save for all three.
  import {
    ApiError,
    apiErrorText,
    voicesFor,
    type Api,
    type SpeechChoice,
    type SpeechSettingsReply,
    type Voice,
  } from './lib/api'
  import type { MessageKey, Params } from './lib/i18n'
  import {
    defaultVoice,
    missingVoice,
    speechTabs,
    toggleMuted,
    voiceLanguages,
    withVoice,
    type SpeechTab,
  } from './lib/speechSettings'
  import { serverKinds } from './lib/views/say'

  interface Props {
    api: Api
    t: (key: MessageKey, params?: Params) => string
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void
  }

  let { api, t, onloginchange }: Props = $props()

  let tab = $state<SpeechTab>('general')
  /** The choice being edited; `null` until read. */
  let choice = $state<SpeechChoice | null>(null)
  let engines = $state<SpeechSettingsReply['engines'] | null>(null)
  let voices = $state<Voice[]>([])
  let message = $state<{ text: string; ok: boolean } | null>(null)

  const languages = $derived(voiceLanguages(voices))

  function failed(error: unknown): string {
    if (error instanceof ApiError && error.code === 'unauthorized') onloginchange()
    return apiErrorText(error, t)
  }

  function take(reply: SpeechSettingsReply) {
    choice = { enabled: reply.enabled, muted: reply.muted, voices: reply.voices }
    engines = reply.engines
  }

  async function load() {
    try {
      const [settings, list] = await Promise.all([api.speechSettings(), api.voices()])
      voices = list
      take(settings)
    } catch (error) {
      message = { text: failed(error), ok: false }
    }
  }
  void load()

  async function save(event: SubmitEvent) {
    event.preventDefault()
    if (choice === null) return
    message = null
    try {
      take(await api.setSpeechSettings(choice))
      message = { text: t('settings.saved'), ok: true }
    } catch (error) {
      message = { text: failed(error), ok: false }
    }
  }

  function languageName(language: string): string {
    return language === 'de' || language === 'en' ? t(`language.${language}`) : language
  }

  function voiceLabel(voice: Voice): string {
    return voice.engine === 'espeak-ng' ? 'eSpeak NG' : voice.id
  }

  /** The default choice of `language`, naming the voice that speaks then. */
  function defaultLabel(language: string): string {
    const voice = defaultVoice(voices, language)
    return t('speech_settings.default', { voice: voice === null ? '–' : voiceLabel(voice) })
  }

  function setVoice(language: string, voice: string | null) {
    if (choice !== null) choice = withVoice(choice, language, voice)
  }

  function toggleKind(kind: string) {
    if (choice !== null) choice.muted = toggleMuted(choice.muted, kind)
  }

  function setMuted(muted: string[]) {
    if (choice !== null) choice.muted = muted
  }

  /** Moves between tabs with the arrow keys, as tab lists do. */
  function tabKey(event: KeyboardEvent) {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
    if (step === 0) return
    event.preventDefault()
    const index = (speechTabs.indexOf(tab) + step + speechTabs.length) % speechTabs.length
    tab = speechTabs[index]
    document.getElementById(`speech-tab-${tab}`)?.focus()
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
      <label class="choice">
        <input type="checkbox" bind:checked={choice.enabled} />
        {t('speech_settings.enabled')}
      </label>
      <p class="muted">{t('speech_settings.enabled_hint')}</p>
      {#if engines !== null}
        <h3>{t('speech_settings.engines')}</h3>
        <ul class="engines">
          <li>Piper: {t(engines.piper ? 'speech_settings.found' : 'speech_settings.not_found')}</li>
          <li>
            eSpeak NG: {t(engines.espeak ? 'speech_settings.found' : 'speech_settings.not_found')}
          </li>
        </ul>
        {#if !engines.piper && !engines.espeak}
          <p class="error">{t('view.voice.none')}</p>
        {/if}
      {/if}
    {:else if tab === 'events'}
      <p class="muted">{t('speech_settings.events_hint')}</p>
      {#if !choice.enabled}
        <p class="warning">{t('speech_settings.events_off')}</p>
      {/if}
      <div class="row">
        <button type="button" onclick={() => setMuted([])}>
          {t('speech_settings.all_on')}
        </button>
        <button type="button" onclick={() => setMuted([...serverKinds])}>
          {t('speech_settings.all_off')}
        </button>
      </div>
      <table class="events">
        <thead>
          <tr>
            <th scope="col">{t('speech_settings.event')}</th>
            <th scope="col">{t('speech_settings.spoken')}</th>
          </tr>
        </thead>
        <tbody>
          {#each serverKinds as kind (kind)}
            {@const label = t(`view.say.${kind}`)}
            <tr>
              <td>{label}</td>
              <td>
                <input
                  type="checkbox"
                  aria-label={label}
                  checked={!choice.muted.includes(kind)}
                  onchange={() => toggleKind(kind)}
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="muted">{t('speech_settings.voices_hint')}</p>
      {#if engines !== null && !engines.piper}
        <p class="warning">{t('speech_settings.no_piper')}</p>
      {/if}
      {#each languages as language (language)}
        {@const offered = voicesFor(voices, language)}
        {@const missing = missingVoice(choice.voices, voices, language)}
        <fieldset>
          <legend>{languageName(language)}</legend>
          {#if offered.length === 0}
            <p class="muted">{t('speech_settings.no_voice')}</p>
          {:else}
            <label class="choice">
              <input
                type="radio"
                name={`voice-${language}`}
                checked={choice.voices[language] === undefined}
                onchange={() => setVoice(language, null)}
              />
              {defaultLabel(language)}
            </label>
            {#each offered as voice (voice.id)}
              <label class="choice">
                <input
                  type="radio"
                  name={`voice-${language}`}
                  checked={choice.voices[language] === voice.id}
                  onchange={() => setVoice(language, voice.id)}
                />
                <span class={voice.engine === 'piper' ? 'model' : ''}>{voiceLabel(voice)}</span>
              </label>
            {/each}
          {/if}
          {#if missing !== null}
            <p class="warning">{t('speech_settings.missing', { voice: missing })}</p>
            <button type="button" onclick={() => setVoice(language, null)}>
              {defaultLabel(language)}
            </button>
          {/if}
        </fieldset>
      {/each}
    {/if}
  </div>

  {#if message}
    <p class={message.ok ? 'success' : 'error'} role="status">{message.text}</p>
  {/if}
  <div>
    <button class="primary" type="submit" disabled={choice === null}>{t('action.save')}</button>
  </div>
</form>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 720px;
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
    align-items: center;
    gap: 8px;
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .events {
    border-collapse: collapse;
  }

  .events th,
  .events td {
    padding: 4px 12px 4px 0;
    text-align: left;
  }

  .events tbody tr + tr {
    border-top: 1px solid var(--border);
  }

  fieldset {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin: 0;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 6px;
  }

  legend {
    padding: 0 4px;
    font-weight: 600;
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
