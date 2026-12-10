<script lang="ts">
  import DataTable from './DataTable.svelte';
  import IconButton from './IconButton.svelte';
  import {
    ApiError,
    apiErrorText,
    type Api,
    type Driver,
    type Team,
    type TeamInput,
  } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { suggestShortName } from './lib/lanes';
  import { sameEditor, type Editor } from './lib/menu';
  import type { Column } from './lib/table';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Check from '@lucide/svelte/icons/check';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash from '@lucide/svelte/icons/trash';
  import X from '@lucide/svelte/icons/x';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    /** The form shown instead of the table (`null`: the table). */
    editor: Editor | null;
    onopen: (editor: Editor) => void;
    onclose: () => void;
    onloginchange: () => void;
  }

  let { api, t, editor, onopen, onclose, onloginchange }: Props = $props();

  let teams = $state<Team[]>([]);
  let drivers = $state<Driver[]>([]);
  let error = $state<string | null>(null);

  const emptyTeam = (): TeamInput => ({
    name: '',
    short_name: '',
    spoken_name: null,
    members: [],
  });

  /** The team being edited (`null`: a new one) and the form's values. */
  let editing = $state<number | null>(null);
  let team = $state<TeamInput>(emptyTeam());
  let shortNameSuggested = $state(true);

  let loaded = $state(false);
  let filled: Editor | null = null;
  let ready = $state(false);
  const formOpen = $derived(editor !== null && ready);

  $effect(() => {
    const shown = editor;
    if (shown === null) {
      filled = null;
      ready = false;
      return;
    }
    if (!loaded || sameEditor(filled, shown)) return;
    filled = shown;
    if (shown.kind === 'new') {
      fill(null);
    } else {
      const found = teams.find((row) => String(row.id) === shown.id);
      if (found === undefined || shown.kind !== 'edit') {
        error = t('table.not_found');
        onclose();
        return;
      }
      fill(found);
    }
    ready = true;
  });

  const driverName = (id: number) => drivers.find((d) => d.id === id)?.name ?? '–';

  const columns = $derived<Column<Team>[]>([
    { id: 'name', label: t('driver.name'), sort: (row) => row.name },
    { id: 'short_name', label: t('roster.short_name'), sort: (row) => row.short_name },
    {
      id: 'members',
      label: t('teams.members'),
      sort: (row) => row.members.map(driverName).join(', '),
    },
    { id: 'actions', label: '' },
  ]);

  function failed(reason: unknown): string {
    if (reason instanceof ApiError && reason.code === 'unauthorized') onloginchange();
    return apiErrorText(reason, t);
  }

  /** Runs a change, then shows the lists as the service has them. */
  async function change(work: () => Promise<unknown>): Promise<boolean> {
    error = null;
    let ok = true;
    try {
      await work();
    } catch (reason) {
      error = failed(reason);
      ok = false;
    }
    try {
      [teams, drivers] = await Promise.all([api.teams(), api.drivers()]);
      loaded = true;
    } catch (reason) {
      error ??= failed(reason);
    }
    return ok;
  }

  void change(async () => {});

  function fill(existing: Team | null) {
    editing = existing?.id ?? null;
    team =
      existing === null
        ? emptyTeam()
        : {
            name: existing.name,
            short_name: existing.short_name,
            spoken_name: existing.spoken_name,
            members: [...existing.members],
          };
    shortNameSuggested = existing === null;
  }

  function nameTyped() {
    if (shortNameSuggested) team.short_name = suggestShortName(team.name) ?? '';
  }

  function move(index: number, by: number) {
    const members = [...team.members];
    const [moved] = members.splice(index, 1);
    members.splice(index + by, 0, moved);
    team.members = members;
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const input = { ...team, spoken_name: team.spoken_name?.trim() || null };
    const id = editing;
    const saved = await change(() =>
      id === null ? api.createTeam(input) : api.updateTeam(id, input),
    );
    if (saved) onclose();
  }

  function remove(existing: Team) {
    if (!window.confirm(t('roster.confirm_delete', { name: existing.name }))) return;
    void change(() => api.deleteTeam(existing.id));
  }
</script>

