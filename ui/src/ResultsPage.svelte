<script lang="ts">
  import {
    ApiError,
    apiErrorText,
    resultExportUrl,
    type Api,
    type ResultSummary,
    type Role,
    type SavedResult,
  } from './lib/api'
  import type { Language, MessageKey, Params } from './lib/i18n'
  import { can } from './lib/permissions'
  import {
    formatSeconds,
    formatWhen,
    groupRuns,
    markedLapTimes,
    resultLength,
    resultTitle,
  } from './lib/results'
  import { formatLogClock, logSearch, printedEvents } from './lib/eventLog'
  import { eventLabel } from './lib/views/analysis'
  import { analysisSearch } from './lib/views/route'

  interface Props {
    api: Api
    t: (key: MessageKey, params?: Params) => string
    language: Language
    /** The logged-in user's role; `null`: watching without login. */
    role: Role | null
    /** Called when the login may have changed, e.g. it expired. */
    onloginchange: () => void
  }

  let { api, t, language, role, onloginchange }: Props = $props()

  let list = $state<ResultSummary[]>([])
  let open = $state<SavedResult | null>(null)
  let error = $state<string | null>(null)
  let loaded = $state(false)

  const runs = $derived(groupRuns(list))
  /** The event log as printed: without the passes. */
  const printed = $derived(printedEvents(open?.result.events ?? []))
  const nameOf = (lane: number) =>
    open?.result.entries.find((entry) => entry.lane === lane + 1)?.driver?.name ??
    t('lane.name', { number: lane + 1 })
  const mayDelete = $derived(can(role, 'delete_results'))

  function failed(problem: unknown) {
    if (problem instanceof ApiError && problem.code === 'unauthorized') onloginchange()
    error = apiErrorText(problem, t)
  }

  async function load() {
    error = null
    try {
      list = await api.results()
    } catch (problem) {
      failed(problem)
    }
    loaded = true
  }

  async function show(id: number) {
    error = null
    try {
      open = await api.result(id)
    } catch (problem) {
      failed(problem)
    }
  }

  async function remove(id: number) {
    if (!confirm(t('results.confirm_delete'))) return
    error = null
    try {
      await api.deleteResult(id)
      open = null
    } catch (problem) {
      failed(problem)
    }
    await load()
  }

  $effect(() => {
    void load()
  })

  // Paper is white: print in the light theme whatever the screen shows.
  let screenTheme: string | undefined
  function beforePrint() {
    screenTheme = document.documentElement.dataset.theme
    document.documentElement.dataset.theme = 'light'
  }
  function afterPrint() {
    if (screenTheme !== undefined) document.documentElement.dataset.theme = screenTheme
  }
</script>

<svelte:window onbeforeprint={beforePrint} onafterprint={afterPrint} />

