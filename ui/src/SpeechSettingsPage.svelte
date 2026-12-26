<script lang="ts">
  // Settings of the speech output for every display, in tabs: whether
  // announcements are spoken and the table of who speaks them, in order
  // (lib/speechTable.ts; the fields of an entry are SpeechEntryForm.svelte),
  // which race events none speaks, and the words Piper pronounces
  // otherwise, with one save for these; installing Piper voices, which acts
  // at once; and a test of the saved table in this browser, as a display
  // goes through it. Administrators only.
  import { tick } from 'svelte';
  import { formatSize } from './lib/format';
  import { confirmDialog } from './lib/confirm';
  import Tabs from './Tabs.svelte';
  import DataTable from './DataTable.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import IconButton from './IconButton.svelte';
  import PronunciationPanel from './PronunciationPanel.svelte';
  import SpeechEntryForm from './SpeechEntryForm.svelte';
  import SpeechTestPanel from './SpeechTestPanel.svelte';
  import VoiceInstallPanel from './VoiceInstallPanel.svelte';
  import {
    type Api,
    type SpeechCache,
    type SpeechChoice,
    type SpeechSettingsReply,
    type Voice,
    failureText,
  } from './lib/api';
  import { languages, type Language, type MessageKey, type Params } from './lib/i18n';
  import { limitParams, limits } from './lib/limits';
  import { arrowAfterMove, moveChoice, type Step } from './lib/reorder';
  import {
    blobClip,
    browserClip,
    browserSynth,
    hasShortForm,
    shortKinds,
    type Clip,
  } from './lib/speech';
  import {
    entryName,
    languageName,
    speechTabs,
    statusText,
    tableNotes,
    toggleKindIn,
    type SpeechTab,
  } from './lib/speechSettings';
  import {
    addEntry,
    changeEntry,
    draftOf,
    entriesProblem,
    entryStatus,
    entryVoice,
    FALLBACK_SECONDS,
    fallbackValid,
    newDraft,
    tableWarnings,
    trialOf,
    type EntryDraft,
    type SpeechEntry,
  } from './lib/speechTable';
  import { trialText } from './lib/speechTest';
  import { pronunciationsOf, wordProblem, wordRows, type WordRow } from './lib/pronunciations';
  import type { Column } from './lib/table';
  import { sayKinds, type SayKind } from './lib/views/say';
  import { poll } from './lib/poll';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Eraser from '@lucide/svelte/icons/eraser';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import { fail, ok, type Outcome } from './lib/notice';
  import { EditorForm } from './lib/editorForm.svelte';
  import SettingsForm from './SettingsForm.svelte';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
    /** Told the tab shown, for the page's "?" link (lib/help.ts). */
    ontabshown?: (tab: SpeechTab) => void;
  }

  let { api, t, language, onloginchange, ontabshown }: Props = $props();

  let tab = $state<SpeechTab>('general');
  $effect(() => ontabshown?.(tab));
  /** The choice being edited; `null` until read. */
  let choice = $state<SpeechChoice | null>(null);
  /** The words pronounced otherwise, as they are edited. */
  let words = $state<WordRow[]>([]);
  /** The seconds an entry has; `null` while the field is empty. */
  let seconds = $state<number | null>(null);
  let engines = $state<SpeechSettingsReply['engines']>({ piper: false, espeak: false });
  let voices = $state<Voice[]>([]);
  /** The settings as saved, and which entries the service skips now. */
  let saved = $state.raw<SpeechSettingsReply | null>(null);
  let paused = $state<SpeechSettingsReply['paused']>([]);
  let message = $state<Outcome | null>(null);

  /** The entry whose fields are open: a new one (`id` `null`) or one of the
   * table, as it was `before` and is now. */
  let editing = $state<{ id: string | null; before: EntryDraft; draft: EntryDraft } | null>(null);
  const edited = $derived(
    editing !== null && JSON.stringify(editing.draft) !== JSON.stringify(editing.before),
  );

  const form = new EditorForm(() => ({
    choice,
    seconds,
    words,
    entry: edited ? editing?.draft : null,
  }));

  const installed = $derived({ engines, voices });
  const notes = $derived(
    choice?.speak
      ? tableNotes(tableWarnings(choice.entries, installed), t, language)
      : { hints: [], warnings: [] },
  );

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  const choiceOf = (reply: SpeechSettingsReply): SpeechChoice => ({
    speak: reply.speak,
    entries: reply.entries,
    fallback_after_s: reply.fallback_after_s,
    muted: reply.muted,
    short: reply.short,
    prepare: reply.prepare,
    pronunciations: reply.pronunciations,
  });

  /** Whether something on the tabs with a Save is not saved. */
  const unsaved = $derived.by(() => {
    if (choice === null || saved === null) return false;
    const now = { ...choice, fallback_after_s: seconds, pronunciations: pronunciationsOf(words) };
    const before = {
      ...choiceOf(saved),
      pronunciations: pronunciationsOf(wordRows(saved.pronunciations)),
    };
    return edited || JSON.stringify(now) !== JSON.stringify(before);
  });

  function take(reply: SpeechSettingsReply) {
    choice = choiceOf(reply);
    words = wordRows(reply.pronunciations);
    seconds = reply.fallback_after_s;
    saved = $state.snapshot(reply);
    engines = reply.engines;
    paused = reply.paused;
  }

  async function load() {
    const [settings, list] = await Promise.all([api.speechSettings(), api.voices()]);
    voices = list;
    take(settings);
  }

  /** How much the speech cache holds; `null` until read. */
  let cache = $state<SpeechCache | null>(null);

  async function loadCache() {
    cache = await api.speechCache();
  }

  /** What changes by itself: the cache, and the entries paused. */
  async function refresh() {
    try {
      const [, settings] = await Promise.all([loadCache(), api.speechSettings()]);
      engines = settings.engines;
      paused = settings.paused;
    } catch (error) {
      message = fail(failed(error));
    }
  }

  // Shown on the general tab, read again while the preparation goes on.
  $effect(() => {
    if (tab !== 'general') return;
    return poll(refresh, 3_000);
  });

  async function clearCache() {
    if (!(await confirmDialog(t, t('speech_settings.cache_confirm'), { danger: true }))) return;
    try {
      await api.clearSpeechCache();
      message = ok(t('speech_settings.cache_cleared'));
      await loadCache();
    } catch (error) {
      message = fail(failed(error));
    }
  }

  /** Reads the voices again, once some were installed or removed. */
  async function reloadVoices() {
    try {
      const [settings, list] = await Promise.all([api.speechSettings(), api.voices()]);
      voices = list;
      engines = settings.engines;
      paused = settings.paused;
    } catch (error) {
      message = fail(failed(error));
    }
  }

  async function save() {
    if (choice === null) return null;
    if (editing !== null && (editing.id === null || edited)) {
      tab = 'general';
      return fail(t('speech_settings.entry_open'));
    }
    const problem = entriesProblem(choice.entries, seconds);
    if (problem !== null || seconds === null) {
      tab = 'general';
      return fail(
        problem === 'fallback_after' || problem === 'too_many' || problem === 'entry_twice'
          ? t(`speech_settings.problem.${problem}`, limitParams)
          : t('api_error.bad_request'),
      );
    }
    if (words.some((row) => wordProblem(words, row) !== null)) {
      tab = 'pronunciation';
      return fail(t('pronunciation.problem'));
    }
    const reply = await api.setSpeechSettings({
      ...choice,
      fallback_after_s: seconds,
      pronunciations: pronunciationsOf(words),
    });
    editing = null;
    take(reply);
  }

  let addButton = $state<HTMLButtonElement>();
  /** The place of the entry moved last, for screen readers. */
  let moved = $state('');

  /** The button at `index` in the cell `column` of the entry `id`. */
  const buttonOf = (id: string, column: string, index: number) =>
    document.querySelectorAll<HTMLButtonElement>(
      `[data-entry="${CSS.escape(id)}"][data-column="${column}"] button`,
    )[index];

  async function move(entry: SpeechEntry, step: Step) {
    if (choice === null) return;
    choice.entries = moveChoice(choice.entries, choice.entries.indexOf(entry), step);
    const count = choice.entries.length;
    const index = choice.entries.findIndex((other) => other.id === entry.id);
    moved = t('speech_settings.moved', {
      entry: entryName(entry, t, language),
      place: index + 1,
      total: count,
    });
    await tick();
    buttonOf(entry.id, 'place', arrowAfterMove(index, count, step) === -1 ? 0 : 1)?.focus();
  }

  function openEntry(entry: SpeechEntry | null) {
    if (choice === null) return;
    const before = entry === null ? newDraft(choice.entries, language) : draftOf(entry);
    editing = { id: entry?.id ?? null, before, draft: before };
  }

  /** Closes the fields of an entry, with the focus back on the button that
   * opened them. */
  async function closeEntry() {
    const id = editing?.id ?? null;
    editing = null;
    await tick();
    (id === null ? addButton : buttonOf(id, 'actions', 1))?.focus();
  }

  function applyEntry() {
    if (choice === null || editing === null) return;
    choice.entries =
      editing.id === null
        ? addEntry(choice.entries, editing.draft)
        : changeEntry(choice.entries, editing.id, editing.draft);
    void closeEntry();
  }

  async function removeEntry(entry: SpeechEntry) {
    if (choice === null) return;
    choice.entries = choice.entries.filter((other) => other.id !== entry.id);
    await tick();
    addButton?.focus();
  }

  const synth = browserSynth();
  let playing: Clip | null = null;
  let trying = $state(false);
  $effect(() => () => playing?.stop());

  const trial = (entry: SpeechEntry) => trialOf(entry, language, voices, synth !== null);

  /** Speaks a sample by `entry`, saved or not, in this browser. */
  async function listen(entry: SpeechEntry) {
    const by = trial(entry);
    if (by === null) return;
    playing?.stop();
    message = null;
    trying = true;
    try {
      const text = trialText(by.language);
      if (by.voice !== null) {
        playing = blobClip(await api.speak(by.language, by.voice.id, text));
      } else if (synth !== null) {
        playing = browserClip(text, by.language, synth);
      }
      void playing?.play();
    } catch (error) {
      message = fail(failed(error));
    } finally {
      trying = false;
    }
  }

  /** The voices that `entry` finds by itself, one for each language of the
   * displays it speaks. */
  function foundVoices(entry: SpeechEntry): string {
    const wanted: readonly string[] = entry.language === null ? languages : [entry.language];
    const found = wanted.map((code) => entryVoice(entry, code, voices)?.id);
    return found.filter((id) => id !== undefined).join(', ');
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

  const entryColumns = $derived<Column<SpeechEntry>[]>([
    { id: 'on', label: t('speech_settings.on') },
    { id: 'place', label: t('speech_settings.place') },
    { id: 'kind', label: t('speech_settings.kind') },
    { id: 'language', label: t('speech_settings.language') },
    { id: 'voice', label: t('speech_settings.voice') },
    { id: 'status', label: t('speech_settings.status') },
    { id: 'actions', label: '' },
  ]);

  const eventColumns = $derived<Column<SayKind>[]>([
    { id: 'event', label: t('speech_settings.event'), sort: (kind) => t(`view.say.${kind}`) },
    { id: 'spoken', label: t('speech_settings.spoken') },
    { id: 'short', label: t('speech_settings.short') },
  ]);
</script>

<SettingsForm
  {t}
  title={t('speech_settings.title')}
  {load}
  onsave={save}
  {failed}
  {form}
  wide
  saves={tab !== 'install' && tab !== 'test'}
  bind:notice={message}
>
  <Tabs
    tabs={speechTabs.map((id) => ({ id, label: t(`speech_settings.tab.${id}`) }))}
    bind:selected={tab}
    label={t('speech_settings.tabs')}
    id="speech"
  >
    <div class="tab-body">
      {#if choice === null}
        <!-- Still loading, as the frame says. -->
      {:else if tab === 'general'}
        <div class="speak">
          <label class="check">
            <input type="checkbox" bind:checked={choice.speak} />
            {t('speech_settings.speak')}
          </label>
          <label class="seconds">
            <span>{t('speech_settings.fallback_after')}</span>
            <input
              type="number"
              bind:value={seconds}
              min={FALLBACK_SECONDS.min}
              max={FALLBACK_SECONDS.max}
              step="1"
              required
              aria-invalid={!fallbackValid(seconds)}
            />
          </label>
        </div>
        <p class="hint">{t('speech_settings.speak_hint')}</p>
        <h3 class="subhead">{t('speech_settings.table')}</h3>
        <p class="hint">
          {t('speech_settings.table_hint', {
            seconds: fallbackValid(seconds) ? seconds : limits.speech_fallback_s_default,
          })}
        </p>
        <DataTable
          rows={choice.entries}
          columns={entryColumns}
          key={(entry) => entry.id}
          {t}
          label={t('speech_settings.table')}
          empty={t('speech_settings.warning.empty')}
          search={false}
          rowClass={(entry) =>
            [entry.on && choice?.speak ? '' : 'dim', entry.id === editing?.id ? 'strong' : ''].join(
              ' ',
            )}
        >
          {#snippet cell(entry, column)}
            {@const name = entryName(entry, t, language)}
            {#if column.id === 'on'}
              <input
                type="checkbox"
                aria-label={t('speech_settings.entry_on', { entry: name })}
                bind:checked={entry.on}
              />
            {:else if column.id === 'place'}
              {@const index = choice?.entries.indexOf(entry) ?? 0}
              <div class="row-actions nowrap place" data-entry={entry.id} data-column="place">
                <span>{index + 1}</span>
                <IconButton
                  icon={ArrowUp}
                  label={t('speech_settings.move_up')}
                  disabled={index === 0}
                  onclick={() => void move(entry, -1)}
                />
                <IconButton
                  icon={ArrowDown}
                  label={t('speech_settings.move_down')}
                  disabled={index === (choice?.entries.length ?? 0) - 1}
                  onclick={() => void move(entry, 1)}
                />
              </div>
            {:else if column.id === 'kind'}
              <span class="nowrap">{t(`speech_settings.kind.${entry.kind}`)}</span>
            {:else if column.id === 'language'}
              <span class="nowrap">
                {entry.language === null
                  ? t('speech_settings.all_languages')
                  : languageName(entry.language, language)}
              </span>
            {:else if column.id === 'voice'}
              {#if entry.kind !== 'piper'}
                <span class="muted">–</span>
              {:else if entry.voice === null}
                {t('speech_settings.automatic')}
                <small class="cell-detail">{foundVoices(entry)}</small>
              {:else}
                <span class="mono voice">{entry.voice}</span>
              {/if}
            {:else if column.id === 'status'}
              {@const status = entryStatus(
                entry,
                choice?.entries ?? [],
                installed,
                paused,
                saved?.entries ?? [],
              )}
              {@const speaks = entry.on && choice?.speak}
              <span
                class={{
                  status: true,
                  warning: speaks && (status.kind === 'voice_missing' || status.kind === 'paused'),
                }}
              >
                {statusText(status, entry, t, language)}
              </span>
            {:else}
              <div class="row-actions nowrap" data-entry={entry.id} data-column="actions">
                <IconButton
                  icon={Play}
                  label={t('speech_settings.listen')}
                  disabled={trying || trial(entry) === null}
                  onclick={() => void listen(entry)}
                />
                <IconButton
                  icon={Pencil}
                  label={t('speech_settings.edit')}
                  disabled={editing !== null}
                  onclick={() => openEntry(entry)}
                />
                <DeleteButton
                  label={t('action.delete')}
                  disabled={editing !== null}
                  onclick={() => void removeEntry(entry)}
                />
              </div>
            {/if}
          {/snippet}
        </DataTable>
        <p class="visually-hidden" role="status">{moved}</p>
        {#each notes.warnings as text (text)}
          <p class="warning">{text}</p>
        {/each}
        {#each notes.hints as text (text)}
          <p class="hint">{text}</p>
        {/each}
        {#if editing !== null}
          <SpeechEntryForm
            {t}
            {language}
            entries={choice.entries}
            {installed}
            id={editing.id}
            bind:draft={editing.draft}
            onapply={applyEntry}
            oncancel={() => void closeEntry()}
          />
        {:else}
          <div>
            <button type="button" bind:this={addButton} onclick={() => openEntry(null)}>
              <Plus />{t('speech_settings.add')}
            </button>
          </div>
        {/if}
        <h3 class="subhead">{t('speech_settings.cache')}</h3>
        <label class="check">
          <input type="checkbox" bind:checked={choice.prepare} />
          {t('speech_settings.prepare')}
        </label>
        <p class="hint">{t('speech_settings.prepare_hint')}</p>
        {#if cache !== null}
          <ul class="cache">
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
      {:else if tab === 'events'}
        <p class="hint">{t('speech_settings.events_hint')}</p>
        {#if !choice.speak}
          <p class="warning">{t('speech_settings.events_off')}</p>
        {/if}
        <div class="row">
          <button type="button" onclick={() => setMuted([])}>
            {t('speech_settings.all_on')}
          </button>
          <button type="button" onclick={() => setMuted([...sayKinds])}>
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
          rows={sayKinds}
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
        {#if saved !== null}
          <SpeechTestPanel {api} {t} {language} {saved} {unsaved} {installed} />
        {/if}
      {:else if tab === 'pronunciation'}
        <PronunciationPanel
          {api}
          {t}
          {language}
          bind:rows={words}
          entries={choice.entries}
          {voices}
          {onloginchange}
        />
      {:else}
        <VoiceInstallPanel
          {api}
          {t}
          {language}
          entries={choice.entries}
          {onloginchange}
          onchange={reloadVoices}
        />
      {/if}
    </div>
  </Tabs>
</SettingsForm>

<style>
  .tab-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .speak {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 32px;
  }

  .seconds {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }

  .seconds input {
    width: 4.5rem;
  }

  .place.row-actions.nowrap {
    align-items: center;
    justify-content: start;
  }

  .nowrap {
    white-space: nowrap;
  }

  /* The longest texts of the table wrap, but not to a word a line. */
  .voice {
    display: inline-block;
    min-width: 10rem;
  }

  .status {
    display: inline-block;
    min-width: 8rem;
  }

  .cache {
    margin: 0;
    padding-left: 20px;
  }

  .row {
    display: flex;
    gap: 8px;
  }
</style>
