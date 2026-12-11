<script lang="ts">
  // API tokens for programs, for administrators: a table, a form of its own
  // to make one, its secret shown once after making it, and revoking.
  import { changeThenReload } from './lib/change';
  import { confirmDialog } from './lib/confirm';
  import DataTable from './DataTable.svelte';
  import {
    roles,
    type Api,
    type ApiToken,
    type NewApiToken,
    type Role,
    failureText,
  } from './lib/api';
  import { formatWhen } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import type { Editor } from './lib/menu';
  import type { Column } from './lib/table';
  import { authorizationHeader, curlExample, expiryChoices, tokenState } from './lib/tokens';
  import CorsOrigins from './CorsOrigins.svelte';
  import IconButton from './IconButton.svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Check from '@lucide/svelte/icons/check';
  import Copy from '@lucide/svelte/icons/copy';
  import CopyCheck from '@lucide/svelte/icons/copy-check';
  import KeyRound from '@lucide/svelte/icons/key-round';
  import Trash from '@lucide/svelte/icons/trash';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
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

  let { api, t, language, editor, onopen, onclose, onloginchange }: Props = $props();

  let tokens = $state<ApiToken[]>([]);
  let loaded = $state(false);
  let error = $state<string | null>(null);
  /** The token just made, with its secret, until the page is left or the
   * secret dismissed: it is never shown again. */
  let made = $state<NewApiToken | null>(null);
  let copied = $state(false);
  let secretField: HTMLInputElement | undefined = $state();

  let name = $state('');
  let role = $state<Role>('race_control');
  /** Days until it expires, as the select's value; `''`: never. */
  let expiry = $state('');

  const formShown = $derived(editor?.kind === 'new');

  const when = (moment: string | null) =>
    moment === null ? t('tokens.never') : formatWhen(moment, language);

  const columns = $derived<Column<ApiToken>[]>([
    { id: 'name', label: t('tokens.name'), sort: (row) => row.name },
    { id: 'role', label: t('users.role'), sort: (row) => t(`role.${row.role}`) },
    {
      id: 'created',
      label: t('tokens.created'),
      sort: (row) => row.created_at,
      text: (row) => when(row.created_at),
    },
    { id: 'created_by', label: t('tokens.created_by'), sort: (row) => row.created_by },
    {
      id: 'last_used',
      label: t('tokens.last_used'),
      sort: (row) => row.last_used_at,
      text: (row) => when(row.last_used_at),
    },
    {
      id: 'expires',
      label: t('tokens.expires'),
      sort: (row) => row.expires_at,
      text: (row) => when(row.expires_at),
    },
    { id: 'actions', label: '' },
  ]);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  /** Runs a change, then shows the list as the service has it. */
  async function manage(change: () => Promise<unknown>): Promise<boolean> {
    error = null;
    const outcome = await changeThenReload(
      change,
      async () => {
        tokens = await api.tokens();
        loaded = true;
      },
      failed,
    );
    error = outcome.error;
    return outcome.ok;
  }

  void manage(async () => {});

  $effect(() => {
    if (editor === null) return;
    if (editor.kind !== 'new') {
      error = t('table.not_found');
      onclose();
      return;
    }
    error = null;
    name = '';
    role = 'race_control';
    expiry = '';
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    const days = expiry === '' ? null : Number(expiry);
    const answer: { made?: NewApiToken } = {};
    const done = await manage(async () => {
      answer.made = await api.createToken(name, role, days);
    });
    if (!done || answer.made === undefined) return;
    made = answer.made;
    copied = false;
    onclose();
  }

  async function copySecret() {
    if (made === null) return;
    try {
      await navigator.clipboard.writeText(made.secret);
      copied = true;
    } catch {
      // No clipboard outside secure contexts (plain http on the LAN):
      // select the secret so that it can be copied by hand.
      secretField?.select();
    }
  }

  async function revoke(token: ApiToken) {
    const question = t('tokens.confirm_revoke', { name: token.name });
    if (!(await confirmDialog(t, question, { confirm: t('tokens.revoke'), danger: true }))) return;
    if (made?.token.id === token.id) made = null;
    void manage(() => api.revokeToken(token.id));
  }
</script>

{#if error}
  <p class="error" role="alert" class:over-editor={formShown}>{error}</p>
{/if}

{#snippet tools()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <KeyRound />{t('tokens.create')}
  </button>
{/snippet}

{#if !formShown}
  <section class="list-page">
    <h2>{t('tokens.title')}</h2>
    <p class="hint">
      {t('tokens.hint')}
      <code>{authorizationHeader(t('tokens.placeholder'))}</code>
    </p>
    <p class="hint">
      {t('tokens.hint_login')}
      <a href="/api/docs/" target="_blank" rel="noopener">{t('tokens.docs')}</a>
    </p>
    {#if made}
      <div class="panel secret" role="status">
        <h3>{t('tokens.made', { name: made.token.name })}</h3>
        <p class="error">{t('tokens.shown_once')}</p>
        <div class="secret-row">
          <input
            bind:this={secretField}
            readonly
            value={made.secret}
            aria-label={t('tokens.secret')}
            onfocus={(event) => event.currentTarget.select()}
          />
          <button onclick={copySecret}>
            {#if copied}<CopyCheck />{t('tokens.copied')}{:else}<Copy />{t('tokens.copy')}{/if}
          </button>
        </div>
        <p class="hint">{t('tokens.example')}</p>
        <code>{curlExample(location.origin, made.secret)}</code>
        <div class="buttons">
          <button class="primary" onclick={() => (made = null)}><Check />{t('tokens.done')}</button>
        </div>
      </div>
    {/if}
    <DataTable
      rows={tokens}
      {columns}
      key={(row) => row.id}
      {t}
      label={t('tokens.title')}
      empty={t('tokens.none')}
      loading={!loaded && error === null}
      toolbar={tools}
      initialSort={{ column: 'created', direction: 'desc' }}
    >
      {#snippet cell(token, column)}
        {#if column.id === 'name'}
          <strong>{token.name}</strong>
        {:else if column.id === 'role'}
          {t(`role.${token.role}`)}
        {:else if column.id === 'created'}
          {when(token.created_at)}
        {:else if column.id === 'created_by'}
          {token.created_by}
        {:else if column.id === 'last_used'}
          {when(token.last_used_at)}
        {:else if column.id === 'expires'}
          {when(token.expires_at)}
          {#if tokenState(token) === 'expired'}
            <span class="expired">{t('tokens.expired')}</span>
          {/if}
        {:else}
          <div class="row-actions">
            <IconButton icon={Trash} label={t('tokens.revoke')} onclick={() => revoke(token)} />
          </div>
        {/if}
      {/snippet}
    </DataTable>
    <CorsOrigins {api} {t} {onloginchange} />
  </section>
{:else}
  <form class="panel editor" onsubmit={submit}>
    <div class="editor-head">
      <button type="button" onclick={onclose}><ArrowLeft />{t('table.back')}</button>
      <h2>{t('tokens.create')}</h2>
    </div>
    <label>
      <span>{t('tokens.name')}</span>
      <input bind:value={name} autocomplete="off" required maxlength="40" />
    </label>
    <label>
      <span>{t('users.role')}</span>
      <select bind:value={role}>
        {#each roles as option (option)}
          <option value={option}>{t(`role.${option}`)}</option>
        {/each}
      </select>
    </label>
    <label>
      <span>{t('tokens.expires')}</span>
      <select bind:value={expiry}>
        {#each expiryChoices as days (days)}
          <option value={days === null ? '' : String(days)}>
            {days === null ? t('tokens.never') : t('tokens.after_days', { days })}
          </option>
        {/each}
      </select>
    </label>
    <p class="hint">{t('tokens.form_hint')}</p>
    <div class="buttons">
      <button class="primary" type="submit"><KeyRound />{t('tokens.create')}</button>
      <button type="button" onclick={onclose}><X />{t('action.cancel')}</button>
    </div>
  </form>
{/if}

<style>
  .list-page > .hint {
    margin-bottom: 8px;
  }

  code {
    font-family: var(--font-mono);
    overflow-wrap: anywhere;
  }

  .secret {
    max-width: 720px;
    margin-bottom: 16px;
  }

  .secret h3 {
    margin: 0;
  }

  .secret-row {
    display: flex;
    gap: 8px;
  }

  .secret-row input {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
  }

  .secret code {
    font-size: var(--text-sm);
  }

  .expired {
    margin-left: 6px;
    color: var(--paused-fg);
    font-weight: 600;
  }
</style>