<section class="results">
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if open}
    {@const result = open.result}
    {@const overall = result.kind === 'meeting'}
    <div class="actions no-print">
      <button onclick={() => (open = null)}>{t('results.back')}</button>
      <button onclick={() => window.print()}>{t('results.print')}</button>
      <a class="button" href={resultExportUrl(open.id, 'json')} download>{t('results.export_json')}</a>
      <a class="button" href={resultExportUrl(open.id, 'csv')} download>{t('results.export_csv')}</a>
      {#if !overall}
        <a class="button" href={analysisSearch(open.id)}>{t('results.analysis')}</a>
        <a class="button" href={logSearch(open.id)}>{t('results.log')}</a>
      {/if}
      {#if mayDelete}
        <button class="danger" onclick={() => remove(open!.id)}>{t('results.delete')}</button>
      {/if}
    </div>

    <article class="sheet">
      <h2>{resultTitle(result, t)}</h2>
      <dl>
        <dt>{t('results.when')}</dt>
        <dd>{formatWhen(result.started_at, language)} – {formatWhen(result.ended_at, language)}</dd>
        <dt>{t('results.track')}</dt>
        <dd>{result.track.name}</dd>
        <dt>{t('results.race_profile')}</dt>
        <dd>
          {result.race_profile.name}
          {#if result.length}· {resultLength(result.length, t)}{/if}
        </dd>
      </dl>

      <table>
        <thead>
          <tr>
            <th class="num">{t('results.column.position')}</th>
            {#if !overall}<th class="num">{t('results.column.lane')}</th>{/if}
            <th>{t('results.column.driver')}</th>
            <th>{t('results.column.car')}</th>
            {#if overall}<th class="num">{t('results.column.heats')}</th>{/if}
            <th class="num">{t('results.column.laps')}</th>
            <th class="num">{t('results.column.time')}</th>
            <th class="num">{t('results.column.best')}</th>
            <th class="num">{t('results.column.penalty')}</th>
          </tr>
        </thead>
        <tbody>
          {#each result.entries as entry (entry.position)}
            <tr>
              <td class="num">{entry.position}</td>
              {#if !overall}<td class="num">{entry.lane ?? ''}</td>{/if}
              <td>
                {entry.driver?.name ?? ''}
                {#if !entry.finished && (result.kind === 'race' || result.kind === 'heat')}
                  <span class="muted">({t('results.not_finished')})</span>
                {/if}
              </td>
              <td>{entry.car?.name ?? ''}</td>
              {#if overall}<td class="num">{entry.heats ?? ''}</td>{/if}
              <td class="num">{entry.laps}</td>
              <td class="num">{entry.time_s === null ? '–' : formatSeconds(entry.time_s)}</td>
              <td class="num">{formatSeconds(entry.best_lap_s)}</td>
              <td class="num">{entry.penalty_s > 0 ? formatSeconds(entry.penalty_s) : ''}</td>
            </tr>
          {/each}
        </tbody>
      </table>

      {#if !overall && result.entries.some((entry) => entry.lap_times_s.length > 0)}
        <h3>{t('results.lap_times')}</h3>
        <div class="laps">
          {#each result.entries as entry (entry.position)}
            {#if entry.lap_times_s.length > 0}
              <table class="lap-table">
                <caption>
                  {entry.position}. {entry.driver?.name ?? `${t('results.column.lane')} ${entry.lane}`}
                </caption>
                <tbody>
                  {#each markedLapTimes(entry.lap_times_s) as lap (lap.lap)}
                    <tr class:best={lap.best}>
                      <td class="num muted">{lap.lap}</td>
                      <td class="num">{formatSeconds(lap.time)}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            {/if}
          {/each}
        </div>
      {/if}

      {#if printed.length > 0}
        <h3>{t('results.events')}</h3>
        <table class="event-table">
          <tbody>
            {#each printed as event, index (index)}
              <tr>
                <td class="num muted">{formatLogClock(event.at_s)}</td>
                <td class="num muted">{event.lap > 0 ? event.lap : ''}</td>
                <td>{eventLabel(event, nameOf, t)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </article>
  {:else if loaded && list.length === 0}
    <p class="muted">{t('results.empty')}</p>
  {:else}
    {#each runs as run (run[0].run)}
      <ul class="run">
        {#each run as result (result.id)}
          <li>
            <button class="link" onclick={() => show(result.id)}>{resultTitle(result, t)}</button>
            <span class="muted">
              {formatWhen(result.ended_at, language)} · {result.track.name} · {result.race_profile.name}
            </span>
            {#if result.winner}
              <span>{t('results.winner', { name: result.winner.name })}</span>
            {/if}
          </li>
        {/each}
      </ul>
    {/each}
  {/if}
</section>

<style>
  .results {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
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

  .danger {
    margin-left: auto;
  }

  .error {
    color: var(--fuel-empty);
  }

  .muted {
    color: var(--muted);
  }

  .run {
    list-style: none;
    margin: 0;
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  .run li {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    align-items: baseline;
    padding: 0.2rem 0;
  }

  .run li + li {
    padding-left: 1.25rem;
  }

  .link {
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    font-weight: 600;
    cursor: pointer;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.2rem 1rem;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
  }

  table {
    border-collapse: collapse;
  }

  th,
  td {
    padding: 0.25rem 0.6rem;
    border-bottom: 1px solid var(--border);
    text-align: left;
  }

  .num {
    text-align: right;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  .laps {
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
    align-items: flex-start;
  }

  caption {
    text-align: left;
    font-weight: 600;
    padding-bottom: 0.25rem;
  }

  .lap-table td,
  .event-table td {
    padding: 0.1rem 0.5rem;
  }

  tr.best td {
    color: var(--fastest);
    font-weight: 700;
  }

  @media print {
    .no-print {
      display: none;
    }

    .sheet table,
    .lap-table {
      break-inside: avoid;
    }
  }
</style>
