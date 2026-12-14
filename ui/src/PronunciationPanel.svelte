<script lang="ts">
  // The words Piper reads wrong, each with how to write it so that it
  // sounds right; a button speaks it in the voice chosen for its language.
  // Saved with the other speech settings.
  import { failureText, type Api } from './lib/api';
  import { languages, type Language, type MessageKey, type Params } from './lib/i18n';
  import { MAX_WORD_CHARS, withNewRow, wordProblem, type WordRow } from './lib/pronunciations';
  import { blobClip, type Clip } from './lib/speech';
  import IconButton from './IconButton.svelte';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash2 from '@lucide/svelte/icons/trash-2';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** The language of the UI, proposed for a new word. */
    language: Language;
    rows: WordRow[];
    /** The voice chosen for each language on the voices tab. */
    chosen: Record<string, string>;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, language, rows = $bindable(), chosen, onloginchange }: Props = $props();

  let busy = $state(false);
  let error = $state<string | null>(null);
  let playing: Clip | null = null;

  $effect(() => () => playing?.stop());

  /** The languages offered: those of the UI and any other in use. */
  const offered = $derived([...new Set([...languages, ...rows.map((row) => row.language)])]);

  const languageLabel = (code: string) =>
    (languages as readonly string[]).includes(code) ? t(`language.${code as Language}`) : code;

  async function say(row: WordRow) {
    playing?.stop();
    error = null;
    busy = true;
    try {
      const blob = await api.speak(row.language, chosen[row.language] ?? null, row.spoken.trim());
      playing = blobClip(blob);
      void playing.play();
    } catch (problem) {
      error = failureText(problem, t, onloginchange);
    } finally {
      busy = false;
    }
  }
</script>

<p class="muted">{t('pronunciation.hint')}</p>
{#if rows.length === 0}
  <p class="muted">{t('pronunciation.empty')}</p>
{:else}
  <div class="table-frame">
    <table>
      <thead>
        <tr>
          <th>{t('speech_settings.language')}</th>
          <th>{t('pronunciation.word')}</th>
          <th>{t('pronunciation.spoken')}</th>
          <th><span class="visually-hidden">{t('pronunciation.actions')}</span></th>
        </tr>
      </thead>
      <tbody>
        {#each rows as row (row.id)}
          {@const problem = wordProblem(rows, row)}
          <tr>
            <td>
              <select bind:value={row.language} aria-label={t('speech_settings.language')}>
                {#each offered as code (code)}
                  <option value={code}>{languageLabel(code)}</option>
                {/each}
              </select>
            </td>
            <td>
              <input
                type="text"
                bind:value={row.word}
                maxlength={MAX_WORD_CHARS}
                placeholder="Chaos"
                aria-label={t('pronunciation.word')}
                aria-invalid={problem !== null}
              />
              {#if problem !== null}
                <p class="error">{t(`pronunciation.${problem}`)}</p>
              {/if}
            </td>
            <td>
              <input
                type="text"
                bind:value={row.spoken}
                maxlength={MAX_WORD_CHARS}
                placeholder="Kaos"
                aria-label={t('pronunciation.spoken')}
              />
            </td>
            <td>
              <div class="actions">
                <IconButton
                  icon={Play}
                  label={t('speech_test.speak')}
                  onclick={() => say(row)}
                  disabled={busy || row.spoken.trim() === ''}
                />
                <IconButton
                  icon={Trash2}
                  label={t('action.delete')}
                  onclick={() => (rows = rows.filter((other) => other.id !== row.id))}
                />
              </div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}
<div>
  <button type="button" onclick={() => (rows = withNewRow(rows, language))}>
    <Plus />{t('pronunciation.add')}
  </button>
</div>
{#if error !== null}
  <p class="error" role="alert">{error}</p>
{/if}

<style>
  td input {
    box-sizing: border-box;
    width: 100%;
    min-width: 8rem;
  }

  td .error {
    margin: 4px 0 0;
  }

  .actions {
    display: flex;
    gap: 6px;
  }

  .muted {
    margin: 0;
  }
</style>
