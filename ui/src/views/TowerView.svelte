<script lang="ts">
  // The timing tower: the standings as a table, leader first, with the
  // clock, the fastest lap and the race events beside it. Sizes follow the
  // 1280 × 800 draft and scale with the screen; rows shrink to fit 8 lanes, and
  // more than 8 get dense rows (`denseRows`).
  import TrackLogo from '../TrackLogo.svelte';
  import { isRace, usesFuel } from '../lib/protocol';
  import FuelBar from '../FuelBar.svelte';
  import TireBar from '../TireBar.svelte';
  import WeatherBanner from '../WeatherBanner.svelte';
  import { formatClock, formatLapTime } from '../lib/format';
  import { laneLabel, laneName } from '../lib/lanes';
  import { penaltyBadges } from '../lib/penalties';
  import { pitBadge } from '../lib/pits';
  import { changeBadge } from '../lib/teams';
  import type { LogViewProps } from '../lib/views/props';
  import { gapLabel, sessionTitle } from '../lib/session';
  import { clockText, raceClock } from '../lib/views/clock';
  import { denseRows } from '../lib/views/layout';
  import { laneViewName } from '../lib/views/names';
  import { formatSpeed, lapSpeeds, showsSpeed } from '../lib/views/speed';
  import { fastestLap, offMeanText, spreadText, viewRows } from '../lib/views/standings';
  import { draftWidth, nameLines, towerColumns } from '../lib/views/tower';
  import DriverName from './DriverName.svelte';
  import FinishMark from './FinishMark.svelte';
  import LaneStartMark from './LaneStartMark.svelte';
  import { raceMark } from '../lib/knockout';
  import { laneStart } from '../lib/startLights';

  let { snapshot, lanes, speed, log, trackLogo = null, t }: LogViewProps = $props();

  const rows = $derived(viewRows(snapshot.standings, lanes, snapshot.kind));
  const clock = $derived(raceClock(snapshot));
  const fastest = $derived(fastestLap(snapshot.standings));
  const race = $derived(isRace(snapshot.kind));
  const ranked = $derived(snapshot.state !== 'setup');
  /** The tank column also holds the tires, below the tank. */
  const withFuel = $derived(
    usesFuel(snapshot.kind) && (snapshot.fuel || snapshot.tires !== undefined),
  );
  const dense = $derived(denseRows(rows.length));
  const withSpeed = $derived(showsSpeed(snapshot, lanes, speed));
  let innerWidth = $state(window.innerWidth);
  let innerHeight = $state(window.innerHeight);
  const layout = $derived(
    towerColumns(
      { race, speed: withSpeed, fuel: withFuel, markByName: dense && !withFuel },
      draftWidth(innerWidth, innerHeight),
    ),
  );
  const lines = $derived(nameLines(rows.length, innerWidth, innerHeight));
  const withInterval = $derived(layout.some(({ column }) => column === 'interval'));
  /** A consistency race shows the spread and the last lap's deviation from
   * the driver's mean in place of the gap and the interval. */
  const consistency = $derived(rows.some((row) => row.consistency !== null));
  /** The driver's name takes the rest. */
  const columns = $derived(
    layout
      .map(({ column, width }) =>
        column === 'name' ? 'minmax(0, 1fr)' : `calc(${width} * var(--v))`,
      )
      .join(' '),
  );
</script>

<svelte:window bind:innerWidth bind:innerHeight />

