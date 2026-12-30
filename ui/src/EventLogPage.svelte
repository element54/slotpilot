<script lang="ts">
  // The event log of a run: everything the service logged, from every pass
  // at start/finish with what became of it to race control's commands, the
  // start lights, the track power and the connections to the devices.
  // It shows the run under way, fetched again as it goes on, or a saved
  // result; filtered by kind, lane and, with several, device.
  import { giverText } from './lib/commandLog';
  import { entryOrLane } from './lib/teams';
  import DataTable from './DataTable.svelte';
  import { ApiError, apiErrorText, resultEventsUrl, type Api, type RaceResult } from './lib/api';
  import {
    LOG_GROUPS,
    filterLog,
    formatLogClock,
    isCounted,
    logDevices,
    logLanes,
    passDetail,
    type LogGroup,
  } from './lib/eventLog';
  import type { Language, MessageKey, Params } from './lib/i18n';
  import { laneName, resultLanes } from './lib/lanes';
  import type { Snapshot } from './lib/protocol';
  import type { Column } from './lib/table';
  import { formatWhen } from './lib/format';
  import { eventRun, raceProfileName, resultTitle, runsLabel } from './lib/results';
  import {
    analysisUrl,
    entryOn,
    eventLabel,
    eventLane,
    laneNumbers,
    refreshKey,
  } from './lib/analysis';
  import { poll } from './lib/poll';

  interface Props {
    api: Api;
    t: (key: MessageKey, params?: Params) => string;
    language: Language;
    snapshot: Snapshot | null;
    /** A saved result to show instead of the run under way. */
    resultId: number | null;
  }

  let { api, t, language, snapshot, resultId }: Props = $props();

  let result = $state<RaceResult | null>(null);
  /** The track profile here it was driven on. */
  let ownTrack = $state<string | null>(null);
  /** Whether a data import brought the result: its unknown drivers are
   * called so, not by their lane. */
  let imported = $state(false);
  /** The name race control gave the run, if any. */
  let name = $state<string | null>(null);
  /** Why there is nothing to show: nothing runs, or the request failed. */
  let problem = $state<string | null>(null);
  let loaded = $state(false);

  let groups = $state<LogGroup[]>([...LOG_GROUPS]);
  let lane = $state<number | null>(null);
  let device = $state<string | null>(null);
  let uncountedOnly = $state(false);

  function show(next: RaceResult, named: string | null, track: string | null, byImport = false) {
    imported = byImport;
    ownTrack = track;
    result = next;
    name = named;
    problem = null;
    loaded = true;
  }

  function fail(error: unknown) {
    result = null;
    problem =
      error instanceof ApiError && error.code === 'no_run'
        ? t('log.no_run')
        : apiErrorText(error, t);
    loaded = true;
  }

  // A saved result is read once.
  $effect(() => {
    if (resultId === null) return;
    api
      .result(resultId)
      .then(
        (saved) => show(saved.result, saved.name, saved.own_track, saved.data_import != null),
        fail,
      );
  });

  // The run under way is read again after every lap, pause or new run,
  // and every two seconds for what the snapshot does not show (passes
  // not counted, the start lights); one request at a time.
  const key = $derived(resultId === null && snapshot ? refreshKey(snapshot) : null);
  let fetching = false;
  let again = false;
  function fetchRun() {
    if (fetching) {
      again = true;
      return;
    }
    fetching = true;
    api
      .run()
      .then((live) => show(live.result, live.name, live.result.track.id), fail)
      .finally(() => {
        fetching = false;
        if (again) {
          again = false;
          fetchRun();
        }
      });
  }
  $effect(() => {
    if (key !== null) fetchRun();
  });
  $effect(() => {
    if (resultId !== null) return;
    return poll(fetchRun, 2_000);
  });

  const events = $derived(result?.events ?? []);
  const shown = $derived(filterLog(events, { groups, lane, device, uncountedOnly }));
  const lanes = $derived(logLanes(events));
  /** The devices the log names; filtered by only when there are several. */
  const devices = $derived(logDevices(events));

  const trackLanes = $derived(result ? resultLanes(result, ownTrack, snapshot) : []);
  const nameOf = (index: number, run?: number) => {
    const entry = entryOn(result?.entries ?? [], index, run);
    const lane = laneName(trackLanes, index, t);
    return entry ? entryOrLane(entry, lane, imported, t) : lane;
  };
  /** Whether several drivers drove on a lane, in the runs of a qualifying. */
  const turns = $derived(result?.entries.some((entry) => entry.runs) ?? false);
  /** What the runs of a qualifying are called; `null` without any. */
  const runs = $derived(result ? runsLabel(result) : null);
  const colorOf = (index: number) => trackLanes[index]?.color ?? 'var(--faint)';

  type LogEvent = NonNullable<RaceResult['events']>[number];
  /** A row of the table: an event and its place in the log, as its key. */
  interface Row {
    event: LogEvent;
    index: number;
  }
  const rows = $derived(shown.map((event, index): Row => ({ event, index })));

  const label = (event: LogEvent) =>
    eventLabel(event, nameOf, t, result?.penalties, result?.corrections, result?.entries ?? []);
  const columns = $derived<Column<Row>[]>([
    {
      id: 'clock',
      label: t('log.column.clock'),
      sort: (row) => row.event.at_s,
      text: (row) => formatLogClock(row.event.at_s),
      numeric: true,
    },
    {
      id: 'lap',
      label: t('log.column.lap'),
      sort: (row) => (row.event.lap > 0 ? row.event.lap : null),
      numeric: true,
    },
    ...(runs && result
      ? [
          {
            id: 'run',
            label: t(runs),
            sort: (row: Row) => row.event.run ?? null,
            text: (row: Row) => (result ? eventRun(result, row.event, t) : ''),
          },
        ]
      : []),
    {
      id: 'lane',
      label: t('log.column.lane'),
      sort: (row) => row.event.lane,
      text: (row) => {
        const numbers = laneNumbers(row.event);
        if (eventLane(row.event) === null) return numbers.join(', ');
        return numbers.map((number) => `${number} ${nameOf(number - 1, row.event.run)}`).join(', ');
      },
    },
    { id: 'event', label: t('log.column.event'), sort: (row) => label(row.event) },
    {
      id: 'by',
      label: t('log.column.by'),
      sort: (row) => giverText(row.event.by, t) || null,
    },
    {
      id: 'detail',
      label: t('log.column.detail'),
      sort: (row) => passDetail(row.event, t) || null,
    },
  ]);

  function rowClass({ event }: Row): string {
    return [
      event.at_s < 0 && 'italic',
      event.pass !== undefined && !isCounted(event.pass) && 'dim',
      event.lane === null && 'strong',
    ]
      .filter(Boolean)
      .join(' ');
  }

  function toggle(group: LogGroup, on: boolean) {
    groups = on
      ? LOG_GROUPS.filter((g) => g === group || groups.includes(g))
      : groups.filter((g) => g !== group);
  }
