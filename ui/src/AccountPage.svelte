<script lang="ts">
  import { MIN_PASSWORD_CHARS, type Api, type User, failureText } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { fail, ok, type Outcome } from './lib/notice';
  import Notice from './Notice.svelte';
  import KeyRound from '@lucide/svelte/icons/key-round';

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
  let passwordMessage = $state<Outcome | null>(null);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  async function changePassword(event: SubmitEvent) {
    event.preventDefault();
    passwordMessage = null;
    if (next !== repeat) {
      passwordMessage = fail(t('auth.passwords_differ'));
      return;
    }
    try {
      await api.changePassword(current, next);
      current = next = repeat = '';
      passwordMessage = ok(t('password.changed'));
    } catch (error) {
      passwordMessage = fail(failed(error));
    }
  }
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
  <Notice notice={passwordMessage} />
  <button class="primary" type="submit"><KeyRound />{t('password.title')}</button>
</form>
