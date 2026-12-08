<script lang="ts">
  // The analysis: every lap time of the run per lane as a chart (each
  // lane's best lap marked, laps with a pause shaded), each driver's best
  // lap, average, consistency and laps, and the race events with their
  // lap. It shows the run under way, fetched again from the service after
  // every lap, or a saved result. Sizes follow the 1280 × 800 draft.
  import { Api, ApiError, apiErrorText, type RaceResult } from '../lib/api'
  import { formatClock, formatLapTime } from '../lib/format'
  import type { MessageKey, Params } from '../lib/i18n'
  import { laneName } from '../lib/lanes'
  import type { Snapshot } from '../lib/protocol'
  import { formatWhen, resultTitle } from '../lib/results'
  import { logSearch } from '../lib/eventLog'
  import {
    analysisEntries,
    chartPath,
    eventLane,
    eventText,
    lapStats,
    lapTicks,
    lapX,
    pauseLaps,
    refreshKey,
    shownEvents,
    timeScale,
    timeTicks,
    timeY,
  } from '../lib/views/analysis'

  let {
    snapshot,
    lanes,
    result: resultId,
    language,
    t,
  }: {
    snapshot: Snapshot
    /** The chosen lanes, counted from 0; `null`: all. */
    lanes: number[] | null
    /** A saved result to show instead of the run under way. */
    result: number | null
    language: string
    t: (key: MessageKey, params?: Params) => string
  } = $props()

  const api = new Api()
  let result = $state<RaceResult | null>(null)
  /** Why there is nothing to show: nothing runs, or the request failed. */
  let problem = $state<string | null>(null)
  let loaded = $state(false)

  function show(next: RaceResult) {
    result = next
    problem = null
    loaded = true
  }

  function fail(error: unknown) {
    result = null
    problem =
      error instanceof ApiError && error.code === 'no_run' ? t('analysis.no_run') : apiErrorText(error, t)
    loaded = true
  }

  // A saved result is read once.
  $effect(() => {
    if (resultId === null) return
    api.result(resultId).then((saved) => show(saved.result), fail)
  })

  // The run under way is read again whenever a lap, a pause or a new run
  // shows in the snapshot; one request at a time.
  const key = $derived(resultId === null ? refreshKey(snapshot) : null)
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

  const laneNumber = (number: number) => t('lane.name', { number })
  const entries = $derived(result ? analysisEntries(result.entries, lanes) : [])
  const colorOf = (lane: number) => snapshot.track.lanes[lane]?.color ?? 'var(--faint)'
  const nameOf = (lane: number) =>
    entries.find((row) => row.lane === lane)?.entry.driver?.name ??
    laneName(snapshot.track.lanes, lane, laneNumber)
  const labelOf = (lane: number) => {
    const driver = entries.find((row) => row.lane === lane)?.entry.driver?.name
    const name = laneName(snapshot.track.lanes, lane, laneNumber)
    return driver ? `${driver} · ${name}` : name
  }
  /** Lines differ by dashes too, not only by colour. */
  const DASHES = ['', '10 6', '2 5', '14 5 3 5']
  const dash = (index: number) => DASHES[index % DASHES.length]

  // The chart: 1100 × 320 units, stretched to its box.
  const W = 1100
  const H = 320
  const laps = $derived(Math.max(1, ...entries.map((row) => row.entry.lap_times_s.length)))
  const scale = $derived(timeScale(entries.map((row) => row.entry.lap_times_s)))
  const ticks = $derived(timeTicks(scale))
  const events = $derived(shownEvents(result?.events ?? [], lanes))
  const pauses = $derived(pauseLaps(events))
  /** Half a lap either side of a lap, for its shading. */
  const lapWidth = $derived(laps <= 1 ? W : W / (laps - 1))
  const anyLaps = $derived(entries.some((row) => row.entry.lap_times_s.length > 0))

  const seconds = (value: number | null) =>
    formatLapTime(value === null ? null : Math.round(value * 1_000))
  const spread = (value: number | null) => (value === null ? '–' : value.toFixed(2))
  const tickLabel = (value: number) => `${Number(value.toFixed(2))} s`

  const subtitle = $derived.by(() => {
    if (result === null) return ''
    if (resultId !== null) {
      return [formatWhen(result.started_at, language), result.track.name, result.race_profile.name]
        .filter(Boolean)
        .join(' · ')
    }
    const state =
      snapshot.state === 'running'
        ? t('analysis.running_since', { time: formatClock(snapshot.elapsed_ms, 'down') })
        : t(`status.${snapshot.state}`)
    return [state, t('analysis.drivers', { count: entries.length }), t('analysis.live')].join(' · ')
  })
</script>

