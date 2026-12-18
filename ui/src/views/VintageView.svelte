<script lang="ts">
  // The analog vintage board: per lane a panel with the driver, place and
  // gap, a meter of the last lap against the driver's own average, a tank
  // meter and the laps on flip digits; beside them a race clock with the
  // time or laps done and the fastest lap. Sizes follow the 1600 × 900
  // draft; panels scale with their share of the screen, two columns of
  // them from five lanes on, three from nine (`panelColumns`).
  import CloudRain from '@lucide/svelte/icons/cloud-rain';
  import Sun from '@lucide/svelte/icons/sun';
  import TrackLogo from '../TrackLogo.svelte';
  import { formatClock, formatLapTime } from '../lib/format';
  import { laneLabel, laneNumber } from '../lib/lanes';
  import type { ViewProps } from '../lib/views/props';
  import { sessionTitle } from '../lib/session';
  import { raceClock } from '../lib/views/clock';
  import { lapTarget } from '../lib/views/cockpit';
  import { arcPath, dialPoint, ticksPath } from '../lib/views/dial';
  import { panelColumns } from '../lib/views/layout';
  import { lapDigits } from '../lib/views/sport';
  import { formatSpeed, lapSpeeds } from '../lib/views/speed';
  import { fastestLap, raceGapText, viewRows } from '../lib/views/standings';
  import DriverName from './DriverName.svelte';
  import FinishMark from './FinishMark.svelte';
  import LaneStartMark from './LaneStartMark.svelte';
  import { raceMark } from '../lib/knockout';
  import { laneStart } from '../lib/startLights';
  import { weatherBanner } from '../lib/tires';
  import { laneViewName } from '../lib/views/names';
  import {
    METER_END,
    clockFace,
    deltaLabels,
    deltaRange,
    deltaToAverage,
    meterAngle,
    tankAngle,
  } from '../lib/views/vintage';

  let { snapshot, lanes, speed, trackLogo = null, t }: ViewProps = $props();

  /** The weather, as the other designs' banner says it. */
  const weather = $derived(weatherBanner(snapshot.weather));

  const rows = $derived(viewRows(snapshot.standings, lanes, snapshot.kind));
  const row = (lane: number) => rows.find((entry) => entry.lane === lane);
  const target = $derived(
    lapTarget(snapshot.kind, snapshot.mode, snapshot.qualifying.length, snapshot.knockout),
  );
  const ranked = $derived(snapshot.state !== 'setup');
  const columns = $derived(panelColumns(lanes.length));
  const clock = $derived(raceClock(snapshot));
  const dial = $derived(clockFace(snapshot));
  const fastest = $derived(fastestLap(snapshot.standings));

  // A meter: 336 × 246, its needle turning about a point near the bottom.
  const MX = 168;
  const MY = 220;
  const meterMinor = ticksPath(MX, MY, 120, 134, -METER_END, METER_END, 20);
  const meterMajor = ticksPath(MX, MY, 112, 134, -METER_END, METER_END, 4);
  const labelAt = (index: number) => dialPoint(MX, MY, 160, -METER_END + index * 30);
  const TANK_LABELS = ['E', '¼', '½', '¾', 'F'];
  /** The band of laps as fast as the average. */
  const GOOD = 6;

  // The race clock: 280 × 280.
  const K = 140;
  const clockMinor = ticksPath(K, K, 116, 128, 0, 352.8, 49);
  const clockMajor = ticksPath(K, K, 108, 128, 0, 324, 9);
  const clockLabels = $derived(
    dial.labels.map((text, index) => {
      const [x, y] = dialPoint(K, K, 88, index * 36);
      return { text, x, y };
    }),
  );

  const clockValue = $derived(
    clock.laps !== null
      ? `${clock.laps.lap} / ${clock.laps.total}`
      : formatClock(clock.ms, clock.counts === 'remaining' ? 'up' : 'down'),
  );
  const clockCaption = $derived(
    clock.laps !== null
      ? t('view.lap')
      : clock.counts === 'remaining'
        ? t('view.remaining')
        : t('view.elapsed'),
  );
</script>

