<script lang="ts">
  // How long the log of race control's commands is kept, for
  // administrators: for good, or a number of days.
  import { MAX_KEEP_DAYS, type Api, failureText } from './lib/api';
  import { deletesMore } from './lib/commandLog';
  import { confirmDialog } from './lib/confirm';
  import { EditorForm } from './lib/editorForm.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import SettingsForm from './SettingsForm.svelte';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called after a change, which may have removed entries. */
    onsaved: () => void;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onsaved, onloginchange }: Props = $props();

  /** As saved; `null`: for good. */
  let saved = $state<number | null>(null);
  let limited = $state(false);
  let days = $state<number | null>(365);
  const form = new EditorForm(() => (limited ? days : null));

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  function show(next: number | null) {
    saved = next;
    limited = next !== null;
    if (next !== null) days = next;
  }

  async function load() {
    show(await api.commandLogKeepDays());
  }

  async function save() {
    const next = limited ? days : null;
    if (limited && next === null) return null;
    if (next !== null && deletesMore(saved, next)) {
      const question = t('command_log.confirm_keep', { count: next });
      if (!(await confirmDialog(t, question, { confirm: t('action.save'), danger: true }))) {
        return null;
      }
    }
    show(await api.setCommandLogKeepDays(next));
    onsaved();
  }
</script>

<SettingsForm
  {t}
  title={t('command_log.keep_title')}
  sub
  {load}
  onsave={save}
  {failed}
  {form}
  saveDisabled={limited && days === null}
>
  <p class="hint">{t('command_log.keep_hint')}</p>
  <label class="check">
    <input type="checkbox" bind:checked={limited} />
    {t('command_log.keep_limited')}
  </label>
  {#if limited}
    <label>
      <span>{t('command_log.keep_days')}</span>
      <input type="number" bind:value={days} min="1" max={MAX_KEEP_DAYS} step="1" required />
    </label>
  {/if}
</SettingsForm>
