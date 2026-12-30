<script lang="ts">
  // The cards of the driver cockpit: a panel per chosen lane with only
  // that driver's values, meant for a screen in front of the driver's
  // seat, in a grid that fills the block's field. A panel is wide, the
  // cards beside the last lap (sizes of the 1280 × 800 draft), or tall,
  // the cards below it (680 × 1000), whichever the grid draws larger
  // (`cockpitGrid`); each scales with its own size, so that several lanes
  // can share one screen. Above them the weather, once for all lanes, as
  // the views' heads show it. The block `cockpit-cards`, the driver
  // cockpit's one part.
  import { formatLapTime } from '../../lib/format';
  import { isDriven, laneName } from '../../lib/lanes';
  import type { ViewProps } from '../../lib/views/props';
  import {
    cockpitFieldHeight,
    cockpitGrid,
    lapDelta,
    lapTarget,
    recentLaps,
    trackState,
  } from '../../lib/views/cockpit';
  import { anyLastName, laneViewName, oneLine } from '../../lib/views/names';
  import { fastestTimeOf, rowsOf } from '../../lib/views/standings';
  import { runMetreLapDigits } from '../../lib/metreLaps';
  import LapsCount from '../../LapsCount.svelte';
  import DriverCards from '../DriverCards.svelte';
  import DriverName from '../DriverName.svelte';
  import FinishMark from '../FinishMark.svelte';
  import LaneStartMark from '../LaneStartMark.svelte';
  import { raceMark } from '../../lib/knockout';
  import { laneStart } from '../../lib/startLights';
  import LapCompare from '../LapCompare.svelte';
  import GhostBar from '../GhostBar.svelte';
  import { FitGroup, fitCards } from '../../lib/fit';
  import { weatherBanner } from '../../lib/tires';
  import WeatherBanner from '../../WeatherBanner.svelte';

  let {
    snapshot,
    lanes,
    speed,
    ghost = null,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 'speed' | 'ghost' | 't'> = $props();

  const hold = $derived(anyLastName(snapshot, lanes));
  const rows = $derived(rowsOf(snapshot, lanes));
  const metreDigits = $derived(runMetreLapDigits(snapshot));
  const standing = (lane: number) => snapshot.standings.find((entry) => entry.lane === lane);
  const fastest = $derived(fastestTimeOf(snapshot));
  const target = $derived(
    lapTarget(snapshot.kind, snapshot.mode, snapshot.qualifying.length, snapshot.knockout),
  );
  // The field and the gap between the panels (2 % of the window's shorter
  // side, as the grid's style has it), for the grid's shape: the room of the
  // weather and of what the frame lays over the cockpit (the lamps of a
  // pause, race control's buttons …) counts as the grid's, so that the
  // panels keep their places when it comes and goes.
  let width = $state(0);
  let height = $state(0);
  let weatherHeight = $state(0);
  let overHeight = $state(0);
  let windowWidth = $state(0);
  let windowHeight = $state(0);
  const gap = $derived(Math.min(windowWidth, windowHeight) * 0.02);
  const weather = $derived(weatherBanner(snapshot.weather) !== null);
  const grid = $derived(
    cockpitGrid(
      lanes.length,
      width,
      cockpitFieldHeight(height, gap, {
        weather: weather ? weatherHeight : 0,
        over: overHeight,
      }),
      gap,
    ),
  );
  const ranked = $derived(snapshot.state !== 'setup');
  const track = $derived(trackState(snapshot));
  // The cards of all lanes at one size, so that they line up.
  const fitting = new FitGroup();
</script>

<svelte:window bind:innerWidth={windowWidth} bind:innerHeight={windowHeight} />

<div class="over" bind:offsetHeight={overHeight}></div>

{#if weather}
  <div class="weather" bind:offsetHeight={weatherHeight}>
    <WeatherBanner weather={snapshot.weather} {t} />
  </div>
{/if}

<div
  class="cards"
  class:tall={grid.tall}
  style:--columns={grid.columns}
  style:--rows={grid.rows}
  bind:clientWidth={width}
  bind:clientHeight={height}
>
  {#each lanes as lane (lane)}
    {@const entry = rows.find((row) => row.lane === lane)}
    {@const start = laneStart(snapshot, lane)}
    {@const own = standing(lane)}
    {@const info = snapshot.track.lanes[lane]}
    {@const delta = own ? lapDelta(own) : null}
    {@const laps = own ? recentLaps(own, fastest) : []}
    <div class="slot">
      <section class="seat" style:--lane-color={info?.color}>
        <header>
          <div class="lane">{laneName(snapshot.track.lanes, lane, t)}</div>
          <div class="name">
            <DriverName
              name={isDriven(info) ? laneViewName(snapshot, lane, t) : oneLine('')}
              {hold}
            />
          </div>
          <div class="caption">{t('view.lap')}</div>
          <div class="lap mono">
            <LapsCount
              laps={entry?.laps ?? 0}
              metreLap={entry?.metre_lap}
              digits={metreDigits}
              {t}
            />{#if target !== null}<span class="total">
                &nbsp;/ {target}
              </span>{/if}
          </div>
          {#if ranked && entry}
            <div class="position mono" class:leader={entry.position === 1}>P{entry.position}</div>
          {/if}
        </header>

        <div class="body">
          <div class="driver-card main">
            {#if entry && raceMark(entry)}
              <div class="finish">
                <FinishMark
                  mark={raceMark(entry) ?? undefined}
                  position={ranked ? entry.position : null}
                  {t}
                />
              </div>
            {:else if start}
              <div class="finish"><LaneStartMark {start} {t} /></div>
            {/if}
            <div class="driver-card-label">{t('view.last_lap')}</div>
            <div class="last mono">{formatLapTime(entry?.last_lap_ms ?? null)}</div>
            <div class="compare">
              {#if delta !== null && own?.previous_best_lap_ms != null}
                <LapCompare {delta} previousBestMs={own.previous_best_lap_ms} {t} />
              {/if}
            </div>
            {#if ghost}
              <div class="ghost"><GhostBar {snapshot} {lane} {ghost} {t} /></div>
            {/if}
            <div class="laps">
              {#each laps as recent (recent.lap)}
                <div class="recent">
                  <div class="number">{t('cockpit.lap_short', { lap: recent.lap })}</div>
                  <div
                    class="time mono mark-{recent.mark}"
                    title={recent.mark === 'off-pace' ? t('laps.off_pace') : undefined}
                  >
                    {formatLapTime(recent.ms)}
                  </div>
                </div>
              {/each}
            </div>
          </div>

          <div class="side" use:fitCards={fitting}>
            <DriverCards {snapshot} {lane} {entry} {speed} {t} aheadLane />

            <div class="driver-card status">
              <div class="dot" class:on={track.powered}></div>
              <div>
                <div class="status-text">{t(track.key)}</div>
                {#if track.detail}
                  <div class="hint">{t(track.detail)}</div>
                {/if}
              </div>
            </div>
          </div>
        </div>
      </section>
    </div>
  {/each}
</div>

<style>
  /* Never seen: as high as the room the cockpit leaves for what lies over
     it (layoutRoots.css), to measure it. In a layout's field there is none. */
  .over {
    position: absolute;
    visibility: hidden;
    width: 0;
    height: var(--room-over, 0px);
  }

  /* The weather above the panels, as far from them as they are apart. */
  .weather {
    flex: none;
    display: flex;
    justify-content: center;
    margin-bottom: min(2vw, 2vh);
    font-size: clamp(12px, 2.4vh, 32px);
  }

  /* The room left in the cockpit's column, or the block's field. */
  .cards {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-template-rows: repeat(var(--rows), minmax(0, 1fr));
    gap: min(2vw, 2vh);
  }

  .slot {
    container-type: size;
    min-width: 0;
    min-height: 0;
  }

  .seat {
    /* One pixel of the 1280 × 800 draft, less its outer margin. */
    --seat-u: min(100cqw / 1224, 100cqh / 744);
    --u: var(--seat-u);
    --card-padding: calc(24 * var(--u));
    --card-radius: calc(20 * var(--u));
    --card-big: calc(44 * var(--u));
    --fuel-bar-height: calc(28 * var(--u));
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: calc(20 * var(--u));
    overflow: hidden;
  }

  /* Tall: one pixel of the 680 × 1000 draft. */
  .tall .seat {
    --seat-u: min(100cqw / 680, 100cqh / 1000);
  }

  header {
    display: flex;
    align-items: center;
    gap: calc(20 * var(--u));
    padding: calc(16 * var(--u)) calc(28 * var(--u));
    border-radius: calc(16 * var(--u));
    background: var(--lane-color, var(--accent));
    color: var(--on-lane);
  }

  .lane {
    font-size: calc(22 * var(--u));
    font-weight: 800;
    text-transform: uppercase;
    white-space: nowrap;
  }

  .name {
    flex-grow: 1;
    min-width: 0;
    font-size: calc(38 * var(--u));
    font-weight: 800;
  }

  .caption {
    font-size: calc(22 * var(--u));
    font-weight: 600;
  }

  .lap,
  .position {
    font-size: calc(44 * var(--u));
    font-weight: 800;
  }

  /* With the target or the metre lap on one line, the name giving way. */
  .lap {
    --metre-lap-size: calc(32 * var(--u));
    white-space: nowrap;
  }

  .total {
    font-size: calc(24 * var(--u));
  }

  .position {
    padding: calc(2 * var(--u)) calc(18 * var(--u));
    border-radius: calc(12 * var(--u));
    background: var(--on-lane);
    color: var(--lane-color, var(--accent));
  }

  /* The leader, in the colour a theme may give position 1. */
  .position.leader {
    color: var(--leader, var(--lane-color, var(--accent)));
  }

  /* One row as high as the panel leaves: the cards beside the last lap
     never make it higher. */
  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    gap: calc(20 * var(--u));
  }

  .main {
    position: relative;
    min-height: 0;
    overflow: hidden;
    padding: calc(32 * var(--u));
    justify-content: center;
    gap: calc(8 * var(--u));
  }

  /* Tall: the last lap above the cards, which take what it leaves and give
     it what they do not need. */
  .tall .body {
    display: flex;
    flex-direction: column;
  }

  .tall .main {
    flex: 1 0 auto;
  }

  /* In the room above the last lap. */
  .finish {
    position: absolute;
    inset: 0 0 auto;
    --finish-size: calc(52 * var(--u));
  }

  .main .driver-card-label {
    font-size: calc(20 * var(--u));
  }

  .last {
    font-size: calc(180 * var(--u));
    font-weight: 800;
    line-height: 1;
    letter-spacing: calc(-6 * var(--u));
  }

  .tall .last {
    font-size: calc(160 * var(--u));
  }

  /* Wide with many cards: in the half of the width left (see below). */
  .cards:not(.tall):has(.side > :global(:nth-child(5))) .last {
    font-size: calc(150 * var(--u));
  }

  .compare {
    display: flex;
    align-items: center;
    gap: calc(16 * var(--u));
    min-height: calc(60 * var(--u));
    margin-top: calc(8 * var(--u));
    font-size: calc(20 * var(--u));
  }

  .ghost {
    margin-top: calc(12 * var(--u));
    font-size: calc(18 * var(--u));
  }

  .laps {
    display: flex;
    gap: calc(10 * var(--u));
    margin-top: calc(28 * var(--u));
    min-height: calc(64 * var(--u));
  }

  .recent {
    flex: 1;
    min-width: 0;
    padding: calc(10 * var(--u)) calc(12 * var(--u));
    border-radius: calc(10 * var(--u));
    background: var(--bg);
    text-align: center;
  }

  .tall .recent {
    padding-inline: calc(4 * var(--u));
  }

  .number {
    font-size: calc(13 * var(--u));
    color: var(--muted);
  }

  .time {
    font-size: calc(22 * var(--u));
    font-weight: 700;
  }

  .mark-personal {
    color: var(--personal-best);
  }

  .mark-fastest {
    color: var(--fastest);
  }

  .mark-slow {
    color: var(--highlight);
  }

  .mark-off-pace {
    font-style: italic;
    opacity: 0.6;
  }

  /* The cards beside the last lap, drawn smaller as a whole when they do
     not fit its height (`fitCards` sets --fit), never cut off. */
  .side {
    --u: calc(var(--seat-u) * var(--fit, 1));
    --card-padding: calc(24 * var(--u));
    --card-radius: calc(20 * var(--u));
    --card-big: calc(44 * var(--u));
    --fuel-bar-height: calc(28 * var(--u));
    display: flex;
    flex-direction: column;
    gap: calc(20 * var(--u));
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  /* Tall: as high in every lane (`--fit-height`), so that the last laps
     line up. */
  .tall .side {
    flex: 0 1 var(--fit-height, auto);
  }

  /* Wide with many cards (five or more in a lane, so in all lanes): the
     last lap and the cards share the width. */
  .cards:not(.tall):has(.side > :global(:nth-child(5))) .body {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }

  /* Tall, or wide with many cards: the cards in two columns, the track
     power across both. */
  .tall .side,
  .cards:has(.side > :global(:nth-child(5))) .side {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-content: start;
  }

  .tall .status,
  .cards:has(.side > :global(:nth-child(5))) .status {
    grid-column: 1 / -1;
  }

  .status {
    flex-grow: 1;
    flex-direction: row;
    align-items: center;
    gap: calc(16 * var(--u));
  }

  .dot {
    flex-shrink: 0;
    width: calc(18 * var(--u));
    height: calc(18 * var(--u));
    border-radius: 50%;
    background: var(--fuel-empty);
  }

  .dot.on {
    background: var(--running-dot);
  }

  .status-text {
    font-size: calc(20 * var(--u));
    font-weight: 700;
  }

  .status .hint {
    font-size: calc(16 * var(--u));
    color: var(--muted);
  }
</style>
