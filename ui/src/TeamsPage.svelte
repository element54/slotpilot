<script lang="ts">
  import { withPickNames } from './lib/driverNames';
  import { limitParams, limits } from './lib/limits';
  import HelpTip from './HelpTip.svelte';
  import { untrack } from 'svelte';
  import { confirmDelete } from './lib/confirm';
  import DataTable from './DataTable.svelte';
  import IconButton from './IconButton.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import { statisticsUrl } from './lib/statistics';
  import ChartColumn from '@lucide/svelte/icons/chart-column';
  import ImageUpload from './ImageUpload.svelte';
  import Connection from './Connection.svelte';
  import EditorPanel from './EditorPanel.svelte';
  import Notice from './Notice.svelte';
  import { EditorForm } from './lib/editorForm.svelte';
  import PickBox from './PickBox.svelte';
  import { type Api, type Driver, type Team, type TeamInput, failureText } from './lib/api';
  import type { MessageKey, Params } from './lib/i18n';
  import { applyImageChange, keepImage, shownImage, type ImageChange } from './lib/imageChange';
  import { suggestShortName } from './lib/lanes';
  import type { Editor } from './lib/menu';
  import { EditorFill, ListPage } from './lib/listPage.svelte';
  import { driverEntries } from './lib/guests';
  import type { Column } from './lib/table';
  import { driverName } from './lib/teams';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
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
  /** The team's winner melody as saved, and what the form changes about it
   * (sent when the team is saved). */
  let savedMelody = $state<string | null>(null);
  let melody = $state<ImageChange>(keepImage);

  /** Changes the form's melody, letting go of a chosen one's address. */
  function changeMelody(next: ImageChange) {
    const before = untrack(() => melody);
    if (before.kind === 'new') URL.revokeObjectURL(before.url);
    melody = next;
  }

  $effect(() => () => changeMelody(keepImage));

  /** The form as filled, to ask before its changes are lost. */
  const form = new EditorForm(() => [team, melody]);

  const editors = new EditorFill({
    form,
    unknown: () => {
      lists.error = t('table.not_found');
      onclose();
    },
  });
  const formOpen = $derived(editor !== null && editors.ready);

  $effect(() => {
    editors.follow(editor, lists.loaded, (shown) => {
      if (shown.kind === 'new') {
        fill(null);
        return true;
      }
      const found = teams.find((row) => String(row.id) === shown.id);
      if (found === undefined || shown.kind !== 'edit') return false;
      fill(found);
      return true;
    });
  });

  const columns = $derived<Column<Team>[]>([
    { id: 'name', label: t('driver.name'), sort: (row) => row.name },
    { id: 'short_name', label: t('roster.short_name'), sort: (row) => row.short_name },
    {
      id: 'members',
      label: t('teams.members'),
      sort: (row) => row.members.map((id) => driverName(drivers, id)).join(', '),
    },
    { id: 'actions', label: '' },
  ]);

  const failed = (problem: unknown) => failureText(problem, t, onloginchange);

  /** The lists as the service has them, and what went wrong. */
  const lists = new ListPage(async () => {
    const [saved, known] = await Promise.all([api.teams(), api.drivers()]);
    teams = saved;
    drivers = withPickNames(known);
  }, failed);

  void lists.change();

  function fill(existing: Team | null) {
    editing = existing?.id ?? null;
    savedMelody = existing?.melody ?? null;
    changeMelody(keepImage);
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

  async function save(): Promise<boolean> {
    const input = { ...team, spoken_name: team.spoken_name?.trim() || null };
    const id = editing;
    const sound = melody;
    const hadMelody = savedMelody !== null;
    return lists.change(async () => {
      const stored = id === null ? await api.createTeam(input) : await api.updateTeam(id, input);
      // A new team keeps its id from here on, so saving again changes it.
      editing = stored.id;
      await applyImageChange(sound, hadMelody, {
        upload: (blob) => api.uploadTeamMelody(stored.id, blob),
        remove: () => api.deleteTeamMelody(stored.id),
      });
    });
  }

  async function remove(existing: Team) {
    if (!(await confirmDelete(t, existing.name))) return;
    void lists.change(() => api.deleteTeam(existing.id));
  }
</script>

<Notice notice={lists.message} overEditor={formOpen} />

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
      loading={!lists.loaded && lists.error === null}
      toolbar={tools}
      initialSort={{ column: 'name', direction: 'asc' }}
      rowOpen={(existing) => onopen({ kind: 'edit', id: String(existing.id) })}
    >
      {#snippet cell(existing, column)}
        {#if column.id === 'name'}
          <strong>{existing.name}</strong>
        {:else if column.id === 'short_name'}
          {existing.short_name}
        {:else if column.id === 'members'}
          {existing.members.map((id) => driverName(drivers, id)).join(', ')}
        {:else}
          <div class="row-actions">
            <a
              class="button icon-only"
              href={statisticsUrl('team', existing.id)}
              title={t('statistics.open')}
              aria-label={t('statistics.open')}
            >
              <ChartColumn />
            </a>
            <IconButton
              icon={Pencil}
              label={t('roster.edit')}
              onclick={() => onopen({ kind: 'edit', id: String(existing.id) })}
            />
            <DeleteButton label={t('roster.delete')} onclick={() => remove(existing)} />
          </div>
        {/if}
      {/snippet}
    </DataTable>
  </section>
{:else}
  <EditorPanel
    {t}
    title={editing === null ? t('teams.new') : t('teams.edit')}
    {form}
    onsave={save}
    onback={onclose}
  >
    <label>
      <span>{t('driver.name')}</span>
      <input bind:value={team.name} oninput={nameTyped} required autocomplete="off" />
    </label>
    <label>
      <span>{t('driver.short_name', limitParams)}</span>
      <input
        bind:value={team.short_name}
        oninput={() => (shortNameSuggested = false)}
        required
        minlength={limits.short_name_chars}
        maxlength={limits.short_name_chars}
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
            <span class="name">{driverName(drivers, member)}</span>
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
      <PickBox
        value=""
        entries={driverEntries(
          drivers.filter((d) => !team.members.includes(d.id)),
          t,
        )}
        label={t('teams.add_member')}
        placeholder={t('teams.add_member')}
        resets
        onchange={(value) => {
          const id = Number(value);
          if (id && !team.members.includes(id)) team.members = [...team.members, id];
        }}
        {t}
      />
    </fieldset>
    <fieldset class="plain">
      <legend>{t('melody.title')}<HelpTip {t} text={t('melody.team_hint', limitParams)} /></legend>
      <ImageUpload
        {t}
        kind="audio"
        image={shownImage(savedMelody, melody)}
        fallback={t('melody.none')}
        chooseLabel={t('melody.choose')}
        removeLabel={t('melody.remove')}
        onerror={(text) => (lists.error = text)}
        onpick={(sound) =>
          changeMelody({ kind: 'new', image: sound, url: URL.createObjectURL(sound) })}
        onremove={() => changeMelody({ kind: 'remove' })}
      />
    </fieldset>
    <Connection
      {t}
      of={teams.find((one) => one.id === editing)}
      onrelease={(id) => lists.change(() => api.disconnectTeam(id))}
    />
  </EditorPanel>
{/if}

<style>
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
    min-width: 0;
    overflow-wrap: anywhere;
  }

  /* On a phone the name has a line of its own, the buttons stand below. */
  @media (max-width: 480px) {
    .members li {
      flex-wrap: wrap;
      justify-content: flex-end;
    }

    .members .name {
      flex-basis: 100%;
    }
  }
</style>
