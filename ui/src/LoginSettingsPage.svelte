<script lang="ts">
  // Settings of logins: how long a new login lasts. Administrators only.
  import {
    ApiError,
    apiErrorText,
    MAX_SESSION_LIFETIME_H,
    MIN_SESSION_LIFETIME_H,
    type Api,
  } from './lib/api';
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
  let message = $state<{ text: string; ok: boolean } | null>(null);

  function failed(error: unknown): string {
    if (error instanceof ApiError && error.code === 'unauthorized') onloginchange();
    return apiErrorText(error, t);
  }

  async function load() {
    try {
      lifetimeH = (await api.settings()).session_lifetime_h;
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
      const saved = await api.setSettings({ session_lifetime_h: lifetimeH });
      lifetimeH = saved.session_lifetime_h;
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
  {#if message}
    <p class={message.ok ? 'success' : 'error'} role="status">{message.text}</p>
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
    color: var(--muted);
    font-size: 15px;
  }
</style>
