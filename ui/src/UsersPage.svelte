<script lang="ts">
  // The users of the service, for administrators: a table, and a form of its
  // own to create a user or set another user's password.
  import DataTable from './DataTable.svelte'
  import {
    ApiError,
    apiErrorText,
    MIN_PASSWORD_CHARS,
    roles,
    type Api,
    type Role,
    type User,
  } from './lib/api'
  import type { MessageKey, Params } from './lib/i18n'
  import type { Column } from './lib/table'

  interface Props {
    api: Api
    /** The logged-in user. */
    user: User
    t: (key: MessageKey, params?: Params) => string
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void
  }

  let { api, user, t, onloginchange }: Props = $props()

  let users = $state<User[]>([])
  let error = $state<string | null>(null)
  let message = $state<string | null>(null)

  /** The form shown instead of the table: a new user, or the password of one. */
  let form = $state<{ kind: 'new' } | { kind: 'password'; user: User } | null>(null)
  let name = $state('')
  let password = $state('')
  let role = $state<Role>('race_control')

  const columns = $derived<Column<User>[]>([
    { id: 'name', label: t('auth.name'), sort: (row) => row.name },
    {
      id: 'role',
      label: t('users.role'),
      sort: (row) => t(`role.${row.role}`),
    },
    { id: 'actions', label: '' },
  ])

  function failed(reason: unknown): string {
    if (reason instanceof ApiError && reason.code === 'unauthorized') onloginchange()
    return apiErrorText(reason, t)
  }

  /** Runs a change, then shows the list as the service has it. */
  async function manage(change: () => Promise<unknown>): Promise<boolean> {
    error = null
    message = null
    let ok = true
    try {
      await change()
    } catch (reason) {
      error = failed(reason)
      ok = false
    }
    try {
      users = await api.users()
    } catch (reason) {
      error ??= failed(reason)
    }
    return ok
  }

  void manage(async () => {})

  function open(next: NonNullable<typeof form>) {
    error = null
    message = null
    name = password = ''
    role = 'race_control'
    form = next
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    const current = form
    if (current === null) return
    const done =
      current.kind === 'new'
        ? await manage(() => api.createUser(name, password, role))
        : await manage(() => api.setPassword(current.user.id, password))
    if (!done) return
    if (current.kind === 'password') {
      message = t('users.password_set', { name: current.user.name })
    }
    form = null
    password = ''
  }

  function deleteUser(other: User) {
    if (!window.confirm(t('users.confirm_delete', { name: other.name }))) return
    void manage(() => api.deleteUser(other.id))
  }

  function setRole(other: User, next: Role) {
    void manage(() => api.setRole(other.id, next)).then(() => {
      if (other.id === user.id) onloginchange()
    })
  }
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
{#if message}
  <p class="success" role="status">{message}</p>
{/if}

{#snippet tools()}
  <button class="primary" onclick={() => open({ kind: 'new' })}>{t('users.create')}</button>
{/snippet}

{#if form === null}
  <section class="list-page">
    <h2>{t('users.title')}</h2>
    <DataTable
      rows={users}
      {columns}
      key={(row) => row.id}
      {t}
      label={t('users.title')}
      empty={t('users.none')}
      toolbar={tools}
      initialSort={{ column: 'name', direction: 'asc' }}
    >
      {#snippet cell(other, column)}
        {#if column.id === 'name'}
          <strong>{other.name}</strong>
          {#if other.id === user.id}<span class="muted">{t('users.you')}</span>{/if}
        {:else if column.id === 'role'}
          <select
            value={other.role}
            aria-label={t('users.role')}
            onchange={(event) => setRole(other, event.currentTarget.value as Role)}
          >
            {#each roles as option (option)}
              <option value={option}>{t(`role.${option}`)}</option>
            {/each}
          </select>
        {:else if other.id !== user.id}
          <div class="row-actions">
            <button onclick={() => open({ kind: 'password', user: other })}>
              {t('users.set_password')}
            </button>
            <button onclick={() => deleteUser(other)}>{t('users.delete')}</button>
          </div>
        {/if}
      {/snippet}
    </DataTable>
  </section>
{:else}
  <form class="panel editor" onsubmit={submit}>
    <div class="editor-head">
      <button type="button" onclick={() => (form = null)}>{t('table.back')}</button>
      <h2>
        {form.kind === 'new'
          ? t('users.create')
          : t('users.new_password_for', { name: form.user.name })}
      </h2>
    </div>
    {#if form.kind === 'new'}
      <label>
        <span>{t('auth.name')}</span>
        <input bind:value={name} autocomplete="off" required maxlength="40" />
      </label>
    {:else}
      <input type="text" hidden autocomplete="username" value={form.user.name} readonly />
    {/if}
    <label>
      <span>{t('auth.password')}</span>
      <input
        type="password"
        bind:value={password}
        autocomplete="new-password"
        required
        minlength={MIN_PASSWORD_CHARS}
      />
    </label>
    {#if form.kind === 'new'}
      <label>
        <span>{t('users.role')}</span>
        <select bind:value={role}>
          {#each roles as option (option)}
            <option value={option}>{t(`role.${option}`)}</option>
          {/each}
        </select>
      </label>
    {/if}
    <div class="buttons">
      <button class="primary" type="submit">
        {form.kind === 'new' ? t('users.create') : t('action.save')}
      </button>
      <button type="button" onclick={() => (form = null)}>{t('action.cancel')}</button>
    </div>
  </form>
{/if}

<style>
  .muted {
    color: var(--muted);
    margin-left: 6px;
  }

  .buttons {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
</style>