<div class="analysis">
  {#if result === null}
    <p class="message">{loaded ? problem : t('analysis.loading')}</p>
  {:else}
    <header>
      <div class="titles">
        <h1>{resultTitle(result, t)} · {t('analysis.lap_times')}</h1>
        <div class="subtitle">{subtitle}</div>
      </div>
      <div class="legend">
        {#each entries as row, index (row.lane)}
          <span class="key" style:--lane-color={colorOf(row.lane)}>
            <svg viewBox="0 0 24 6" aria-hidden="true">
              <line x1="0" y1="3" x2="24" y2="3" stroke-dasharray={dash(index)} />
            </svg>
            {labelOf(row.lane)}
          </span>
        {/each}
      </div>
    </header>

    <section class="card chart">
      {#if anyLaps}
        <div class="plot">
          <div class="y-axis mono" aria-hidden="true">
            {#each ticks as tick (tick)}
              <span style:top="{(timeY(tick, scale, H) / H) * 100}%">{tickLabel(tick)}</span>
            {/each}
          </div>
          <div class="area">
            <svg
              viewBox="0 0 {W} {H}"
              preserveAspectRatio="none"
              role="img"
              aria-label={t('analysis.chart')}
            >
              {#each pauses as pause, index (index)}
                <rect
                  class="pause"
                  class:chaos={pause.chaos}
                  x={lapX(pause.lap, laps, W) - lapWidth / 2}
                  y="0"
                  width={lapWidth}
                  height={H}
                />
              {/each}
              {#each ticks as tick (tick)}
                <line class="grid" x1="0" x2={W} y1={timeY(tick, scale, H)} y2={timeY(tick, scale, H)} />
              {/each}
              {#each entries as row, index (row.lane)}
                {@const times = row.entry.lap_times_s}
                {@const best = times.indexOf(Math.min(...times))}
                <g style:--lane-color={colorOf(row.lane)}>
                  <path
                    class="line"
                    d={chartPath(times, scale, laps, W, H)}
                    stroke-dasharray={dash(index)}
                  />
                  {#if best >= 0}
                    {@const x = lapX(best + 1, laps, W)}
                    {@const y = timeY(times[best], scale, H)}
                    <line class="best" x1={x} y1={y} x2={x} y2={y} />
                  {/if}
                </g>
              {/each}
            </svg>
            <div class="x-axis mono" aria-hidden="true">
              {#each lapTicks(laps) as lap (lap)}
                <span style:left="{(lapX(lap, laps, W) / W) * 100}%">
                  {t('cockpit.lap_short', { lap })}
                </span>
              {/each}
            </div>
          </div>
        </div>
      {:else}
        <p class="empty">{t('analysis.no_laps')}</p>
      {/if}
    </section>

    <div class="cards">
      {#each entries as row (row.lane)}
        {@const stats = lapStats(row.entry.lap_times_s)}
        <section class="card driver" style:--lane-color={colorOf(row.lane)}>
          <h2>{labelOf(row.lane)}</h2>
          <dl title={t('analysis.stats_hint')}>
            <div><dt>{t('analysis.best')}</dt><dd class="mono">{seconds(stats.best)}</dd></div>
            <div><dt>{t('analysis.average')}</dt><dd class="mono">{seconds(stats.average)}</dd></div>
            <div><dt>{t('analysis.spread')}</dt><dd class="mono">{spread(stats.spread)}</dd></div>
            <div><dt>{t('analysis.laps')}</dt><dd class="mono">{stats.laps}</dd></div>
          </dl>
        </section>
      {/each}
      <section class="card events">
        <h2>
          {t('analysis.events')}
          <a class="full-log" href={logSearch(resultId)}>{t('analysis.full_log')}</a>
        </h2>
        <ul>
          {#each events as event, index (index)}
            {@const lane = eventLane(event)}
            <li class:general={lane === null && pauseLaps([event]).length === 0}>
              {#if lane !== null}
                <span class="dot" style:--lane-color={colorOf(lane)}></span>
              {:else if pauseLaps([event]).length > 0}
                <span class="square" class:chaos={event.kind === 'chaos'}></span>
              {/if}
              {eventText(event, nameOf, t, result?.penalties, result?.corrections)}
            </li>
          {:else}
            <li class="general">{t('analysis.no_events')}</li>
          {/each}
        </ul>
      </section>
    </div>
  {/if}
</div>

<style>
  .analysis {
    /* One pixel of the 1280 × 800 draft. */
    --v: min(100vw / 1280, 100vh / 800);
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    padding: calc(32 * var(--v));
    display: flex;
    flex-direction: column;
    gap: calc(20 * var(--v));
    font-family: var(--font-view);
    background: var(--bg);
    color: var(--fg);
    overflow: hidden;
  }

  .mono {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  .message {
    margin: auto;
    max-width: 40em;
    text-align: center;
    font-size: calc(26 * var(--v));
    color: var(--muted);
  }

  header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: calc(24 * var(--v));
  }

  .titles {
    min-width: 0;
  }

  h1 {
    margin: 0;
    font-size: calc(28 * var(--v));
    font-weight: 800;
  }

  .subtitle {
    margin-top: calc(4 * var(--v));
    font-size: calc(15 * var(--v));
    color: var(--muted);
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: calc(8 * var(--v)) calc(20 * var(--v));
    font-size: calc(15 * var(--v));
    font-weight: 600;
  }

  .key {
    display: flex;
    align-items: center;
    gap: calc(8 * var(--v));
    white-space: nowrap;
  }

  .key svg {
    width: calc(24 * var(--v));
    height: calc(6 * var(--v));
  }

  .key line {
    stroke: var(--lane-color);
    stroke-width: 4;
  }

  .card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: calc(16 * var(--v));
    padding: calc(20 * var(--v)) calc(24 * var(--v));
    box-sizing: border-box;
    min-height: 0;
  }

  .chart {
    flex: 1.3 1 0;
    display: flex;
  }

  .empty {
    margin: auto;
    color: var(--muted);
    font-size: calc(18 * var(--v));
  }

  .plot {
    flex: 1;
    display: flex;
    gap: calc(12 * var(--v));
    min-height: 0;
  }

  .y-axis {
    position: relative;
    width: calc(56 * var(--v));
    /* As high as the chart above the lap labels. */
    margin-bottom: calc(26 * var(--v));
    font-size: calc(12 * var(--v));
    color: var(--muted);
  }

  .y-axis span {
    position: absolute;
    right: 0;
    transform: translateY(-50%);
    white-space: nowrap;
  }

  .area {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: calc(6 * var(--v));
  }

  .area svg {
    flex: 1;
    width: 100%;
    min-height: 0;
    overflow: visible;
  }

  .grid {
    stroke: var(--border);
    stroke-width: 1;
    vector-effect: non-scaling-stroke;
  }

  .pause {
    fill: var(--paused-bg);
    opacity: 0.35;
  }

  .pause.chaos {
    opacity: 0.6;
  }

  .line {
    fill: none;
    stroke: var(--lane-color);
    stroke-width: calc(3 * var(--v));
    stroke-linejoin: round;
    vector-effect: non-scaling-stroke;
  }

  /* A dot: a line of no length with round ends. */
  .best {
    stroke: var(--lane-color);
    stroke-width: calc(14 * var(--v));
    stroke-linecap: round;
    vector-effect: non-scaling-stroke;
  }

  .x-axis {
    position: relative;
    height: calc(20 * var(--v));
    font-size: calc(12 * var(--v));
    color: var(--muted);
  }

  .x-axis span {
    position: absolute;
    top: 0;
    transform: translateX(-50%);
    white-space: nowrap;
  }

  .x-axis span:first-child {
    transform: none;
  }

  .x-axis span:last-child:not(:first-child) {
    transform: translateX(-100%);
  }

  .cards {
    flex: 1 1 0;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(calc(260 * var(--v)), 1fr));
    grid-auto-rows: minmax(0, 1fr);
    gap: calc(20 * var(--v));
  }

  h2 {
    margin: 0 0 calc(12 * var(--v));
    font-size: calc(18 * var(--v));
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .driver h2 {
    color: color-mix(in srgb, var(--lane-color) 80%, var(--fg));
  }

  dl {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: calc(12 * var(--v)) calc(16 * var(--v));
  }

  dt {
    font-size: calc(13 * var(--v));
    color: var(--muted);
  }

  dd {
    margin: 0;
    font-size: calc(26 * var(--v));
    font-weight: 700;
  }

  .events {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .full-log {
    float: right;
    font-size: calc(14 * var(--v));
    font-weight: 400;
    color: var(--accent);
  }

  .events ul {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    /* The newest events stay in sight; older ones leave at the top. */
    justify-content: flex-end;
    gap: calc(10 * var(--v));
    overflow: hidden;
    font-size: calc(15 * var(--v));
  }

  li {
    display: flex;
    gap: calc(10 * var(--v));
    align-items: center;
  }

  li.general {
    color: var(--muted);
  }

  .dot,
  .square {
    flex: none;
    width: calc(14 * var(--v));
    height: calc(14 * var(--v));
  }

  .dot {
    border-radius: 50%;
    background: var(--lane-color);
  }

  .square {
    border-radius: calc(3 * var(--v));
    background: var(--paused-bg);
    border: 1px solid var(--paused-fg);
    box-sizing: border-box;
    opacity: 0.6;
  }

  .square.chaos {
    opacity: 1;
  }
</style>
