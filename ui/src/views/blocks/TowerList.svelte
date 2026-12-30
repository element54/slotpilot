<script lang="ts">
  // The board of the timing tower: the session, the track and the state
  // above the standings as a table, leader first, and the legend of the
  // lap colours below. Sizes follow the 1280 × 800 draft of the tower and
  // scale with `--v`; the columns are worked out for its area (lib/views/
  // tower.ts), in the tower the window, as the tower's root fills it. Rows
  // shrink to fit 8 lanes, and more than 8 get dense rows (`denseRows`);
  // all are as high as the highest needs, and where the board has no room
  // for that, a gap with the notes below it and the tank with the tires get
  // smaller by themselves (`fitAlone`) instead of being cut off, as does a
  // word beside the tires that has no room.
  // Fewer rows grow to fill the board, and what they show with them as far
  // as the columns have room (`rowSizes`: `--grow`, and `--r` for the
  // values, `--n` for the name, the place and the lane). The block
  // `tower-list`.
  import { stateKey } from '../../lib/meeting';
  import { tireWeather } from '../../lib/tires';
  import RaceLogo from '../RaceLogo.svelte';
  import { isRace, usesFuel } from '../../lib/protocol';
  import FuelBar from '../../FuelBar.svelte';
  import TireBar from '../../TireBar.svelte';
  import WeatherBanner from '../../WeatherBanner.svelte';
  import { fitAlone } from '../../lib/fit';
  import { formatLapTime } from '../../lib/format';
  import { penaltyBadges } from '../../lib/penalties';
  import { pitBadge } from '../../lib/pits';
  import { changeBadge } from '../../lib/teams';
  import type { ViewProps } from '../../lib/views/props';
  import type { ViewArea } from '../../lib/views/viewApi';
  import { gapLabel, sessionTitle } from '../../lib/session';
  import { denseRows } from '../../lib/views/layout';
  import { laneViewName } from '../../lib/views/names';
  import { formatSpeed, lapSpeeds, showsSpeed } from '../../lib/views/speed';
  import { lanesOfEveryone, withEveryone } from '../../lib/views/practice';
  import { offMeanText, spreadText, rowsOf } from '../../lib/views/standings';
  import { metreLapWidth, runMetreLapDigits } from '../../lib/metreLaps';
  import LapsCount from '../../LapsCount.svelte';
  import {
    draftWidth,
    fuelHeading,
    nameLines,
    rowSizes,
    towerColumns,
    type TowerContent,
  } from '../../lib/views/tower';
  import DriverName from '../DriverName.svelte';
  import FinishMark from '../FinishMark.svelte';
  import LaneStartMark from '../LaneStartMark.svelte';
  import { raceMark } from '../../lib/knockout';
  import { laneStart } from '../../lib/startLights';

  let {
    snapshot,
    lanes,
    speed,
    trackLogo = null,
    showLogo = true,
    area,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 'speed' | 'trackLogo' | 'showLogo' | 't'> & {
    /** The block's area in CSS pixels: in the tower, the window. */
    area: ViewArea;
  } = $props();

  /** Also who waits for a lane in a practice whose drivers take turns: with
   * no lane beside the name. */
  const everyone = $derived(withEveryone(snapshot));
  const rows = $derived(rowsOf(snapshot, lanesOfEveryone(snapshot, everyone, lanes)));
  const metreDigits = $derived(runMetreLapDigits(snapshot));
  const race = $derived(isRace(snapshot.kind));
  const ranked = $derived(snapshot.state !== 'setup');
  /** The tank column also holds the tires, below the tank. */
  const withFuel = $derived(
    usesFuel(snapshot.kind) && (snapshot.fuel || snapshot.tires !== undefined),
  );
  const dense = $derived(denseRows(rows.length));
  const withSpeed = $derived(showsSpeed(snapshot, lanes, speed));
  const content: TowerContent = $derived({
    race,
    speed: withSpeed,
    fuel: withFuel,
    markByName: dense && !withFuel,
    metreDigits: metreLapWidth(
      metreDigits,
      rows.map((row) => row.metre_lap),
    ),
  });
  const sizes = $derived(rowSizes(content, rows.length, area.width, area.height));
  const layout = $derived(towerColumns(content, draftWidth(area.width, area.height), sizes.scale));
  const lines = $derived(nameLines(rows.length, area.width, area.height));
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

<div
  class="board"
  style:--grow={sizes.grow}
  style:--r="calc({sizes.scale} * var(--v))"
  style:--n="calc({sizes.name} * var(--v))"
>
  <div class="heading">
    <div class="title">
      {#if showLogo}
        <RaceLogo track={trackLogo} name={snapshot.track.name} height="calc(40 * var(--v))" />
      {/if}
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
        {t(stateKey(snapshot))}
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
    {#if withFuel}<span>
        {t(
          fuelHeading(
            Boolean(snapshot.fuel),
            rows.some((row) => row.tires),
          ),
        )}
      </span>{/if}
  </div>

  <div class="rows" class:dense>
    {#each rows as entry (entry.lane)}
      {@const info = everyone.track.lanes[entry.lane]}
      {@const speeds = lapSpeeds(snapshot, entry.lane, entry, speed)}
      {@const start = laneStart(snapshot, entry.lane)}
      <div class="row" style:grid-template-columns={columns}>
        <span class="position mono" class:leader={ranked && entry.position === 1}>
          {ranked ? entry.position : ''}
        </span>
        <span class="badge" style:--lane-color={info?.color}>
          {snapshot.track.lanes[entry.lane] ? entry.lane + 1 : ''}
        </span>
        <span class="name">
          <span class="label">
            <DriverName name={laneViewName(everyone, entry.lane, t)} {lines} />
          </span>
          {#if raceMark(entry) && dense && !withFuel}
            <span class="mark"><FinishMark mark={raceMark(entry) ?? undefined} {t} /></span>
          {:else if start && dense && !withFuel}
            <span class="mark"><LaneStartMark {start} {t} /></span>
          {/if}
        </span>
        <span class="mono">
          <LapsCount laps={entry.laps} metreLap={entry.metre_lap} digits={metreDigits} {t} />
        </span>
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
          <span class="mono muted fitted" use:fitAlone>
            {entry.consistency ? spreadText(entry.consistency) : gapLabel(entry.gap, t) || '–'}
            <span class="notes">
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
          <span class="tank fitted" use:fitAlone>
            {#if raceMark(entry) && dense}
              <FinishMark mark={raceMark(entry) ?? undefined} {t} />
            {:else if start && dense}
              <LaneStartMark {start} {t} />
            {:else}
              {#if entry.fuel}<FuelBar fuel={entry.fuel} {t} />{/if}
              {#if entry.tires}<TireBar
                  tires={entry.tires}
                  rules={snapshot.tires}
                  weather={tireWeather(snapshot)}
                  {t}
                />{/if}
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

<style>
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
    gap: calc(8 * var(--r));
    align-items: center;
    padding: 0 calc(16 * var(--v));
  }

  /* A cell of several lines, as high as its row; where they have no room,
     they are drawn smaller (`fitAlone` sets --fit). */
  .fitted {
    --s: calc(var(--fit, 1) * var(--r));
    align-self: stretch;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    justify-content: safe center;
    font-size: calc(1em * var(--fit, 1));
  }

  .tank {
    gap: calc(2 * var(--s));
    font-size: calc(14 * var(--s));
    --fuel-bar-height: calc(8 * var(--s));
    /* Room for a word beside the percent. */
    --fuel-bar-min: 1.5em;
    white-space: nowrap;
  }

  /* Side by side where they fit, if the rows are low: more than eight
     lanes, or a low window. */
  .rows.dense .notes {
    display: flex;
    flex-wrap: wrap;
    column-gap: 1ch;
  }

  @media (max-height: 800px) {
    .notes {
      display: flex;
      flex-wrap: wrap;
      column-gap: 1ch;
    }
  }

  .penalty {
    display: block;
    font-size: calc(12 * var(--s));
    color: var(--highlight);
  }

  .pits {
    display: block;
    font-size: calc(12 * var(--s));
    color: var(--muted);
  }

  .head {
    font-size: calc(13 * var(--v));
    color: var(--muted);
    font-weight: 600;
    letter-spacing: 0.5px;
    text-transform: uppercase;
  }

  /* All rows as high as the highest needs, and lower together where the
     board has no room for that. */
  .rows {
    display: grid;
    grid-auto-rows: minmax(0, 1fr);
    gap: calc(12 * var(--v));
    min-height: 0;
    flex-shrink: 1;
  }

  .rows .row {
    position: relative;
    --row: calc(84 * var(--grow) * var(--v));
    grid-template-rows: minmax(0, 1fr);
    /* The values a little above the middle: room for the finish mark. */
    box-sizing: border-box;
    --below: calc(10 * var(--v));
    padding-bottom: var(--below);
    background: var(--surface);
    border-radius: calc(10 * var(--v));
    font-size: calc(20 * var(--r));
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
    --row: calc(40 * var(--v));
    --below: 0px;
    --finish-size: calc(13 * var(--v));
    border-radius: calc(6 * var(--v));
    font-size: calc(15 * var(--v));
  }

  .rows.dense .position {
    font-size: calc(18 * var(--v));
  }

  .rows.dense .name {
    font-size: inherit;
  }

  .rows.dense .badge {
    width: calc(24 * var(--v));
    height: calc(24 * var(--v));
    border-radius: calc(5 * var(--v));
  }

  .position {
    align-self: stretch;
    display: flex;
    align-items: center;
    font-size: calc(28 * var(--n));
    font-weight: 700;
  }

  /* Makes the row as high as the draft has it, where there is room. */
  .rows .position::before {
    content: '';
    height: calc(var(--row) - var(--below));
  }

  /* The leader, in the colour a theme may give position 1. */
  .position.leader {
    color: var(--leader, var(--fg));
  }

  .badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: calc(36 * var(--n));
    height: calc(36 * var(--n));
    max-height: 100%;
    border-radius: calc(8 * var(--n));
    background: var(--lane-color);
    color: var(--on-lane);
    font-weight: 800;
  }

  .name {
    display: flex;
    align-items: center;
    gap: calc(8 * var(--v));
    min-width: 0;
    font-size: calc(20 * var(--n));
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
</style>