{#if error}
  <p class="error" role="alert" class:over-editor={formOpen}>{error}</p>
{/if}

{#snippet tools()}
  <button class="primary" onclick={() => onopen({ kind: 'new' })}>
    <Plus />{t('teams.new')}
  </button>
{/snippet}

{#if !formOpen}
  <section class="list-page">
    <h2>{t('teams.title')}</h2>
    <DataTable
      rows={teams}
      {columns}
      key={(row) => row.id}
      {t}
      label={t('teams.title')}
      empty={t('teams.none')}
      toolbar={tools}
      initialSort={{ column: 'name', direction: 'asc' }}
    >
      {#snippet cell(existing, column)}
        {#if column.id === 'name'}
          <strong>{existing.name}</strong>
        {:else if column.id === 'short_name'}
          {existing.short_name}
        {:else if column.id === 'members'}
          {existing.members.map(driverName).join(', ')}
        {:else}
          <div class="row-actions">
            <IconButton
              icon={Pencil}
              label={t('roster.edit')}
              onclick={() => onopen({ kind: 'edit', id: String(existing.id) })}
            />
            <IconButton icon={Trash} label={t('roster.delete')} onclick={() => remove(existing)} />
          </div>
        {/if}
      {/snippet}
    </DataTable>
  </section>
{:else}
  <form class="panel editor form" onsubmit={save}>
    <div class="editor-head">
      <button type="button" onclick={onclose}><ArrowLeft />{t('table.back')}</button>
      <h2>{editing === null ? t('teams.new') : t('teams.edit')}</h2>
    </div>
    <label>
      <span>{t('driver.name')}</span>
      <input bind:value={team.name} oninput={nameTyped} required autocomplete="off" />
    </label>
    <label>
      <span>{t('driver.short_name')}</span>
      <input
        bind:value={team.short_name}
        oninput={() => (shortNameSuggested = false)}
        required
        minlength="3"
        maxlength="3"
        autocomplete="off"
      />
    </label>
    <label>
      <span>{t('driver.spoken_name')}</span>
      <input
        value={team.spoken_name ?? ''}
        oninput={(event) => (team.spoken_name = event.currentTarget.value)}
        placeholder={t('driver.spoken_name_hint')}
        autocomplete="off"
      />
    </label>
    <fieldset>
      <legend>{t('teams.members')}</legend>
      <p class="hint">{t('teams.members_hint')}</p>
      <ol class="members">
        {#each team.members as member, index (member)}
          <li>
            <span class="name">{driverName(member)}</span>
            <IconButton
              icon={ArrowUp}
              label={t('teams.move_up')}
              disabled={index === 0}
              onclick={() => move(index, -1)}
            />
            <IconButton
              icon={ArrowDown}
              label={t('teams.move_down')}
              disabled={index === team.members.length - 1}
              onclick={() => move(index, 1)}
            />
            <IconButton
              icon={X}
              label={t('teams.remove_member')}
              onclick={() => (team.members = team.members.filter((id) => id !== member))}
            />
          </li>
        {/each}
      </ol>
      <label>
        <span class="visually-hidden">{t('teams.add_member')}</span>
        <select
          value=""
          onchange={(event) => {
            const id = Number(event.currentTarget.value);
            event.currentTarget.value = '';
            if (id && !team.members.includes(id)) team.members = [...team.members, id];
          }}
        >
          <option value="">{t('teams.add_member')}</option>
          {#each drivers.filter((d) => !team.members.includes(d.id)) as driver (driver.id)}
            <option value={driver.id}>{driver.name}</option>
          {/each}
        </select>
      </label>
    </fieldset>
    <div class="buttons">
      <button class="primary" type="submit"><Check />{t('action.save')}</button>
      <button type="button" onclick={onclose}>{t('action.cancel')}</button>
    </div>
  </form>
{/if}

<style>
  .buttons {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .form label {
    flex: 1;
    min-width: 0;
  }

  .form input {
    box-sizing: border-box;
    width: 100%;
  }

  fieldset {
    border: 1px solid var(--border);
    border-radius: 6px;
    display: grid;
    gap: 8px;
  }

  .members {
    margin: 0;
    padding-left: 1.5em;
    display: grid;
    gap: 4px;
  }

  .members li {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .members .name {
    flex: 1;
  }
</style>
