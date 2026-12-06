<script lang="ts">
  import {
    ApiError,
    apiErrorText,
    MAX_SESSION_LIFETIME_H,
    MIN_PASSWORD_CHARS,
    MIN_SESSION_LIFETIME_H,
    roles,
    type Api,
    type Role,
    type User,
  } from './lib/api'
  import type { MessageKey, Params } from './lib/i18n'
  import { can } from './lib/permissions'

  interface Props {
    api: Api
    /** The logged-in user. */
    user: User
    t: (key: MessageKey, params?: Params) => string
    /** Which part to show: the own password, or all users (admins only). */
    part: 'password' | 'users'
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void
  }

  let { api, user, t, part, onloginchange }: Props = $props()

  const admin = $derived(part === 'users' && can(user.role, 'manage_users'))

  let current = $state('')
  let next = $state('')
  let repeat = $state('')
  let passwordMessage = $state<{ text: string; ok: boolean } | null>(null)

  let users = $state<User[]>([])
  let usersError = $state<string | null>(null)
  let newName = $state('')
  let newPassword = $state('')
  let newRole = $state<Role>('race_control')
  /** The user whose password the admin is setting, if any. */
  let passwordFor = $state<User | null>(null)
  let otherPassword = $state('')
  let usersMessage = $state<string | null>(null)

  /** How long a new login lasts, in hours; `null` until read. */
  let lifetimeH = $state<number | null>(null)
  let settingsMessage = $state<{ text: string; ok: boolean } | null>(null)

  function failed(error: unknown): string {
    if (error instanceof ApiError && error.code === 'unauthorized') onloginchange()
    return apiErrorText(error, t)
  }

  async function changePassword(event: SubmitEvent) {
    event.preventDefault()
    if (next !== repeat) {
      passwordMessage = { text: t('auth.passwords_differ'), ok: false }
      return
    }
    try {
      await api.changePassword(current, next)
      current = next = repeat = ''
      passwordMessage = { text: t('password.changed'), ok: true }
    } catch (error) {
      passwordMessage = { text: failed(error), ok: false }
    }
  }

  /** Runs a user change, then shows the list as the service has it. */
  async function manage(change: () => Promise<unknown>) {
    usersError = null
    usersMessage = null
    try {
      await change()
    } catch (error) {
      usersError = failed(error)
    }
    try {
      users = await api.users()
    } catch (error) {
      usersError ??= failed(error)
    }
  }

  $effect(() => {
    if (admin) void manage(async () => {})
  })

  $effect(() => {
    if (!admin) return
    api.settings().then(
      (settings) => (lifetimeH = settings.session_lifetime_h),
      (error) => (settingsMessage = { text: failed(error), ok: false }),
    )
  })

  async function saveSettings(event: SubmitEvent) {
    event.preventDefault()
    if (lifetimeH === null) return
    settingsMessage = null
    try {
      const saved = await api.setSettings({ session_lifetime_h: lifetimeH })
      lifetimeH = saved.session_lifetime_h
      settingsMessage = { text: t('settings.saved'), ok: true }
    } catch (error) {
      settingsMessage = { text: failed(error), ok: false }
    }
  }

  function createUser(event: SubmitEvent) {
    event.preventDefault()
    void manage(async () => {
      await api.createUser(newName, newPassword, newRole)
      newName = newPassword = ''
    })
  }

  function deleteUser(other: User) {
    if (!window.confirm(t('users.confirm_delete', { name: other.name }))) return
    void manage(() => api.deleteUser(other.id))
  }

  function setPassword(event: SubmitEvent) {
    event.preventDefault()
    const other = passwordFor
    if (!other) return
    void manage(async () => {
      await api.setPassword(other.id, otherPassword)
      passwordFor = null
      otherPassword = ''
      usersMessage = t('users.password_set', { name: other.name })
    })
  }

  function setRole(other: User, role: Role) {
    void manage(() => api.setRole(other.id, role)).then(() => {
      if (other.id === user.id) onloginchange()
    })
  }
</script>

