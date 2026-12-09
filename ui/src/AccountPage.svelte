<script lang="ts">
  import { ApiError, apiErrorText, MIN_PASSWORD_CHARS, type Api, type User } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';

  interface Props {
    api: Api;
    /** The logged-in user. */
    user: User;
    t: (key: MessageKey, params?: Params) => string;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, user, t, onloginchange }: Props = $props();

  let current = $state('');
  let next = $state('');
  let repeat = $state('');
  let passwordMessage = $state<{ text: string; ok: boolean } | null>(null);

  function failed(error: unknown): string {
    if (error instanceof ApiError && error.code === 'unauthorized') onloginchange();
    return apiErrorText(error, t);
  }

  async function changePassword(event: SubmitEvent) {
    event.preventDefault();
    if (next !== repeat) {
      passwordMessage = { text: t('auth.passwords_differ'), ok: false };
      return;
    }
    try {
      await api.changePassword(current, next);
      current = next = repeat = '';
      passwordMessage = { text: t('password.changed'), ok: true };
    } catch (error) {
      passwordMessage = { text: failed(error), ok: false };
    }
  }
  import KeyRound from '@lucide/svelte/icons/key-round';
</script>

<form class="panel" onsubmit={changePassword}>
  <h2>{t('password.title')}</h2>
  <input type="text" hidden autocomplete="username" value={user.name} readonly />
  <label>
    <span>{t('password.current')}</span>
    <input type="password" bind:value={current} autocomplete="current-password" required />
  </label>
  <label>
    <span>{t('password.new')}</span>
    <input
      type="password"
      bind:value={next}
      autocomplete="new-password"
      required
      minlength={MIN_PASSWORD_CHARS}
    />
  </label>
  <label>
    <span>{t('auth.password_repeat')}</span>
    <input type="password" bind:value={repeat} autocomplete="new-password" required />
  </label>
  {#if passwordMessage}
    <p class={passwordMessage.ok ? 'success' : 'error'} role="status">{passwordMessage.text}</p>
  {/if}
  <button class="primary" type="submit"><KeyRound />{t('password.title')}</button>
</form>
