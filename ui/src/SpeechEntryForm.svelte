<script lang="ts">
  // The fields of one entry of the speech table, new or edited, below the
  // table: what speaks, which language, and for Piper which voice. Not a
  // form of its own, as the settings page around it is one; "Apply" takes
  // it into the table, which is saved with the page.
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { limitParams } from './lib/limits';
  import { languageName, voiceLanguages } from './lib/speechSettings';
  import {
    draftProblem,
    piperVoices,
    speechKinds,
    withKind,
    withLanguage,
    type EntryDraft,
    type SpeechEntry,
    type SpeechInstalled,
  } from './lib/speechTable';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** The table as it is edited. */
    entries: readonly SpeechEntry[];
    installed: SpeechInstalled;
    /** The entry edited; `null` for a new one. */
    id: string | null;
    draft: EntryDraft;
    onapply: () => void;
    oncancel: () => void;
  }

  let {
    t,
    language,
    entries,
    installed,
    id,
    draft = $bindable(),
    onapply,
    oncancel,
  }: Props = $props();

  let kindField: HTMLSelectElement;
  $effect(() => {
    kindField.focus();
    // The whole form, which opens below the table.
    kindField.closest('fieldset')?.scrollIntoView({ block: 'nearest' });
  });

  const problem = $derived(draftProblem(entries, draft, id));
  const offered = $derived.by(() => {
    const known = voiceLanguages(installed.voices);
    const own = draft.language;
    return own === null || known.includes(own) ? known : [...known, own];
  });
  const voices = $derived(
    draft.language === null ? [] : piperVoices(installed.voices, draft.language),
  );
  /** The entry's voice is not installed (any more). */
  const missing = $derived(
    draft.voice !== null && !voices.some((voice) => voice.id === draft.voice) ? draft.voice : null,
  );
</script>

<fieldset class="form entry-form">
  <legend>{t(id === null ? 'speech_settings.add' : 'speech_settings.edit_entry')}</legend>
  <div class="entry-fields">
    <label>
      <span>{t('speech_settings.kind')}</span>
      <select
        bind:this={kindField}
        bind:value={() => draft.kind, (kind) => (draft = withKind(draft, kind))}
      >
        {#each speechKinds as kind (kind)}
          <option value={kind}>{t(`speech_settings.kind.${kind}`)}</option>
        {/each}
      </select>
    </label>
    <label>
      <span>{t('speech_settings.language')}</span>
      <select
        bind:value={
          () => draft.language ?? '', (code) => (draft = withLanguage(draft, code || null))
        }
      >
        <option value="">{t('speech_settings.all_languages')}</option>
        {#each offered as code (code)}
          <option value={code}>{languageName(code, language)}</option>
        {/each}
      </select>
    </label>
    {#if draft.kind === 'piper'}
      <label>
        <span>{t('speech_settings.voice')}</span>
        <select
          bind:value={
            () => draft.voice ?? '', (voice) => (draft = { ...draft, voice: voice || null })
          }
        >
          <option value="">
            {voices.length > 0
              ? t('speech_settings.automatic_voice', { voice: voices[0].id })
              : t('speech_settings.automatic')}
          </option>
          {#each voices as voice (voice.id)}
            <option value={voice.id}>{voice.id}</option>
          {/each}
          {#if missing !== null}
            <option value={missing}>{t('speech_settings.voice_gone', { voice: missing })}</option>
          {/if}
        </select>
      </label>
    {/if}
  </div>
  <p class="hint">{t(`speech_settings.kind_hint.${draft.kind}`)}</p>
  {#if draft.kind === 'piper' && installed.engines.piper && draft.language !== null && voices.length === 0}
    <p class="hint">
      {t('speech_settings.get_voices', { tab: t('speech_settings.tab.install') })}
    </p>
  {/if}
  {#if problem !== null}
    <p class="error" role="alert">
      {problem === 'too_many' || problem === 'entry_twice'
        ? t(`speech_settings.problem.${problem}`, limitParams)
        : t('api_error.bad_request')}
    </p>
  {/if}
  <div class="buttons">
    <button type="button" disabled={problem !== null} onclick={onapply}>
      <Check />{t('speech_settings.apply')}
    </button>
    <button type="button" onclick={oncancel}><X />{t('action.cancel')}</button>
  </div>
</fieldset>

<style>
  .entry-fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(200px, 100%), 1fr));
    gap: 12px;
  }
</style>
