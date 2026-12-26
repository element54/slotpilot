<script lang="ts">
  // Tries the speech output in this browser: a typical announcement with
  // sample drivers, or a text of one's own, said by the saved speech table
  // as a display would say it (lib/speechEntries.ts), and a report of each
  // entry: who spoke, how long it took and why the others did not.
  import { untrack } from 'svelte';
  import type { Api, SpeechSettingsReply } from './lib/api';
  import { languages, type Language, type MessageKey, type Params } from './lib/i18n';
  import {
    blobSound,
    browserSound,
    browserSynth,
    MAX_TEXT_CHARS,
    unlockBrowserSpeech,
    type Clip,
  } from './lib/speech';
  import type { EntryStep } from './lib/speechEntries';
  import { entryName, languageName } from './lib/speechSettings';
  import { entryVoice, type SpeechInstalled } from './lib/speechTable';
  import {
    conclusion,
    resultText,
    samples,
    spokenSeconds,
    testClip,
    testRows,
    tookMs,
    tookTooLong,
    type TestRow,
    type TestState,
  } from './lib/speechTest';
  import type { Column } from './lib/table';
  import DataTable from './DataTable.svelte';
  import Square from '@lucide/svelte/icons/square';
  import Volume2 from '@lucide/svelte/icons/volume-2';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** The language of the UI. */
    language: Language;
    /** The settings as saved, which the displays go by. */
    saved: SpeechSettingsReply;
    /** The page holds changes that are not saved. */
    unsaved: boolean;
    installed: SpeechInstalled;
  }

  let { api, t, language, saved, unsaved, installed }: Props = $props();

  const synth = browserSynth();

  /** The language spoken; the UI's at first. */
  let spoken = $state<Language>(untrack(() => language));
  const offered = $derived(samples(spoken, saved.short));
  /** The sample chosen, by its index; `null`: a text of one's own. */
  let chosen = $state<number | null>(0);
  let own = $state('');
  const sample = $derived(
    chosen === null ? { text: own.trim(), once: true } : (offered[chosen] ?? offered[0]),
  );

  /** The test under way or the last one, with what it went by. */
  let test = $state.raw<{
    saved: SpeechSettingsReply;
    spoken: Language;
    steps: EntryStep[];
    state: TestState;
  } | null>(null);
  const rows = $derived(
    test?.saved.speak ? testRows(test.saved.entries, test.spoken, test.steps, test.state) : [],
  );

  let playing: Clip | null = null;
  $effect(() => () => playing?.stop());

  function stop() {
    playing?.stop();
    playing = null;
    if (test?.state === 'running') test = { ...test, state: 'stopped' };
  }

  /** Another choice: the report before is not about it. */
  function clear() {
    stop();
    test = null;
  }

  async function speak() {
    if (sample.text === '') return;
    stop();
    unlockBrowserSpeech(synth);
    const clip = testClip(
      saved,
      installed.voices,
      spoken,
      sample,
      {
        service: (request, signal) => api.speakEntry(request, signal),
        sound: blobSound,
        browser:
          synth === null
            ? null
            : (text, language, startMs) => browserSound(text, language, synth, startMs),
      },
      (step) => {
        if (playing === clip && test !== null) test = { ...test, steps: [...test.steps, step] };
      },
    );
    playing = clip;
    test = { saved, spoken, steps: [], state: 'running' };
    await clip.play();
    if (playing !== clip) return;
    playing = null;
    if (test !== null) test = { ...test, state: 'over' };
  }

  function ownKey(event: KeyboardEvent) {
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void speak();
    }
  }

  const columns = $derived<Column<TestRow>[]>([
    { id: 'entry', label: t('speech_test.entry') },
    { id: 'result', label: t('speech_test.result') },
  ]);

  const quiet: readonly TestRow['result'][] = ['off', 'other_language', 'waiting', 'not_asked'];
  const rowClass = ({ result }: TestRow) =>
    result === 'spoken' || result === 'current' ? 'strong' : quiet.includes(result) ? 'dim' : '';
</script>

<p class="hint">{t('speech_test.hint')}</p>
{#if unsaved}
  <p class="warning">{t('speech_test.unsaved')}</p>
{/if}

<div class="settings">
  <label>
    <span>{t('speech_settings.language')}</span>
    <select bind:value={spoken} onchange={clear}>
      {#each languages as code (code)}
        <option value={code}>{languageName(code, language)}</option>
      {/each}
    </select>
  </label>
  <label>
    <span>{t('speech_test.announcement')}</span>
    <select bind:value={chosen} onchange={clear}>
      {#each offered as { text }, index (index)}
        <option value={index}>{text}</option>
      {/each}
      <option value={null}>{t('speech_test.own')}</option>
    </select>
  </label>
  <div class="row">
    <button type="button" class="primary" onclick={speak} disabled={sample.text === ''}>
      <Volume2 />{t('speech_test.speak')}
    </button>
    <button type="button" onclick={stop}><Square />{t('speech_test.stop')}</button>
  </div>
</div>
{#if chosen === null}
  <textarea
    rows="2"
    maxlength={MAX_TEXT_CHARS}
    bind:value={own}
    onkeydown={ownKey}
    placeholder={t('speech_test.own_placeholder')}
    aria-label={t('speech_test.own')}></textarea>
{/if}

{#if test !== null}
  {@const by = test}
  <div role="status">
    {#if by.state === 'stopped'}
      <p class="hint">{t('speech_test.stopped')}</p>
    {:else if by.state === 'over'}
      {@const came = conclusion(rows, by.saved, by.spoken, t, language)}
      <p class={came.ok ? 'success' : 'warning'}>{came.text}</p>
    {/if}
  </div>
  {#if rows.length > 0}
    <DataTable
      {rows}
      {columns}
      key={(row) => row.entry.id}
      {t}
      label={t('speech_test.result')}
      empty=""
      search={false}
      {rowClass}
    >
      {#snippet cell(row, column)}
        {#if column.id === 'entry'}
          {row.place}. {entryName(row.entry, t, language)}
          {#if row.entry.kind === 'piper'}
            <small class="cell-detail">
              {row.entry.voice ?? entryVoice(row.entry, by.spoken, installed.voices)?.id ?? ''}
            </small>
          {/if}
        {:else}
          {@const took = tookMs(row)}
          {resultText(row, by.saved.entries, by.spoken, installed, t, language)}
          {#if took !== null}
            <small class="cell-detail">
              {t('speech_test.after', { time: spokenSeconds(took, language) })}
            </small>
          {/if}
          {#if tookTooLong(row, by.saved)}
            <small class="cell-detail">
              {t('speech_test.too_long', { seconds: by.saved.fallback_after_s })}
            </small>
          {/if}
        {/if}
      {/snippet}
    </DataTable>
  {/if}
{/if}

<style>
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

  textarea {
    box-sizing: border-box;
    width: 100%;
    max-width: 40rem;
    resize: vertical;
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .success {
    margin: 0;
  }
</style>