<div class="tower">
  <div class="board">
    <div class="heading">
      <div class="title">
        <TrackLogo src={trackLogo} name={snapshot.track.name} height="calc(40 * var(--v))" />
        <div class="session">
          {sessionTitle(snapshot, t)}
        </div>
      </div>
      <div class="track">
        {snapshot.track.name}
        <WeatherBanner weather={snapshot.weather} {t} />
        <span
          class="state-badge"
          class:running={snapshot.state === 'running'}
          class:paused={snapshot.state === 'paused'}
        >
          {t(`status.${snapshot.state}`)}
        </span>
      </div>
    </div>

    <div class="row head" style:grid-template-columns={columns}>
      <span>{t('column.position')}</span>
      <span>{t('column.lane')}</span>
      <span>{t('view.driver')}</span>
      <span>{t('view.laps_short')}</span>
      <span>{t('column.last')}</span>
      <span>{t('column.best')}</span>
      {#if withSpeed}<span>{t('view.kmh')}</span>{/if}
      {#if race}
        <span>{t(consistency ? 'view.spread' : 'view.gap')}</span>
      {/if}
      {#if withInterval}<span>{t(consistency ? 'view.off_mean' : 'view.interval')}</span>{/if}
      {#if withFuel}<span>{t(snapshot.fuel ? 'column.fuel' : 'tires.label')}</span>{/if}
    </div>

    <div class="rows" class:dense>
      {#each rows as entry (entry.lane)}
        {@const info = snapshot.track.lanes[entry.lane]}
        {@const speeds = lapSpeeds(snapshot, entry.lane, entry, speed)}
        {@const start = laneStart(snapshot, entry.lane)}
        <div class="row" style:grid-template-columns={columns}>
          <span class="position mono" class:leader={ranked && entry.position === 1}>
            {ranked ? entry.position : ''}
          </span>
          <span class="badge" style:--lane-color={info?.color}>{entry.lane + 1}</span>
          <span class="name">
            <span class="label">
              <DriverName name={laneViewName(snapshot, entry.lane, t)} {lines} />
            </span>
            {#if raceMark(entry) && dense && !withFuel}
              <span class="mark"><FinishMark mark={raceMark(entry) ?? undefined} {t} /></span>
            {:else if start && dense && !withFuel}
              <span class="mark"><LaneStartMark {start} {t} /></span>
            {/if}
          </span>
          <span class="mono">{entry.laps}</span>
          <span
            class="mono"
            class:fastest={entry.newBest && entry.fastest}
            class:personal={entry.newBest && !entry.fastest}
          >
            {formatLapTime(entry.last_lap_ms)}
          </span>
          <span
            class="mono"
            class:fastest={entry.fastest}
            class:personal={entry.newBest && !entry.fastest}
          >
            {formatLapTime(entry.best_lap_ms)}
          </span>
          {#if withSpeed}
            <span class="mono muted">{speeds ? formatSpeed(speeds.last) : ''}</span>
          {/if}
          {#if race}
            <span class="mono muted">
              {entry.consistency ? spreadText(entry.consistency) : gapLabel(entry.gap, t) || '–'}
              {#if entry.penalty_ms > 0}
                <span class="penalty">
                  {t('standing.penalty', { time: formatLapTime(entry.penalty_ms) })}
                </span>
              {/if}
              {#each penaltyBadges(entry, t) as badge (badge)}
                <span class="penalty">{badge}</span>
              {/each}
              {#if pitBadge(entry, t)}
                <span class="pits">{pitBadge(entry, t)}</span>
              {/if}
              {#if changeBadge(entry, t)}
                <span class="pits">{changeBadge(entry, t)}</span>
              {/if}
            </span>
          {/if}
          {#if withInterval}
            <span class="mono muted">
              {(entry.consistency
                ? offMeanText(entry.consistency.last_off_mean_ms)
                : gapLabel(entry.interval, t)) || '–'}
            </span>
          {/if}
          {#if withFuel}
            <span class="tank">
              {#if raceMark(entry) && dense}
                <FinishMark mark={raceMark(entry) ?? undefined} {t} />
              {:else if start && dense}
                <LaneStartMark {start} {t} />
              {:else}
                {#if entry.fuel}<FuelBar fuel={entry.fuel} {t} />{/if}
                {#if entry.tires}<TireBar tires={entry.tires} rules={snapshot.tires} {t} />{/if}
              {/if}
            </span>
          {/if}
          {#if raceMark(entry) && !dense}
            <div class="finish"><FinishMark mark={raceMark(entry) ?? undefined} {t} /></div>
          {:else if start && !dense}
            <div class="finish"><LaneStartMark {start} {t} /></div>
          {/if}
        </div>
      {/each}
    </div>

    <div class="legend">
      <span><span class="fastest">■</span> {t('view.legend.fastest')}</span>
      <span><span class="personal">■</span> {t('view.legend.personal_best')}</span>
    </div>
  </div>

  <aside>
    <div class="box">
      <div class="caption">
        {t(clock.counts === 'remaining' ? 'view.remaining' : 'view.elapsed')}
      </div>
      <div class="clock mono">
        {clockText(clock)}
      </div>
      {#if clock.progress !== null}
        <div class="progress"><div style:width="{clock.progress * 100}%"></div></div>
      {/if}
      {#if clock.laps}
        <div class="detail">
          {t('view.leader_lap', { lap: clock.laps.lap, total: clock.laps.total })}
        </div>
      {/if}
    </div>

    <div class="box">
      <div class="caption">{t('view.fastest_lap')}</div>
      <div class="fastest-time mono">{formatLapTime(fastest?.ms ?? null)}</div>
      {#if fastest}
        <div class="detail">
          {laneLabel(snapshot.track.lanes, fastest.lane, t)}
          {#if snapshot.track.lanes[fastest.lane]?.driver}
            · {laneName(snapshot.track.lanes, fastest.lane, t)}
          {/if}
        </div>
      {/if}
    </div>

    <div class="box events">
      <div class="caption">{t('view.events')}</div>
      {#each log as entry (entry.id)}
        <div class="event">
          <span class="mono muted">{formatClock(entry.at_ms, 'down')}</span>
          {entry.text}
        </div>
      {:else}
        <div class="event muted">{t('view.no_events')}</div>
      {/each}
    </div>
  </aside>
</div>

<style>
  .tower {
    /* One pixel of the 1280 × 800 draft. */
    --v: min(100vw / 1280, 100vh / 800);
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    padding: calc(28 * var(--v));
    display: flex;
    gap: calc(24 * var(--v));
    font-family: var(--font-view);
    background: var(--page-bg);
    color: var(--fg);
  }

  .muted {
    color: var(--muted);
  }

  .board {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: calc(12 * var(--v));
  }

  .heading {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: calc(16 * var(--v));
  }

  .title {
    display: flex;
    align-items: center;
    gap: calc(16 * var(--v));
    min-width: 0;
  }

  .session {
    font-family: var(--font-headings);
    font-size: calc(26 * var(--v));
    font-weight: 800;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .track {
    display: flex;
    align-items: baseline;
    gap: calc(12 * var(--v));
    font-size: calc(15 * var(--v));
    color: var(--muted);
    white-space: nowrap;
  }

  .row {
    display: grid;
    gap: calc(8 * var(--v));
    align-items: center;
    padding: 0 calc(16 * var(--v));
  }

  .tank {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: calc(2 * var(--v));
    font-size: calc(14 * var(--v));
    --fuel-bar-height: calc(8 * var(--v));
    /* Room for a word beside the percent. */
    --fuel-bar-min: 1.5em;
    white-space: nowrap;
  }

  .penalty {
    display: block;
    font-size: calc(12 * var(--v));
    color: var(--highlight);
  }

  .pits {
    display: block;
    font-size: calc(12 * var(--v));
    color: var(--muted);
  }

  .head {
    font-size: calc(13 * var(--v));
    color: var(--muted);
    font-weight: 600;
    letter-spacing: 0.5px;
    text-transform: uppercase;
  }

  .rows {
    display: flex;
    flex-direction: column;
    gap: calc(12 * var(--v));
    min-height: 0;
    flex-shrink: 1;
  }

  .rows .row {
    position: relative;
    flex: 0 1 calc(84 * var(--v));
    min-height: calc(40 * var(--v));
    /* The values a little above the middle: room for the finish mark. */
    box-sizing: border-box;
    padding-bottom: calc(10 * var(--v));
    background: var(--surface);
    border-radius: calc(10 * var(--v));
    font-size: calc(20 * var(--v));
  }

  /* Along the bottom of the row, from the laps to the best lap: nothing
     stands there, whatever the width of the columns; the last name stands
     beside it. */
  .finish {
    position: absolute;
    grid-column: 4 / 7;
    left: 0;
    right: 0;
    bottom: 0;
    --finish-size: calc(18 * var(--v));
  }

  /* Up to 16 rows: narrower gaps, rows that may shrink further and
     smaller text. They have no room below the values: the finish mark
     takes the tank's place, else stands beside the name. */
  .rows.dense {
    gap: calc(4 * var(--v));
  }

  .rows.dense .row {
    flex-basis: calc(40 * var(--v));
    min-height: calc(24 * var(--v));
    padding-bottom: 0;
    --finish-size: calc(13 * var(--v));
    border-radius: calc(6 * var(--v));
    font-size: calc(15 * var(--v));
  }

  .rows.dense .position {
    font-size: calc(18 * var(--v));
  }

  .rows.dense .badge {
    width: calc(24 * var(--v));
    height: calc(24 * var(--v));
    border-radius: calc(5 * var(--v));
  }

  .position {
    font-size: calc(28 * var(--v));
    font-weight: 700;
  }

  /* The leader, in the colour a theme may give position 1. */
  .position.leader {
    color: var(--leader, var(--fg));
  }

  .badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: calc(36 * var(--v));
    height: calc(36 * var(--v));
    border-radius: calc(8 * var(--v));
    background: var(--lane-color);
    color: var(--on-lane);
    font-weight: 800;
  }

  .name {
    display: flex;
    align-items: center;
    gap: calc(8 * var(--v));
    min-width: 0;
    font-weight: 600;
  }

  .mark {
    flex: none;
  }

  .label {
    flex: 1;
    min-width: 0;
  }

  .fastest {
    color: var(--fastest);
  }

  .personal {
    color: var(--personal-best);
  }

  .legend {
    display: flex;
    gap: calc(20 * var(--v));
    margin-top: calc(4 * var(--v));
    font-size: calc(14 * var(--v));
    color: var(--muted);
  }

  aside {
    width: calc(300 * var(--v));
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: calc(16 * var(--v));
  }

  .box {
    background: var(--surface);
    border-radius: calc(12 * var(--v));
    padding: calc(20 * var(--v));
    display: flex;
    flex-direction: column;
    gap: calc(6 * var(--v));
  }

  .caption {
    font-size: calc(13 * var(--v));
    color: var(--muted);
    font-weight: 600;
    text-transform: uppercase;
  }

  .clock {
    font-size: calc(56 * var(--v));
    font-weight: 700;
    line-height: 1.1;
  }

  .progress {
    height: calc(6 * var(--v));
    margin-top: calc(4 * var(--v));
    background: var(--bg);
    border-radius: calc(3 * var(--v));
    overflow: hidden;
  }

  .progress div {
    height: 100%;
    background: var(--accent);
    border-radius: calc(3 * var(--v));
  }

  .detail {
    font-size: calc(15 * var(--v));
    color: var(--muted);
  }

  .fastest-time {
    font-size: calc(32 * var(--v));
    font-weight: 700;
    color: var(--fastest);
  }

  .events {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    gap: calc(12 * var(--v));
  }

  .event {
    font-size: calc(15 * var(--v));
    line-height: 1.4;
  }
</style>
