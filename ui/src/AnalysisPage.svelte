<script lang="ts">
  // The analysis of a saved result, a page of its own opened from the
  // results and the event log: every lap time of the run per lane as a
  // chart (each lane's best lap marked, laps with a pause shaded), each
  // driver's best lap, average, consistency rating and laps, the most
  // consistent driver, with the best time
  // of each sector, the ideal lap and the top speed where timing points
  // and speed traps measured them (and every lap's sectors to unfold), and
  // the race events with their lap.
  import HelpTip from './HelpTip.svelte';
  import OffPaceMark from './OffPaceMark.svelte';
  import { entryName, entryOrLane, teamDrivers } from './lib/teams';
  import { apiErrorText, type Api, type EntryConsistency, type SavedResult } from './lib/api';
  import { formatLapTime, formatSpread, formatWhen } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneName } from './lib/lanes';
  import type { Snapshot } from './lib/protocol';
  import { mostConsistent, raceProfileName, resultTitle } from './lib/results';
  import { logUrl } from './lib/eventLog';
  import { speedOf, timingSummary } from './lib/timing';
  import { formatSpeed } from './lib/views/speed';
  import {
    analysisEntries,
    chartPath,
    entryOn,
    eventLane,
    eventText,
    lapStats,
    lapTicks,
    lapX,
    pauseLaps,
    shownEvents,
    timesAtPace,
    timeScale,
    timeTicks,
    timeY,
  } from './lib/analysis';

  let {
    api,
    snapshot,
    resultId,
    language,
    t,
  }: {
    api: Api;
    /** For the colours and names of the lanes, if the track is the same. */
    snapshot: Snapshot | null;
    /** The saved result shown, by its id. */
    resultId: number;
    language: string;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();
  let result = $state<SavedResult['result'] | null>(null);
  /** Whether a data import brought the result: its unknown drivers are
   * called so, not by their lane. */
  let imported = $state(false);
  /** The name race control gave the run, if any. */
  let name = $state<string | null>(null);
  /** The service's consistency rating, in the order of the entries. */
  let consistency = $state<EntryConsistency[]>([]);
  /** Why there is nothing to show: the request failed. */
  let problem = $state<string | null>(null);
  let loaded = $state(false);

  function show(saved: SavedResult) {
    result = saved.result;
    name = saved.name;
    imported = saved.data_import != null;
    consistency = saved.consistency;
    problem = null;
    loaded = true;
  }

  function fail(error: unknown) {
    result = null;
    problem = apiErrorText(error, t);
    loaded = true;
  }

  // The saved result is read once.
  $effect(() => {
    api.result(resultId).then(show, fail);
  });

  const entries = $derived(result ? analysisEntries(result.entries, null) : []);
  /** The lanes of the track the service has, if the result is of it. */
  const trackLanes = $derived(
    snapshot && result && snapshot.track.id === result.track.id ? snapshot.track.lanes : [],
  );
  const colorOf = (lane: number) => trackLanes[lane]?.color ?? 'var(--faint)';
  const driverOf = (entry: SavedResult['result']['entries'][number]) =>
    entryName(entry) ?? (imported ? t('driver.unknown') : null);
  const nameOf = (lane: number, run?: number) => {
    const entry = entryOn(result?.entries ?? [], lane, run);
    return (entry && driverOf(entry)) ?? laneName(trackLanes, lane, t);
  };
  const labelOf = (row: (typeof entries)[number]) => {
    const driver = driverOf(row.entry);
    const name = laneName(trackLanes, row.lane, t);
    return driver ? `${driver} · ${name}` : name;
  };
  /** Lines differ by dashes too, not only by colour. */
  const DASHES = ['', '10 6', '2 5', '14 5 3 5'];
  const dash = (index: number) => DASHES[index % DASHES.length];

  // The chart: 1100 × 320 units, stretched to its box.
  const W = 1100;
  const H = 320;
  const laps = $derived(Math.max(1, ...entries.map((row) => row.entry.lap_times_s.length)));
  /** The lap times of `entry` for the chart. */
  const chartTimes = (entry: SavedResult['result']['entries'][number]) =>
    timesAtPace(entry.lap_times_s, entry.laps_off_pace);
  const scale = $derived(timeScale(entries.map((row) => chartTimes(row.entry))));
  const ticks = $derived(timeTicks(scale));
  const events = $derived(shownEvents(result?.events ?? [], null));
  const pauses = $derived(pauseLaps(events));
  /** Half a lap either side of a lap, for its shading. */
  const lapWidth = $derived(laps <= 1 ? W : W / (laps - 1));
  const anyLaps = $derived(entries.some((row) => row.entry.lap_times_s.length > 0));

  const seconds = (value: number | null) =>
    formatLapTime(value === null ? null : Math.round(value * 1_000));
  /** The consistency rating of `entry`. */
  const ratingOf = (entry: SavedResult['result']['entries'][number]) =>
    result ? consistency[result.entries.indexOf(entry)] : undefined;
  /** The most consistent driver, if anyone is rated. */
  const steadiest = $derived.by(() => {
    if (result === null) return null;
    const index = mostConsistent(result.entries, consistency);
    return index === null ? null : result.entries[index];
  });
  const tickLabel = (value: number) => `${Number(value.toFixed(2))} s`;
  /** A speed of `entry` in km/h, scaled up if its car's scale is known. */
  const speedText = (metresPerSecond: number | undefined, scale: number | undefined) =>
    metresPerSecond === undefined
      ? '–'
      : t('analysis.speed_kmh', { speed: formatSpeed(speedOf(metresPerSecond, scale)) });

  const subtitle = $derived(
    result === null
      ? ''
      : [formatWhen(result.started_at, language), result.track.name, raceProfileName(result, t)]
          .filter(Boolean)
          .join(' · '),
  );
</script>

<div class="analysis">
  {#if result === null}
    <p class="message">{loaded ? problem : t('state.loading')}</p>
  {:else}
    <header>
      <div class="titles">
        <h1>{resultTitle(result, t, name)} · {t('analysis.lap_times')}</h1>
        <div class="subtitle">{subtitle}</div>
      </div>
      <div class="legend">
        {#each entries as row, index (row.entry)}
          <span class="key" style:--lane-color={colorOf(row.lane)}>
            <svg viewBox="0 0 24 6" aria-hidden="true">
              <line x1="0" y1="3" x2="24" y2="3" stroke-dasharray={dash(index)} />
            </svg>
            {labelOf(row)}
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
                <line
                  class="grid"
                  x1="0"
                  x2={W}
                  y1={timeY(tick, scale, H)}
                  y2={timeY(tick, scale, H)}
                />
              {/each}
              {#each entries as row, index (row.entry)}
                {@const times = chartTimes(row.entry)}
                {@const best = times.indexOf(Math.min(...times.map((time) => time ?? Infinity)))}
                <g style:--lane-color={colorOf(row.lane)}>
                  <path
                    class="line"
                    d={chartPath(times, scale, laps, W, H)}
                    stroke-dasharray={dash(index)}
                  />
                  {#if best >= 0}
                    {@const x = lapX(best + 1, laps, W)}
                    {@const y = timeY(times[best] ?? 0, scale, H)}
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
        <p class="muted">{t('analysis.no_laps')}</p>
      {/if}
      {#if entries.some((row) => (row.entry.laps_off_pace ?? []).length > 0)}
        <p class="muted">{t('analysis.off_pace')}</p>
      {/if}
    </section>

    {#if steadiest}
      <section class="card award">
        <dl>
          <div>
            <dt>{t('analysis.most_consistent')}</dt>
            <dd>
              {entryOrLane(
                steadiest,
                laneName(trackLanes, (steadiest.lane ?? 0) - 1, t),
                imported,
                t,
              )}
              <span class="stood mono">{formatSpread(ratingOf(steadiest)?.spread_s)}</span>
            </dd>
          </div>
        </dl>
      </section>
    {/if}

    <div class="cards">
      {#each entries as row (row.entry)}
        {@const stats = lapStats(row.entry.lap_times_s, row.entry.laps_off_pace)}
        {@const rating = ratingOf(row.entry)}
        {@const timing = timingSummary(row.entry)}
        <section class="card driver" style:--lane-color={colorOf(row.lane)}>
          <h2>{labelOf(row)}</h2>
          <dl>
            <div>
              <dt>{t('analysis.best')}</dt>
              <dd class="mono">{seconds(stats.best)}</dd>
            </div>
            <div>
              <dt>
                {t('analysis.average')}<HelpTip
                  {t}
                  topic={t('analysis.average')}
                  text={t('analysis.average_hint')}
                />
              </dt>
              <dd class="mono">{seconds(stats.average)}</dd>
            </div>
            <div>
              <dt>
                {t('analysis.spread')}<HelpTip
                  {t}
                  topic={t('analysis.spread')}
                  text={t('results.consistency_hint')}
                />
              </dt>
              <dd class="mono">
                {formatSpread(rating?.spread_s)}
                {#if rating && rating.left_out > 0}
                  <span class="stood">{t('results.left_out', { count: rating.left_out })}</span>
                {/if}
              </dd>
            </div>
            <div>
              <dt>{t('analysis.laps')}</dt>
              <dd class="mono">{stats.laps}</dd>
            </div>
            {#if timing && timing.sectors > 0}
              <div>
                <dt>{t('analysis.ideal_lap')}</dt>
                <dd class="mono">{seconds(timing.idealLap)}</dd>
              </div>
            {/if}
            {#if (row.entry.pit_stops ?? []).length > 0}
              {@const stops = row.entry.pit_stops ?? []}
              <div>
                <dt>{t('pits.title')}</dt>
                <dd class="mono" title={stops.map((stop) => seconds(stop.stood_s)).join(', ')}>
                  {stops.length}
                  <span class="stood">
                    {t('analysis.pit_total', {
                      duration: seconds(stops.reduce((sum, stop) => sum + stop.stood_s, 0)),
                    })}
                  </span>
                </dd>
              </div>
            {/if}
            {#if timing?.topSpeed}
              <div>
                <dt>{t('analysis.top_speed', { lap: timing.topSpeed.lap })}</dt>
                <dd class="mono">{speedText(timing.topSpeed.speed, row.entry.scale)}</dd>
              </div>
            {/if}
          </dl>
          {#if timing && timing.sectors > 0}
            <dl class="sectors">
              {#each timing.bestSectors as best, sector (sector)}
                <div>
                  <dt>{t('analysis.best_sector', { sector: sector + 1 })}</dt>
                  <dd class="mono">{seconds(best)}</dd>
                </div>
              {/each}
            </dl>
          {/if}
          {#if timing}
            <details class="fold">
              <summary>{t('analysis.lap_timing')}</summary>
              <div class="table-frame compact">
                <table class="mono">
                  <thead>
                    <tr>
                      <th>{t('analysis.lap')}</th>
                      {#each timing.bestSectors as _, sector (sector)}
                        <th>{t('analysis.sector', { sector: sector + 1 })}</th>
                      {/each}
                      {#if timing.topSpeed}<th>{t('analysis.speed')}</th>{/if}
                    </tr>
                  </thead>
                  <tbody>
                    {#each row.entry.lap_timing ?? [] as lap (lap.lap)}
                      <tr>
                        <td>
                          {lap.lap}{#if row.entry.laps_off_pace?.includes(lap.lap)}<OffPaceMark
                              {t}
                            />{/if}
                        </td>
                        {#each timing.bestSectors as best, sector (sector)}
                          {@const time = lap.sectors_s?.[sector] ?? null}
                          <td class:fastest={time !== null && time === best}>{seconds(time)}</td>
                        {/each}
                        {#if timing.topSpeed}
                          <td class:fastest={lap.top_speed_m_s === timing.topSpeed.speed}>
                            {speedText(lap.top_speed_m_s, row.entry.scale)}
                          </td>
                        {/if}
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            </details>
          {/if}
        </section>
      {/each}
      <section class="card events">
        <h2>
          {t('analysis.events')}
          <a class="full-log alone" href={logUrl(resultId)}>{t('analysis.full_log')}</a>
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
              {eventText(
                event,
                nameOf,
                t,
                result?.penalties,
                result?.corrections,
                teamDrivers(result?.entries ?? []),
              )}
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
    /* One pixel of the 1280 × 800 draft; on a page of the app at its size. */
    --v: 1px;
    display: flex;
    flex-direction: column;
    gap: calc(20 * var(--v));
  }

  .message {
    margin: auto;
    max-width: 40em;
    text-align: center;
    font-size: calc(26 * var(--v));
    color: var(--muted);
  }

  /* The keys of the lines beside the title, below it where the names are
     too long for that. */
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: calc(12 * var(--v)) calc(24 * var(--v));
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
    min-width: 0;
    gap: calc(8 * var(--v)) calc(20 * var(--v));
    font-size: calc(15 * var(--v));
    font-weight: 600;
  }

  .key {
    display: flex;
    align-items: center;
    gap: calc(8 * var(--v));
  }

  .key svg {
    flex: none;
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

  .award dl {
    grid-template-columns: minmax(0, 1fr);
  }

  /* A long name on a phone breaks rather than run out of its card. */
  .award dd {
    overflow-wrap: anywhere;
    hyphens: auto;
  }

  .chart {
    height: clamp(280px, 50vh, 560px);
    display: flex;
  }

  /* No laps yet: the empty list's text in the middle of the chart. */
  .chart > .muted {
    margin: auto;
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
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(calc(260 * var(--v)), 1fr));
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

  .stood {
    display: inline-block;
    font-size: calc(14 * var(--v));
    line-height: 1.3;
    font-weight: 400;
    color: var(--muted);
  }

  .sectors {
    margin-top: calc(12 * var(--v));
    grid-template-columns: repeat(auto-fill, minmax(calc(100 * var(--v)), 1fr));
  }

  .sectors dd {
    font-size: calc(18 * var(--v));
  }

  details {
    margin-top: calc(12 * var(--v));
    font-size: calc(14 * var(--v));
  }

  summary {
    color: var(--muted);
  }

  details .table-frame {
    margin-top: calc(8 * var(--v));
  }

  details th,
  details td {
    text-align: right;
  }

  td.fastest {
    font-weight: 700;
    color: var(--fastest);
  }

  .events {
    display: flex;
    flex-direction: column;
    grid-column: 1 / -1;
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
    gap: calc(10 * var(--v));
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