</script>

<section class="log">
  {#if result}
    <header>
      <h2>{t('log.title')}: {resultTitle(result, t, name)}</h2>
      <p class="muted">
        {#if resultId === null}
          {t('log.live')} ·
        {:else}
          {formatWhen(result.started_at, language)} ·
        {/if}
        {[result.track.name, raceProfileName(result, t)].filter(Boolean).join(' · ')}
      </p>
      <div class="actions">
        {#if resultId !== null}
          <a class="button" href={analysisUrl(resultId)}>{t('log.analysis')}</a>
          <a class="button" href={resultEventsUrl(resultId)} download>{t('log.download_csv')}</a>
        {/if}
      </div>
    </header>

    <fieldset class="filter">
      <legend>{t('log.filter.kinds')}</legend>
      {#each LOG_GROUPS as group (group)}
        <label class="check">
          <input
            type="checkbox"
            checked={groups.includes(group)}
            onchange={(event) => toggle(group, event.currentTarget.checked)}
          />
          {t(`log.group.${group}`)}
        </label>
      {/each}
      <label class="check">
        <input type="checkbox" bind:checked={uncountedOnly} disabled={!groups.includes('passes')} />
        {t('log.filter.uncounted')}
      </label>
      <label>
        {t('log.filter.lane')}
        <select
          value={lane === null ? '' : String(lane)}
          onchange={(event) => {
            const value = event.currentTarget.value;
            lane = value === '' ? null : Number(value);
          }}
        >
          <option value="">{t('log.filter.all_lanes')}</option>
          {#each lanes as index (index)}
            <option value={String(index)}>
              {index + 1} · {turns ? laneName(trackLanes, index, t) : nameOf(index)}
            </option>
          {/each}
        </select>
      </label>
      {#if devices.length > 1 || device !== null}
        <label>
          {t('log.filter.device')}
          <select
            value={device ?? ''}
            onchange={(event) => {
              const value = event.currentTarget.value;
              device = value === '' ? null : value;
            }}
          >
            <option value="">{t('log.filter.all_devices')}</option>
            {#each devices as each (each.id)}
              <option value={each.id}>{each.name.trim() || each.id}</option>
            {/each}
          </select>
        </label>
      {/if}
    </fieldset>

    <p class="muted">{t('log.count', { shown: shown.length, total: events.length })}</p>

    <DataTable
      {rows}
      {columns}
      key={(row) => row.index}
      {t}
      label={t('log.title')}
      empty={t('log.empty')}
      {rowClass}
    >
      {#snippet cell({ event }, column)}
        {#if column.id === 'clock'}
          {formatLogClock(event.at_s)}
        {:else if column.id === 'lap'}
          {event.lap > 0 ? event.lap : ''}
        {:else if column.id === 'run'}
          {result ? eventRun(result, event, t) : ''}
        {:else if column.id === 'lane'}
          {@const own = eventLane(event)}
          {#if own !== null}
            <span class="lane-dot" style:--lane-color={colorOf(own)}></span>
          {/if}
          {laneNumbers(event).join(', ')}
        {:else if column.id === 'event'}
          {label(event)}
        {:else if column.id === 'by'}
          {giverText(event.by, t)}
        {:else}
          {passDetail(event, t)}
        {/if}
      {/snippet}
    </DataTable>
  {:else if loaded}
    <p class="muted">{problem}</p>
  {:else}
    <p class="muted" role="status">{t('state.loading')}</p>
  {/if}
</section>

<style>
  .log {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  h2 {
    margin: 0;
  }

  header p {
    margin: 0.25rem 0 0.5rem;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .button {
    padding: 0.3rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: 4px;
    color: var(--fg);
    background: var(--surface);
    text-decoration: none;
  }

  .filter {
    flex-direction: row;
    flex-wrap: wrap;
    gap: 0.4rem 1rem;
    align-items: center;
    background: var(--surface);
  }

  .filter label {
    display: inline-flex;
    gap: 0.35rem;
    align-items: center;
  }
</style>
