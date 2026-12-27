<script lang="ts">
  // The log of race control's commands, for race control and
  // administrators: who started, ended or threw away runs, gave or took
  // back penalties and corrections and deleted results, newest first. New
  // entries come by themselves, older ones on demand; administrators set
  // here how long entries are kept.
  import HelpTip from './HelpTip.svelte';
  import CommandLogSettings from './CommandLogSettings.svelte';
  import DataTable from './DataTable.svelte';
  import {
    failureText,
    type Api,
    type CommandLogEntry,
    type CommandLogPage,
    type Role,
  } from './lib/api';
  import {
    commandDetail,
    commandRun,
    commandSubject,
    deletedResults,
    giverText,
    mergeLatest,
  } from './lib/commandLog';
  import { formatWhen } from './lib/format';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { pageUrl } from './lib/menu';
  import { actionText } from './lib/startButtons';
  import { can } from './lib/permissions';
  import { poll } from './lib/poll';
  import type { Column } from './lib/table';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    role: Role | null;
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void;
  }

  let { api, t, language, role, onloginchange }: Props = $props();

  let log = $state<CommandLogPage>({ entries: [], older: null });
  let loaded = $state(false);
  let loadingOlder = $state(false);
  let error = $state<string | null>(null);

  const failed = (problem: unknown) => {
    error = failureText(problem, t, onloginchange);
  };

  /** Reads the newest entries again; `afresh`: forgets the older ones. */
  async function refresh(afresh = false) {
    try {
      const latest = await api.commandLog();
      log = loaded && !afresh ? mergeLatest(log, latest) : latest;
      loaded = true;
      error = null;
    } catch (problem) {
      failed(problem);
    }
  }

  const REFRESH_MS = 5_000;
  $effect(() => poll(refresh, REFRESH_MS));

  async function loadOlder() {
    if (log.older === null) return;
    const from = log.older;
    loadingOlder = true;
    try {
      const page = await api.commandLog(from);
      // Unless the list was read afresh in the meantime.
      if (log.older === from) {
        log = { entries: [...log.entries, ...page.entries], older: page.older };
      }
    } catch (problem) {
      failed(problem);
    } finally {
      loadingOlder = false;
    }
  }

  const deleted = $derived(deletedResults(log.entries));
  const when = (entry: CommandLogEntry) => formatWhen(entry.at * 1_000, language);
  /** The run with its track and when it began, as the search finds it. */
  const place = ({ command: { run } }: CommandLogEntry) =>
    [run.track, run.started_at === null ? '' : formatWhen(run.started_at, language)]
      .filter((part) => part !== '')
      .join(' · ');
  const giver = (entry: CommandLogEntry) =>
    giverText(entry.command.by, t) ||
    t(entry.command.button ? 'command_log.by_button' : 'command_log.no_login');

  const columns = $derived<Column<CommandLogEntry>[]>([
    { id: 'when', label: t('command_log.when'), sort: (row) => row.id, text: when },
    { id: 'by', label: t('command_log.by'), sort: giver },
    {
      id: 'action',
      label: t('command_log.action'),
      sort: (row) => actionText(row.command, t),
    },
    {
      id: 'run',
      label: t('command_log.run'),
      sort: (row) => commandRun(row.command.run, t),
      text: (row) => `${commandRun(row.command.run, t)} ${place(row)}`,
    },
    {
      id: 'subject',
      label: t('command_log.subject'),
      sort: (row) => commandSubject(row.command, t) || null,
    },
    {
      id: 'detail',
      label: t('command_log.detail'),
      sort: (row) => commandDetail(row.command, t) || null,
    },
  ]);
</script>

<section class="list-page">
  <h2>{t('command_log.title')}<HelpTip {t} text={t('command_log.hint')} /></h2>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <DataTable
    rows={log.entries}
    {columns}
    key={(row) => row.id}
    {t}
    label={t('command_log.title')}
    empty={t('command_log.empty')}
    loading={!loaded && error === null}
  >
    {#snippet cell(entry, column)}
      {@const { command } = entry}
      {#if column.id === 'when'}
        <span class="when">{when(entry)}</span>
      {:else if column.id === 'by'}
        {#if command.by}
          <strong>{giver(entry)}</strong>
        {:else}
          <span class="muted">{giver(entry)}</span>
        {/if}
      {:else if column.id === 'action'}
        {actionText(command, t)}
      {:else if column.id === 'run'}
        {@const run = commandRun(command.run, t)}
        <div class="run">
          {#if command.run.result !== null && !deleted.has(command.run.result)}
            <a href={pageUrl('results', { kind: 'view', id: String(command.run.result) })}>{run}</a>
          {:else}
            {run}
          {/if}
          <div class="muted">{place(entry)}</div>
        </div>
      {:else if column.id === 'subject'}
        {commandSubject(command, t)}
      {:else}
        {commandDetail(command, t)}
      {/if}
    {/snippet}
  </DataTable>
  {#if log.older !== null}
    <div>
      <button onclick={loadOlder} disabled={loadingOlder}>{t('command_log.older')}</button>
    </div>
  {/if}
  {#if can(role, 'manage_settings')}
    <CommandLogSettings {api} {t} {onloginchange} onsaved={() => void refresh(true)} />
  {/if}
</section>

<style>
  .when {
    white-space: nowrap;
  }

  /* The longest value: rather than one word a line, the table scrolls. */
  .run {
    min-width: 14em;
  }
</style>