<section class="account">
  {#if part === 'password'}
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
      <button class="primary" type="submit">{t('password.title')}</button>
    </form>
  {:else if admin}
    <div class="panel">
      <h2>{t('users.title')}</h2>
      {#if usersError}
        <p class="error" role="alert">{usersError}</p>
      {/if}
      {#if usersMessage}
        <p class="success" role="status">{usersMessage}</p>
      {/if}
      <table class="users">
        <thead>
          <tr>
            <th>{t('auth.name')}</th>
            <th>{t('users.role')}</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each users as other (other.id)}
            <tr>
              <td>
                {other.name}
                {#if other.id === user.id}<span class="muted">{t('users.you')}</span>{/if}
              </td>
              <td>
                <select
                  value={other.role}
                  aria-label={t('users.role')}
                  onchange={(event) => setRole(other, event.currentTarget.value as Role)}
                >
                  {#each roles as role (role)}
                    <option value={role}>{t(`role.${role}`)}</option>
                  {/each}
                </select>
              </td>
              <td class="actions">
                {#if other.id !== user.id}
                  <button onclick={() => ((passwordFor = other), (otherPassword = ''))}>
                    {t('users.set_password')}
                  </button>
                  <button onclick={() => deleteUser(other)}>{t('users.delete')}</button>
                {/if}
              </td>
            </tr>
            {#if passwordFor?.id === other.id}
              <tr>
                <td colspan="3">
                  <form class="set-password" onsubmit={setPassword}>
                    <input type="text" hidden autocomplete="username" value={other.name} readonly />
                    <label>
                      <span>{t('users.new_password_for', { name: other.name })}</span>
                      <input
                        type="password"
                        bind:value={otherPassword}
                        autocomplete="new-password"
                        required
                        minlength={MIN_PASSWORD_CHARS}
                      />
                    </label>
                    <button class="primary" type="submit">{t('action.save')}</button>
                    <button type="button" onclick={() => (passwordFor = null)}>
                      {t('action.cancel')}
                    </button>
                  </form>
                </td>
              </tr>
            {/if}
          {/each}
        </tbody>
      </table>

      <form class="create" onsubmit={createUser}>
        <h3>{t('users.create')}</h3>
        <label>
          <span>{t('auth.name')}</span>
          <input bind:value={newName} autocomplete="off" required maxlength="40" />
        </label>
        <label>
          <span>{t('auth.password')}</span>
          <input
            type="password"
            bind:value={newPassword}
            autocomplete="new-password"
            required
            minlength={MIN_PASSWORD_CHARS}
          />
        </label>
        <label>
          <span>{t('users.role')}</span>
          <select bind:value={newRole}>
            {#each roles as role (role)}
              <option value={role}>{t(`role.${role}`)}</option>
            {/each}
          </select>
        </label>
        <button class="primary" type="submit">{t('users.create')}</button>
      </form>
    </div>

    <form class="panel settings" onsubmit={saveSettings}>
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
      <p class="muted hint">{t('settings.session_lifetime_hint')}</p>
      {#if settingsMessage}
        <p class={settingsMessage.ok ? 'success' : 'error'} role="status">{settingsMessage.text}</p>
      {/if}
      <button class="primary" type="submit" disabled={lifetimeH === null}>
        {t('action.save')}
      </button>
    </form>
  {/if}
</section>

<style>
  .account {
    display: flex;
    gap: 24px;
    flex-wrap: wrap;
    align-items: start;
  }

  .users {
    border-collapse: collapse;
    width: 100%;
  }

  .users th {
    text-align: left;
    color: var(--muted);
    font-size: 15px;
    font-weight: 600;
  }

  .users td,
  .users th {
    padding: 8px;
    border-bottom: 1px solid var(--border);
  }

  .actions {
    display: flex;
    gap: 8px;
    justify-content: end;
  }

  .set-password {
    display: flex;
    gap: 8px;
    align-items: end;
    flex-wrap: wrap;
  }

  .set-password label {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .create {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 16px;
  }

  .create h3 {
    margin: 0;
  }

  .muted {
    color: var(--muted);
    margin-left: 6px;
  }

  .settings {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .settings h2 {
    margin: 0;
  }

  .settings label {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .hint {
    margin: 0;
    margin-left: 0;
    font-size: 15px;
  }
</style>