<div class="vintage">
  <div class="main">
    <div class="top">
      <div class="badge">
        <span class="brand">SlotPilot</span>
        <span class="session">
          {sessionTitle(snapshot, t)}
        </span>
        {#if snapshot.state !== 'running'}
          <span class="status">{t(`status.${snapshot.state}`)}</span>
        {/if}
      </div>
      {#if weather}
        <div class="weather" class:wet={weather.rain} role="status">
          {#if weather.rain}<CloudRain size="1.1em" />{:else}<Sun size="1.1em" />{/if}
          <span>{t(weather.key, weather.params)}</span>
        </div>
      {/if}
      <TrackLogo src={trackLogo} name={snapshot.track.name} height="calc(56 * var(--v))" />
    </div>

    <div class="panels" style:--columns={columns}>
      {#each lanes as lane (lane)}
        {@const entry = row(lane)}
        {@const start = laneStart(snapshot, lane)}
        {@const info = snapshot.track.lanes[lane]}
        {@const best = entry?.best_lap_ms ?? null}
        {@const range = deltaRange(best)}
        {@const standing = snapshot.standings.find((s) => s.lane === lane)}
        {@const delta = standing ? deltaToAverage(standing) : null}
        {@const fuel = entry?.fuel ?? null}
        {@const speeds = lapSpeeds(snapshot, lane, entry, speed)}
        <div class="slot">
          <section class="lane-panel" style:--lane-color={info?.color}>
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
            <div class="who">
              <div class="lane">{laneNumber(t, lane + 1)}</div>
              <div class="name"><DriverName name={laneViewName(snapshot, lane, t)} /></div>
              <div class="bar"></div>
              <div class="place">
                {#if ranked && entry}
                  {t('vintage.place')} <b>{entry.position}</b>
                  {#if raceGapText(snapshot.kind, entry, t)}· {raceGapText(
                      snapshot.kind,
                      entry,
                      t,
                    )}{/if}
                {/if}
              </div>
            </div>

            <svg
              class="meter"
              viewBox="0 0 336 246"
              role="img"
              aria-label={t('vintage.to_average')}
            >
              <text class="meter-title" x={MX} y="26">{t('vintage.to_average')}</text>
              <path class="good" d={arcPath(MX, MY, 140, -GOOD, GOOD)} />
              <path class="minor" d={meterMinor} />
              <path class="major" d={meterMajor} />
              {#each deltaLabels(range) as label, index (index)}
                {@const [x, y] = labelAt(index)}
                <text class="label" {x} {y}>{label}</text>
              {/each}
              <line
                class="needle"
                x1={MX}
                y1={MY}
                x2={MX}
                y2={MY - 128}
                transform="rotate({meterAngle(delta, range)} {MX} {MY})"
              />
              <circle class="pivot" cx={MX} cy={MY} r="12" />
            </svg>

            {#if fuel}
              <svg
                class="meter"
                class:refuelling={fuel.refuelling}
                viewBox="0 0 336 246"
                role="meter"
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow={fuel.percent}
                aria-label={t('sport.fuel')}
              >
                <text class="meter-title" x={MX} y="26">{t('sport.fuel')}</text>
                <path class="low" d={arcPath(MX, MY, 140, -METER_END, tankAngle(fuel.low_level))} />
                <path class="minor" d={meterMinor} />
                <path class="major" d={meterMajor} />
                {#each TANK_LABELS as label, index (index)}
                  {@const [x, y] = labelAt(index)}
                  <text class="label" {x} {y}>{label}</text>
                {/each}
                <line
                  class="needle"
                  x1={MX}
                  y1={MY}
                  x2={MX}
                  y2={MY - 128}
                  transform="rotate({tankAngle(fuel.percent)} {MX} {MY})"
                />
                <circle class="pivot" cx={MX} cy={MY} r="12" />
              </svg>
            {/if}

            <div class="laps">
              <div class="small">{t('vintage.laps')}</div>
              <div class="digits">
                {#each lapDigits(entry?.laps ?? 0, target) as digit, index (index)}
                  <span class="digit mono">{digit}</span>
                {/each}
              </div>
              <div class="best">
                {t('sport.best')} <span class="mono">{formatLapTime(best)}</span>
              </div>
              {#if speeds}
                <div class="best">
                  {t('vintage.speed')}
                  <span class="mono">{formatSpeed(speeds.last)}</span>
                  {t('view.kmh')}
                </div>
              {/if}
            </div>
          </section>
        </div>
      {/each}
    </div>
  </div>

  <aside class="board">
    <div class="caption">{t('vintage.race_clock')}</div>
    <svg class="clock" viewBox="0 0 280 280" aria-hidden="true">
      <circle class="clock-face" cx={K} cy={K} r="134" />
      {#if dial.done && dial.angle > 0}
        <path class="done" d={arcPath(K, K, 112, 0, Math.min(dial.angle, 359.9))} />
      {/if}
      <path class="minor" d={clockMinor} />
      <path class="major" d={clockMajor} />
      {#each clockLabels as label, index (index)}
        <text class="clock-label" x={label.x} y={label.y}>{label.text}</text>
      {/each}
      <line
        class="needle"
        x1={K}
        y1={K}
        x2={K}
        y2={K - 112}
        transform="rotate({dial.angle} {K} {K})"
      />
      <circle class="pivot" cx={K} cy={K} r="9" />
    </svg>
    <div class="caption small-caption">{clockCaption}</div>
    <div class="clock-value mono">{clockValue}</div>
    {#if fastest}
      <div class="fastest">
        {t('view.fastest_lap')}<br />
        <span class="mono">
          {formatLapTime(fastest.ms)} · {laneLabel(snapshot.track.lanes, fastest.lane, t)}
        </span>
      </div>
    {/if}
  </aside>
</div>

<style>
  .vintage {
    /* One pixel of the 1600 × 900 draft. */
    --v: min(100vw / 1600, 100vh / 900);
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    padding: calc(28 * var(--v)) calc(40 * var(--v));
    display: flex;
    gap: calc(24 * var(--v));
    font-family: var(--font-view);
    /* The board keeps its paper, also where a background image is chosen. */
    --page-bg: var(--vintage-bg);
    background: var(--page-bg);
    color: var(--vintage-ink);
    overflow: hidden;
  }

  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: calc(22 * var(--v));
  }

  .top {
    display: flex;
    align-items: center;
    gap: calc(22 * var(--v));
  }

  .badge {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: calc(18 * var(--v));
    padding: calc(12 * var(--v)) calc(24 * var(--v));
    border-radius: calc(10 * var(--v));
    background: var(--vintage-board);
    color: var(--vintage-board-fg);
    text-transform: uppercase;
    white-space: nowrap;
    overflow: hidden;
  }

  .brand {
    font-size: calc(30 * var(--v));
    font-weight: 800;
    letter-spacing: calc(2 * var(--v));
  }

  .session,
  .status {
    font-size: calc(20 * var(--v));
    letter-spacing: calc(1 * var(--v));
    color: var(--vintage-board-muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status {
    color: var(--vintage-board-fg);
  }

  .session {
    font-family: var(--font-headings);
  }

  /* The weather on a board of its own beside the badge, ringed in brass
     while it rains. */
  .weather {
    align-self: stretch;
    flex: none;
    display: flex;
    align-items: center;
    gap: calc(10 * var(--v));
    padding: 0 calc(20 * var(--v));
    border-radius: calc(10 * var(--v));
    background: var(--vintage-board);
    color: var(--vintage-board-fg);
    font-size: calc(20 * var(--v));
    letter-spacing: calc(1 * var(--v));
    text-transform: uppercase;
    white-space: nowrap;
  }

  .weather.wet {
    box-shadow: inset 0 0 0 calc(3 * var(--v)) var(--vintage-brass);
  }

  .panels {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-auto-rows: minmax(0, 1fr);
    gap: calc(22 * var(--v));
  }

  .slot {
    container-type: size;
    min-width: 0;
    min-height: 0;
  }

  .lane-panel {
    /* One pixel of a lane panel in the draft: 1176 × 363. */
    --u: min(100cqw / 1176, 100cqh / 363);
    position: relative;
    height: 100%;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: calc(18 * var(--u));
    padding: calc(18 * var(--u));
    border: calc(3 * var(--u)) solid var(--vintage-brass);
    border-radius: calc(16 * var(--u));
    background: var(--vintage-panel);
    overflow: hidden;
  }

  /* In the room above the meters. */
  .finish {
    position: absolute;
    inset: 0 0 auto;
    border-bottom: calc(3 * var(--u)) solid var(--vintage-brass);
    --finish-size: calc(32 * var(--u));
    --finish-bg: var(--vintage-board);
    --finish-fg: var(--vintage-board-fg);
  }

  .who {
    flex: none;
    width: calc(200 * var(--u));
    display: flex;
    flex-direction: column;
    gap: calc(8 * var(--u));
  }

  .lane {
    font-size: calc(18 * var(--u));
    letter-spacing: calc(2 * var(--u));
    text-transform: uppercase;
    color: var(--vintage-muted);
  }

  .name {
    font-size: calc(48 * var(--u));
    font-weight: 800;
    letter-spacing: calc(-1 * var(--u));
  }

  .bar {
    width: calc(120 * var(--u));
    height: calc(10 * var(--u));
    border-radius: calc(5 * var(--u));
    background: var(--lane-color);
  }

  .place {
    min-height: 1.3em;
    font-size: calc(22 * var(--u));
    color: var(--vintage-muted);
    white-space: nowrap;
  }

  .place b {
    color: var(--vintage-ink);
  }

  .meter {
    flex: none;
    width: calc(340 * var(--u));
    height: calc(250 * var(--u));
    box-sizing: border-box;
    border: calc(2 * var(--u)) solid var(--vintage-brass);
    border-radius: calc(12 * var(--u));
    background: var(--vintage-meter);
  }

  text {
    text-anchor: middle;
    dominant-baseline: central;
  }

  .meter-title {
    font-size: 15px;
    letter-spacing: 2px;
    text-transform: uppercase;
    fill: var(--vintage-muted);
  }

  .label {
    font-size: 18px;
    font-weight: 600;
    fill: var(--vintage-ink);
  }

  .good,
  .low {
    fill: none;
    stroke-width: 12;
  }

  .good {
    stroke: var(--vintage-good);
  }

  .low {
    stroke: var(--vintage-low);
  }

  .minor {
    stroke: var(--vintage-muted);
    stroke-width: 2;
  }

  .major {
    stroke: var(--vintage-ink);
    stroke-width: 4;
  }

  .needle {
    stroke: var(--vintage-needle);
    stroke-width: 4;
    stroke-linecap: round;
  }

  .refuelling .needle {
    stroke: var(--vintage-good);
  }

  .pivot {
    fill: var(--vintage-ink);
  }

  .laps {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: calc(10 * var(--u));
  }

  .small {
    font-size: calc(16 * var(--u));
    letter-spacing: calc(2 * var(--u));
    text-transform: uppercase;
    color: var(--vintage-muted);
  }

  .digits {
    display: flex;
    gap: calc(6 * var(--u));
  }

  .digit {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: calc(64 * var(--u));
    height: calc(92 * var(--u));
    border-radius: calc(6 * var(--u));
    background: var(--vintage-digit);
    color: var(--vintage-digit-fg);
    font-size: calc(62 * var(--u));
    font-weight: 800;
    /* The split of a flip card. */
    background-image: linear-gradient(
      transparent 49%,
      var(--vintage-split) 49%,
      var(--vintage-split) 51%,
      var(--vintage-split-light) 51%
    );
  }

  .best {
    font-size: calc(18 * var(--u));
    color: var(--vintage-muted);
    white-space: nowrap;
  }

  .best span {
    color: var(--vintage-ink);
  }

  .board {
    flex: none;
    width: calc(320 * var(--v));
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: calc(16 * var(--v));
    border-radius: calc(16 * var(--v));
    background: var(--vintage-board);
    color: var(--vintage-board-fg);
  }

  .caption {
    font-size: calc(20 * var(--v));
    letter-spacing: calc(3 * var(--v));
    text-transform: uppercase;
    color: var(--vintage-board-muted);
  }

  .small-caption {
    font-size: calc(16 * var(--v));
  }

  .clock {
    width: calc(280 * var(--v));
    height: calc(280 * var(--v));
  }

  .clock-face {
    fill: var(--vintage-panel);
    stroke: var(--vintage-brass);
    stroke-width: 8;
  }

  .done {
    fill: none;
    stroke: var(--vintage-done);
    stroke-width: 30;
  }

  .clock .needle {
    stroke-width: 5;
  }

  .clock-label {
    font-size: 20px;
    font-weight: 700;
    fill: var(--vintage-ink);
  }

  .clock-value {
    font-size: calc(52 * var(--v));
    font-weight: 800;
  }

  .fastest {
    padding: 0 calc(20 * var(--v));
    text-align: center;
    font-size: calc(16 * var(--v));
    line-height: 1.4;
    color: var(--vintage-board-muted);
  }

  .fastest span {
    font-size: calc(22 * var(--v));
    color: var(--vintage-board-fg);
  }
</style>
