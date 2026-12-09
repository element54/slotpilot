<script lang="ts">
  // The event log of a run: everything the service logged, from every pass
  // at start/finish with what became of it to race control's commands, the
  // start lights, the track power and the connection to the controller.
  // It shows the run under way, fetched again as it goes on, or a saved
  // result; filtered by kind and lane.
  import { ApiError, apiErrorText, resultEventsUrl, type Api, type RaceResult } from './lib/api'
  import {
    LOG_GROUPS,
    filterLog,
    formatLogClock,
    isCounted,
    logLanes,
    passDetail,
    type LogGroup,
  } from './lib/eventLog'
  import type { Language, MessageKey, Params } from './lib/i18n'
  import { laneName } from './lib/lanes'
  import type { Snapshot } from './lib/protocol'
  import { formatWhen, resultTitle } from './lib/results'
  import { eventLabel, eventLane, refreshKey } from './lib/views/analysis'
  import { analysisUrl, CHOOSER_URL } from './lib/views/route'

  interface Props {
    api: Api
    t: (key: MessageKey, params?: Params) => string
    language: Language
    snapshot: Snapshot | null
    /** A saved result to show instead of the run under way. */
    resultId: number | null
  }

  let { api, t, language, snapshot, resultId }: Props = $props()

  let result = $state<RaceResult | null>(null)
  /** Why there is nothing to show: nothing runs, or the request failed. */
  let problem = $state<string | null>(null)
  let loaded = $state(false)

  let groups = $state<LogGroup[]>([...LOG_GROUPS])
  let lane = $state<number | null>(null)
  let uncountedOnly = $state(false)

  function show(next: RaceResult) {
    result = next
    problem = null
    loaded = true
  }

  function fail(error: unknown) {
    result = null
    problem = error instanceof ApiError && error.code === 'no_run' ? t('log.no_run') : apiErrorText(error, t)
    loaded = true
  }

  // A saved result is read once.
  $effect(() => {
    if (resultId === null) return
    api.result(resultId).then((saved) => show(saved.result), fail)
  })

  // The run under way is read again after every lap, pause or new run,
  // and every two seconds for what the snapshot does not show (passes
  // not counted, the start lights); one request at a time.
  const key = $derived(resultId === null && snapshot ? refreshKey(snapshot) : null)
  let fetching = false
  let again = false
  function fetchRun() {
    if (fetching) {
      again = true
      return
    }
    fetching = true
    api
      .run()
      .then((live) => show(live.result), fail)
      .finally(() => {
        fetching = false
        if (again) {
          again = false
          fetchRun()
        }
      })
  }
  $effect(() => {
    if (key !== null) fetchRun()
  })
  $effect(() => {
    if (resultId !== null) return
    fetchRun()
    const timer = setInterval(fetchRun, 2_000)
    return () => clearInterval(timer)
  })

  const events = $derived(result?.events ?? [])
  const shown = $derived(filterLog(events, { groups, lane, uncountedOnly }))
  const lanes = $derived(logLanes(events))

  const laneNumber = (number: number) => t('lane.name', { number })
  /** The track's lanes, if the result is of the track the service has. */
  const trackLanes = $derived(
    snapshot && result && snapshot.track.id === result.track.id ? snapshot.track.lanes : [],
  )
  const nameOf = (index: number) =>
    result?.entries.find((entry) => entry.lane === index + 1)?.driver?.name ??
    laneName(trackLanes, index, laneNumber)
  const colorOf = (index: number) => trackLanes[index]?.color ?? 'var(--faint)'

  function toggle(group: LogGroup, on: boolean) {
    groups = on ? LOG_GROUPS.filter((g) => g === group || groups.includes(g)) : groups.filter((g) => g !== group)
  }
</script>

<section class="log">
  {#if result}
    <header>
      <h2>{t('log.title')}: {resultTitle(result, t)}</h2>
      <p class="muted">
        {#if resultId === null}
          {t('log.live')} ·
        {:else}
          {formatWhen(result.started_at, language)} ·
        {/if}
        {result.track.name} · {result.race_profile.name}
      </p>
      <div class="actions">
        {#if resultId === null}
          <a class="button" href={`${CHOOSER_URL}/analysis`}>{t('log.analysis')}</a>
        {:else}
          <a class="button" href={analysisUrl(resultId)}>{t('log.analysis')}</a>
          <a class="button" href={resultEventsUrl(resultId)} download>{t('log.download_csv')}</a>
        {/if}
      </div>
    </header>

    <fieldset class="filter">
      <legend>{t('log.filter.kinds')}</legend>
      {#each LOG_GROUPS as group (group)}
        <label>
          <input
            type="checkbox"
            checked={groups.includes(group)}
            onchange={(event) => toggle(group, event.currentTarget.checked)}
          />
          {t(`log.group.${group}`)}
        </label>
      {/each}
      <label>
        <input type="checkbox" bind:checked={uncountedOnly} disabled={!groups.includes('passes')} />
        {t('log.filter.uncounted')}
      </label>
      <label>
        {t('log.filter.lane')}
        <select
          value={lane === null ? '' : String(lane)}
          onchange={(event) => {
            const value = event.currentTarget.value
            lane = value === '' ? null : Number(value)
          }}
        >
          <option value="">{t('log.filter.all_lanes')}</option>
          {#each lanes as index (index)}
            <option value={String(index)}>{index + 1} · {nameOf(index)}</option>
          {/each}
        </select>
      </label>
    </fieldset>

    <p class="muted">{t('log.count', { shown: shown.length, total: events.length })}</p>

    {#if shown.length === 0}
      <p class="muted">{t('log.empty')}</p>
    {:else}
      <table>
        <thead>
          <tr>
            <th class="num">{t('log.column.clock')}</th>
            <th class="num">{t('log.column.lap')}</th>
            <th>{t('log.column.lane')}</th>
            <th>{t('log.column.event')}</th>
            <th>{t('log.column.detail')}</th>
          </tr>
        </thead>
        <tbody>
          {#each shown as event, index (index)}
            {@const own = eventLane(event)}
            <tr
              class:before={event.at_s < 0}
              class:uncounted={event.pass !== undefined && !isCounted(event.pass)}
              class:general={event.lane === null}
            >
              <td class="num">{formatLogClock(event.at_s)}</td>
              <td class="num">{event.lap > 0 ? event.lap : ''}</td>
              <td>
                {#if own !== null}
                  <span class="dot" style:--lane-color={colorOf(own)}></span>
                  {own + 1}
                {:else if event.lane !== null}
                  {event.lane}
                {/if}
              </td>
              <td>{eventLabel(event, nameOf, t, result?.penalties, result?.corrections)}</td>
              <td>{passDetail(event, t)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  {:else if loaded}
    <p class="muted">{problem}</p>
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

  .muted {
    color: var(--muted);
  }

  .filter {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 1rem;
    align-items: center;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  .filter label {
    display: inline-flex;
    gap: 0.35rem;
    align-items: center;
  }

  table {
    border-collapse: collapse;
  }

  th,
  td {
    padding: 0.2rem 0.6rem;
    border-bottom: 1px solid var(--border);
    text-align: left;
  }

  .num {
    text-align: right;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  tr.general td {
    font-weight: 600;
  }

  tr.before td {
    font-style: italic;
  }

  tr.uncounted td {
    color: var(--muted);
  }

  .dot {
    display: inline-block;
    width: 0.6rem;
    height: 0.6rem;
    border-radius: 50%;
    background: var(--lane-color);
    vertical-align: middle;
  }
</style>
