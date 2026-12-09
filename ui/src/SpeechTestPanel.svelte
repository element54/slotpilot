<script lang="ts">
  // Tries the speech output in this browser: typical announcements with
  // sample drivers, or a text of one's own, spoken by the service (in a
  // voice of the language, as chosen on the voices tab unless picked here)
  // or by the browser. Says how long the service took, since a slow
  // machine is a reason to let the browsers speak.
  import { untrack } from 'svelte';
  import { ApiError, apiErrorText, voicesFor, type Api, type Voice } from './lib/api';
  import { languages, type Language, type MessageKey, type Params } from './lib/i18n';
  import type { SpeechOutput } from './lib/protocol';
  import { browserClip, browserSynth, MAX_TEXT_CHARS, type Clip } from './lib/speech';
  import { defaultVoice } from './lib/speechSettings';
  import { sampleTexts, spokenSeconds } from './lib/speechTest';
  import IconButton from './IconButton.svelte';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import Volume2 from '@lucide/svelte/icons/volume-2';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** The language of the UI. */
    language: Language;
    /** The voices of the service. */
    voices: Voice[];
    /** The voice chosen for each language on the voices tab. */
    chosen: Record<string, string>;
    output: SpeechOutput;
    /** The race events spoken in their short form. */
    short: string[];
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, language, voices, chosen, output, short, onloginchange }: Props = $props();

  const synth = browserSynth();

  /** The language spoken; the UI's at first. */
  let spoken = $state<Language>(untrack(() => language));
  let who = $state<'server' | 'browser'>(
    untrack(() => (output === 'browser' && synth !== null ? 'browser' : 'server')),
  );
  /** The service's voice picked here; `undefined`: as chosen on the voices tab. */
  let picked = $state<string | null | undefined>(undefined);
  let own = $state('');
  let busy = $state(false);
  let message = $state<{ text: string; ok: boolean } | null>(null);

  const samples = $derived(sampleTexts(spoken, short));
  const languageVoices = $derived(voicesFor(voices, spoken));
  const voice = $derived(picked === undefined ? (chosen[spoken] ?? null) : picked);

  function voiceLabel(voice: Voice): string {
    return voice.engine === 'espeak-ng' ? 'eSpeak NG' : voice.id;
  }

  const defaultLabel = $derived.by(() => {
    const voice = defaultVoice(voices, spoken);
    return t('speech_settings.default', { voice: voice === null ? '–' : voiceLabel(voice) });
  });

  /** What plays now, to stop it. */
  let playing: Clip | null = null;

  function stop() {
    playing?.stop();
    playing = null;
  }

  /** Plays the WAV file `blob` once. */
  function blobClip(blob: Blob): Clip {
    const url = URL.createObjectURL(blob);
    const audio = new Audio(url);
    let finish = () => {};
    return {
      play: () =>
        new Promise<void>((resolve) => {
          finish = () => {
            URL.revokeObjectURL(url);
            resolve();
          };
          audio.onended = () => finish();
          audio.onerror = () => finish();
          audio.play().catch(() => finish());
        }),
      stop: () => {
        audio.pause();
        finish();
      },
    };
  }

  async function say(text: string) {
    const trimmed = text.trim();
    if (trimmed === '') return;
    stop();
    message = null;
    busy = true;
    try {
      let clip: Clip;
      if (who === 'browser') {
        if (synth === null) {
          message = { text: t('view.voice.no_browser'), ok: false };
          return;
        }
        clip = browserClip(trimmed, spoken, synth);
        message = { text: t('speech_test.browser_speaks'), ok: true };
      } else {
        const started = performance.now();
        const blob = await api.speak(spoken, voice, trimmed);
        const took = spokenSeconds(performance.now() - started, language);
        clip = blobClip(blob);
        message = { text: t('speech_test.server_took', { time: took }), ok: true };
      }
      playing = clip;
      busy = false;
      await clip.play();
    } catch (error) {
      if (error instanceof ApiError && error.code === 'unauthorized') onloginchange();
      message = { text: apiErrorText(error, t), ok: false };
    } finally {
      busy = false;
    }
  }

  function ownKey(event: KeyboardEvent) {
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void say(own);
    }
  }
</script>

<p class="muted">{t('speech_test.hint')}</p>

<div class="settings">
  <label>
    <span>{t('speech_settings.language')}</span>
    <select bind:value={spoken} onchange={() => (picked = undefined)}>
      {#each languages as code (code)}
        <option value={code}>{t(`language.${code}`)}</option>
      {/each}
    </select>
  </label>
  <fieldset class="who">
    <legend>{t('speech_test.who')}</legend>
    <label class="choice">
      <input type="radio" name="test-who" value="server" bind:group={who} />
      {t('speech_settings.output.server')}
    </label>
    <label class="choice">
      <input
        type="radio"
        name="test-who"
        value="browser"
        bind:group={who}
        disabled={synth === null}
      />
      {t('speech_settings.output.browser')}
    </label>
  </fieldset>
  {#if who === 'server'}
    <label>
      <span>{t('speech_settings.voice')}</span>
      <select
        value={voice ?? ''}
        onchange={(event) => (picked = event.currentTarget.value || null)}
        disabled={languageVoices.length === 0}
      >
        <option value="">{defaultLabel}</option>
        {#each languageVoices as option (option.id)}
          <option value={option.id}>{voiceLabel(option)}</option>
        {/each}
      </select>
    </label>
  {/if}
</div>
{#if who === 'server' && languageVoices.length === 0}
  <p class="warning">{t('view.voice.none')}</p>
{/if}

<h3>{t('speech_test.samples')}</h3>
<ul class="samples">
  {#each samples as sample (sample)}
    <li>
      <IconButton
        icon={Play}
        label={t('speech_test.speak')}
        onclick={() => say(sample)}
        disabled={busy}
      />
      <span>{sample}</span>
    </li>
  {/each}
</ul>

<h3>{t('speech_test.own')}</h3>
<textarea
  rows="2"
  maxlength={MAX_TEXT_CHARS}
  bind:value={own}
  onkeydown={ownKey}
  placeholder={t('speech_test.own_placeholder')}
  aria-label={t('speech_test.own')}></textarea>
<div class="row">
  <button
    type="button"
    class="primary"
    onclick={() => say(own)}
    disabled={busy || own.trim() === ''}
  >
    <Volume2 />{busy ? '…' : t('speech_test.speak')}
  </button>
  <button type="button" onclick={stop}><Square />{t('speech_test.stop')}</button>
</div>

{#if message}
  <p class={message.ok ? 'success' : 'error'} role="status">{message.text}</p>
{/if}

<style>
  h3 {
    margin: 8px 0 0;
    font-size: 1rem;
  }

  .settings {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 16px;
  }

  .settings label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .who {
    display: flex;
    gap: 12px;
  }

  .who .choice {
    flex-direction: row;
    align-items: center;
    gap: 6px;
  }

  .samples {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .samples li {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  textarea {
    width: 100%;
    max-width: 40rem;
    font: inherit;
  }

  .row {
    display: flex;
    gap: 8px;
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
