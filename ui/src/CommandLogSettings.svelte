<script lang="ts">
  // How long the log of race control's commands is kept, for
  // administrators: for good, or a number of days.
  import { MAX_KEEP_DAYS, type Api, failureText } from './lib/api';
  import { deletesMore } from './lib/commandLog';
  import { confirmDialog } from './lib/confirm';
  import type { MessageKey, Params } from './lib/i18n';
  import Check from '@lucide/svelte/icons/check';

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
  let loaded = $state(false);
  let limited = $state(false);
  let days = $state<number | null>(365);
  let message = $state<{ text: string; ok: boolean } | null>(null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  function show(next: number | null) {
    saved = next;
    limited = next !== null;
    if (next !== null) days = next;
    loaded = true;
  }

  async function load() {
    try {
      show(await api.commandLogKeepDays());
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }
  void load();

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const next = limited ? days : null;
    if (limited && next === null) return;
    if (next !== null && deletesMore(saved, next)) {
      const question = t('command_log.confirm_keep', { count: next });
      if (!(await confirmDialog(t, question, { confirm: t('action.save'), danger: true }))) return;
    }
    message = null;
    try {
      show(await api.setCommandLogKeepDays(next));
      message = { text: t('settings.saved'), ok: true };
      onsaved();
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }
</script>

<form class="panel" onsubmit={save}>
  <h3>{t('command_log.keep_title')}</h3>
  <p class="hint">{t('command_log.keep_hint')}</p>
  <label class="check">
    <input type="checkbox" bind:checked={limited} disabled={!loaded} />
    {t('command_log.keep_limited')}
  </label>
  {#if limited}
    <label>
      <span>{t('command_log.keep_days')}</span>
      <input type="number" bind:value={days} min="1" max={MAX_KEEP_DAYS} step="1" required />
    </label>
  {/if}
  {#if message}
    <p class={message.ok ? 'success' : 'error'} role={message.ok ? 'status' : 'alert'}>
      {message.text}
    </p>
  {/if}
  <div>
    <button type="submit" disabled={!loaded}><Check />{t('action.save')}</button>
  </div>
</form>

<style>
  form {
    max-width: 720px;
    margin-top: 16px;
  }

  h3 {
    margin: 0;
  }
</style>
