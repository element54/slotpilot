<script lang="ts">
  // Settings of logins: how long a new login lasts, and race control open
  // to everyone without a login. Administrators only.
  import { MAX_SESSION_LIFETIME_H, MIN_SESSION_LIFETIME_H, type Api, failureText } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import Check from '@lucide/svelte/icons/check';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, onloginchange }: Props = $props();

  /** How long a new login lasts, in hours; `null` until read. */
  let lifetimeH = $state<number | null>(null);
  /** Race control open to everyone without a login. */
  let open = $state(false);
  let message = $state<{ text: string; ok: boolean } | null>(null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  async function load() {
    try {
      const settings = await api.settings();
      lifetimeH = settings.session_lifetime_h;
      open = settings.open_race_control;
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }
  void load();

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (lifetimeH === null) return;
    message = null;
    try {
      const saved = await api.setSettings({
        session_lifetime_h: lifetimeH,
        open_race_control: open,
      });
      lifetimeH = saved.session_lifetime_h;
      open = saved.open_race_control;
      message = { text: t('settings.saved'), ok: true };
    } catch (error) {
      message = { text: failed(error), ok: false };
    }
  }
</script>

<form class="panel" onsubmit={save}>
  <h2>{t('settings.login_title')}</h2>
  <label>
    <span>{t('settings.session_lifetime')}</span>
    <input
      type="number"
      bind:value={lifetimeH}
      min={MIN_SESSION_LIFETIME_H}
      max={MAX_SESSION_LIFETIME_H}
      step="1"
      required
      disabled={lifetimeH === null}
    />
  </label>
  <p class="muted">{t('settings.session_lifetime_hint')}</p>
  <label class="check">
    <input type="checkbox" bind:checked={open} disabled={lifetimeH === null} />
    {t('settings.open_race_control')}
  </label>
  <p class="warning">{t('settings.open_race_control_hint')}</p>
  {#if message}
    <p class={message.ok ? 'success' : 'error'} role={message.ok ? 'status' : 'alert'}>
      {message.text}
    </p>
  {/if}
  <div>
    <button class="primary" type="submit" disabled={lifetimeH === null}>
      <Check />{t('action.save')}
    </button>
  </div>
</form>

<style>
  form {
    max-width: 640px;
  }

  .muted {
    font-size: var(--text-base);
  }
</style>
