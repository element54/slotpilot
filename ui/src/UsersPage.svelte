<script lang="ts">
  // The users of the service, for administrators: a table, and a form of its
  // own to create a user or set another user's password.
  import { confirmDialog } from './lib/confirm';
  import DataTable from './DataTable.svelte';
  import {
    MIN_PASSWORD_CHARS,
    roles,
    type Api,
    type Role,
    type User,
    failureText,
  } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Editor } from './lib/menu';
  import { EditorFill, ListPage } from './lib/listPage.svelte';
  import type { Column } from './lib/table';
  import IconButton from './IconButton.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import KeyRound from '@lucide/svelte/icons/key-round';
  import Trash from '@lucide/svelte/icons/trash';
  import UserPlus from '@lucide/svelte/icons/user-plus';

  interface Props {
    api: Api;
    /** The logged-in user. */
    user: User;
    t: (key: MessageKey, params?: Params) => string;
    /** The form shown instead of the table, as the address names it
     * (`null`: the table). */
    editor: Editor | null;
    /** Opens a form, as a new address. */
    onopen: (editor: Editor) => void;
    /** Goes back to the table. */
    onclose: () => void;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, user, t, editor, onopen, onclose, onloginchange }: Props = $props();

  let users = $state<User[]>([]);

  /** The form shown instead of the table: a new user, or the password of
   * another one; filled once the address names it and the list is there. */
  let form = $state<{ kind: 'new' } | { kind: 'password'; user: User } | null>(null);
  let name = $state('');
  let password = $state('');
  let role = $state<Role>('race_control');
  /** The form's fields as filled, to ask before their changes are lost. */
  const editorForm = new EditorForm(() => [form, name, password, role]);

  const columns = $derived<Column<User>[]>([
    { id: 'name', label: t('auth.name'), sort: (row) => row.name },
    {
      id: 'role',
      label: t('users.role'),
      sort: (row) => t(`role.${row.role}`),
    },
    { id: 'actions', label: '' },
  ]);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  /** The list as the service has it, what went wrong and what was done. */
  const lists = new ListPage(async () => {
    users = await api.users();
  }, failed);

  void lists.change();

  const editors = new EditorFill({
    form: editorForm,
    unknown: () => {
      lists.error = t('table.not_found');
      form = null;
      onclose();
    },
  });

  $effect(() => {
    if (editor === null) form = null;
    editors.follow(editor, lists.loaded, (shown) => {
      let next: NonNullable<typeof form>;
      if (shown.kind === 'new') {
        next = { kind: 'new' };
      } else {
        const other = users.find((row) => String(row.id) === shown.id);
        if (other === undefined || other.id === user.id || shown.kind !== 'password') return false;
        next = { kind: 'password', user: other };
      }
      lists.error = null;
      lists.notice = null;
      name = password = '';
      role = 'race_control';
      form = next;
      return true;
    });
  });

  async function submit(): Promise<boolean> {
    const current = form;
    if (current === null) return false;
    const done =
      current.kind === 'new'
        ? await lists.change(() => api.createUser(name, password, role))
        : await lists.change(() => api.setPassword(current.user.id, password));
    if (!done) return false;
    if (current.kind === 'password') {
      lists.notice = t('users.password_set', { name: current.user.name });
    }
    password = '';
    return true;
  }

  async function deleteUser(other: User) {
    if (
      !(await confirmDialog(t, t('users.confirm_delete', { name: other.name }), {
        confirm: t('action.delete'),
        danger: true,
      }))
    )
      return;
    void lists.change(() => api.deleteUser(other.id));
  }

  function setRole(other: User, next: Role) {
    void lists
      .change(() => api.setRole(other.id, next))
      .then(() => {
        if (other.id === user.id) onloginchange();
      });
  }
</script>

{#if lists.error}
  <p class="error" role="alert" class:over-editor={form !== null}>{lists.error}</p>
{/if}
{#if lists.notice}
  <p class="success" role="status" class:over-editor={form !== null}>{lists.notice}</p>
{/if}

{#snippet tools()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <UserPlus />{t('users.create')}
  </button>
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
      loading={!lists.loaded && lists.error === null}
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
            <IconButton
              icon={KeyRound}
              label={t('users.set_password')}
              onclick={() => onopen({ kind: 'password', id: String(other.id) })}
            />
            <IconButton icon={Trash} label={t('users.delete')} onclick={() => deleteUser(other)} />
          </div>
        {/if}
      {/snippet}
    </DataTable>
  </section>
{:else}
  <EditorPanel
    {t}
    title={form.kind === 'new'
      ? t('users.create')
      : t('users.new_password_for', { name: form.user.name })}
    form={editorForm}
    onsave={submit}
    onback={onclose}
  >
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
  </EditorPanel>
{/if}

<style>
  .muted {
    margin-left: 6px;
  }
</style>
