<script lang="ts">
  import { limits } from './lib/limits';
  import { ApiError, apiErrorText, MIN_PASSWORD_CHARS, type Api, type Me } from './lib/api';
  import { retypePassword } from './lib/authForm';
  import type { MessageKey, Params } from './lib/i18n';
  import LogIn from '@lucide/svelte/icons/log-in';
  import UserPlus from '@lucide/svelte/icons/user-plus';

  interface Props {
    /** `setup`: create the first administrator; `login`: log in. */
    mode: 'setup' | 'login';
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** Called with the new state after a successful setup or login. */
    ondone: (me: Me) => void;
  }

  let { mode, api, t, ondone }: Props = $props();

  let name = $state('');
  let password = $state('');
  let repeat = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);
  let passwordField = $state<HTMLInputElement>();

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (mode === 'setup' && password !== repeat) {
      error = t('auth.passwords_differ');
      return;
    }
    busy = true;
    error = null;
    try {
      ondone(mode === 'setup' ? await api.setup(name, password) : await api.login(name, password));
    } catch (failure) {
      // Someone else created the first administrator meanwhile.
      if (mode === 'setup' && failure instanceof ApiError && failure.code === 'setup_done') {
        ondone({ state: 'logged_out', open_race_control: false });
        return;
      }
      error = apiErrorText(failure, t);
      // A refused login asks for the password again; the name stays.
      if (retypePassword(mode, failure)) {
        password = '';
        passwordField?.focus();
      }
    } finally {
      busy = false;
    }
  }
</script>

<form class="panel" onsubmit={submit}>
  <h2>{t(mode === 'setup' ? 'auth.setup' : 'auth.login')}</h2>
  {#if mode === 'setup'}
    <p>{t('auth.setup_hint')}</p>
  {/if}
  <label>
    <span>{t('auth.name')}</span>
    <input bind:value={name} autocomplete="username" required maxlength={limits.user_name_chars} />
  </label>
  <label>
    <span>{t('auth.password')}</span>
    <input
      type="password"
      bind:this={passwordField}
      bind:value={password}
      autocomplete={mode === 'setup' ? 'new-password' : 'current-password'}
      required
      minlength={mode === 'setup' ? MIN_PASSWORD_CHARS : undefined}
    />
  </label>
  {#if mode === 'setup'}
    <label>
      <span>{t('auth.password_repeat')}</span>
      <input type="password" bind:value={repeat} autocomplete="new-password" required />
    </label>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <button class="primary" type="submit" disabled={busy}>
    {#if mode === 'setup'}<UserPlus />{:else}<LogIn />{/if}
    {t(mode === 'setup' ? 'auth.setup' : 'auth.login')}
  </button>
</form>
