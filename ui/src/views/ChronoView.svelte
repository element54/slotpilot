<script lang="ts">
  // The analog chronograph: per lane a stopwatch. Its hand in the lane's
  // colour runs with the lap under way and rests on the last lap when none
  // is (at the finish), a grey hand stands at the last lap and the best lap
  // is marked on the rim; small dials count the laps and show the tank. All
  // watches turn at the same pace, so that they compare. Sizes follow the
  // 1600 × 900 draft; each watch fills its share of the screen, so that 1 to
  // 16 lanes fit.
  import { isRace } from '../lib/protocol';
  import { onMount } from 'svelte';
  import Logo from '../Logo.svelte';
  import TrackLogo from '../TrackLogo.svelte';
  import WeatherBanner from '../WeatherBanner.svelte';
  import { formatLapTime } from '../lib/format';
  import { laneName } from '../lib/lanes';
  import type { ViewProps } from '../lib/views/props';
  import { sessionTitle } from '../lib/session';
  import {
    DIAL_STEPS,
    RunningLaps,
    dialLabels,
    dialSeconds,
    formatRunning,
    lapHandAngle,
    secondsAngle,
  } from '../lib/views/chrono';
  import { lapTarget } from '../lib/views/cockpit';
  import { arcPath, dialPoint, ticksPath } from '../lib/views/dial';
  import { gridColumns } from '../lib/views/layout';
  import { anyLastName, laneViewName } from '../lib/views/names';
  import { formatSpeed, lapSpeeds } from '../lib/views/speed';
  import { fastestLap, viewRows } from '../lib/views/standings';
  import DriverName from './DriverName.svelte';
  import FinishMark from './FinishMark.svelte';
  import LaneStartMark from './LaneStartMark.svelte';
  import { raceMark } from '../lib/knockout';
  import { laneStart } from '../lib/startLights';

  let { snapshot, lanes, speed, trackLogo = null, t }: ViewProps = $props();

  const rows = $derived(viewRows(snapshot.standings, lanes, snapshot.kind));
  const row = (lane: number) => rows.find((entry) => entry.lane === lane);
  const target = $derived(
    lapTarget(snapshot.kind, snapshot.mode, snapshot.qualifying.length, snapshot.knockout),
  );
  const columns = $derived(gridColumns(lanes.length));
  const hold = $derived(anyLastName(snapshot, lanes));
  const ranked = $derived(isRace(snapshot.kind) && snapshot.state !== 'setup');

  // The lap under way, timed here from the snapshots.
  const running = new RunningLaps();
  let now = $state(performance.now());
  $effect(() => {
    running.observe(snapshot, performance.now());
    now = performance.now();
  });
  onMount(() => {
    const timer = setInterval(() => (now = performance.now()), 50);
    return () => clearInterval(timer);
  });

  // The watch: 640 × 640, centred; small dials left and right of its
  // centre.
  const C = 320;
  const LAPS_X = 205;
  const FUEL_X = 435;
  const turn = $derived(dialSeconds(fastestLap(snapshot.standings)?.ms ?? null));
  const labels = $derived(
    dialLabels(turn).map((text, index) => {
      const [x, y] = dialPoint(C, C, 226, (index * 360) / DIAL_STEPS);
      return { text, x, y };
    }),
  );
  const minorTicks = ticksPath(C, C, 276, 292, 0, 360, 100);
  const majorTicks = ticksPath(C, C, 256, 292, 0, 360, DIAL_STEPS);
  const lapTicks = ticksPath(LAPS_X, C, 48, 58, 0, 360, 8);
  const fuelTicks = ticksPath(FUEL_X, C, 48, 58, 0, 360, 4);
</script>

<div class="chrono">
  <header class="view-head">
    <div class="title">
      <Logo height="calc(36 * var(--v))" />
      <TrackLogo src={trackLogo} name={snapshot.track.name} height="calc(36 * var(--v))" />
      <div class="session">
        {sessionTitle(snapshot, t)}
      </div>
      {#if snapshot.state !== 'running'}
        <div class="state-badge" class:paused={snapshot.state === 'paused'}>
          {t(`status.${snapshot.state}`)}
        </div>
      {/if}
      <WeatherBanner weather={snapshot.weather} {t} />
    </div>
    <div class="legend">
      <span><span class="key best"></span>{t('chrono.best')}</span>
      <span><span class="key last"></span>{t('view.last_lap')}</span>
    </div>
  </header>

  <div class="watches" style:--columns={columns}>
    {#each lanes as lane (lane)}
      {@const entry = row(lane)}
      {@const start = laneStart(snapshot, lane)}
      {@const info = snapshot.track.lanes[lane]}
      {@const best = entry?.best_lap_ms ?? null}
      {@const last = entry?.last_lap_ms ?? null}
      {@const fuel = entry?.fuel ?? null}
      {@const reading = entry ? running.reading(entry, now) : { last: false, ms: null }}
      {@const caption = t(reading.last ? 'view.last_lap' : 'chrono.running_lap')}
      {@const speeds = lapSpeeds(snapshot, lane, entry, speed)}
      <section class="slot" style:--lane-color={info?.color}>
        <div class="who">
          {#if ranked && entry}<span class="position mono" class:leader={entry.position === 1}>
              P{entry.position}
            </span>{/if}
          <span class="name"><DriverName name={laneViewName(snapshot, lane, t)} {hold} /></span>
          <span class="details">
            {#if info?.driver}{laneName(snapshot.track.lanes, lane, t)} ·{/if}
            {t('chrono.last')} <b class="mono">{formatLapTime(last)}</b> ·
            {t('chrono.best_short')} <b class="mono best-time">{formatLapTime(best)}</b>
            {#if speeds}
              · <b class="mono">{formatSpeed(speeds.last)}</b> {t('view.kmh')}
            {/if}
          </span>
        </div>
        <svg
          class="watch"
          viewBox="0 0 640 640"
          role="img"
          aria-label={entry?.finished ? t('standing.finished') : caption}
        >
          <circle class="bezel" cx={C} cy={C} r="314" />
          <circle class="face" cx={C} cy={C} r="296" />
          <path class="minor" d={minorTicks} />
          <path class="major" d={majorTicks} />
          {#each labels as label (label.text)}
            <text class="scale mono" x={label.x} y={label.y}>{label.text}</text>
          {/each}
          {#if best !== null}
            <line
              class="best-mark"
              x1={C}
              y1={C - 284}
              x2={C}
              y2={C - 306}
              transform="rotate({secondsAngle(best, turn)} {C} {C})"
            />
          {/if}
          {#if last !== null}
            <line
              class="last-hand"
              x1={C}
              y1={C}
              x2={C}
              y2={C - 230}
              transform="rotate({secondsAngle(last, turn)} {C} {C})"
            />
          {/if}

          <circle class="small" cx={LAPS_X} cy={C} r="60" />
          <path class="small-ticks" d={lapTicks} />
          <line
            class="small-hand"
            x1={LAPS_X}
            y1={C}
            x2={LAPS_X}
            y2={C - 46}
            transform="rotate({lapHandAngle(entry?.laps ?? 0, target)} {LAPS_X} {C})"
          />
          <text class="small-label" x={LAPS_X} y={C + 16}>{t('chrono.lap')}</text>
          <text class="small-value mono" x={LAPS_X} y={C + 33}>{entry?.laps ?? 0}</text>

          {#if fuel}
            <circle class="small" cx={FUEL_X} cy={C} r="60" />
            <path class="reserve" d={arcPath(FUEL_X, C, 54, 0, fuel.low_level * 3.6)} />
            <path class="small-ticks" d={fuelTicks} />
            <line
              class="small-hand"
              class:refuelling={fuel.refuelling}
              x1={FUEL_X}
              y1={C}
              x2={FUEL_X}
              y2={C - 46}
              transform="rotate({fuel.percent * 3.6} {FUEL_X} {C})"
            />
            <text class="small-label" x={FUEL_X} y={C + 16}>{t('chrono.fuel')}</text>
            <text class="small-value mono" x={FUEL_X} y={C + 33}>{fuel.percent} %</text>
          {/if}

          <text class="caption" x={C} y="430">{caption}</text>
          <text class="readout mono" x={C} y="478">
            {reading.last ? formatLapTime(reading.ms) : formatRunning(reading.ms)}
          </text>

          <line
            class="hand"
            x1={C}
            y1={C + 50}
            x2={C}
            y2={C - 270}
            transform="rotate({secondsAngle(reading.ms, turn)} {C} {C})"
          />
          <circle class="hub" cx={C} cy={C} r="14" />
          <circle class="pin" cx={C} cy={C} r="5" />

          {#if entry && raceMark(entry)}
            <!-- Over the middle of the hands, whose tips stay in view. -->
            <foreignObject class="finish" x={C - 185} y="164" width="370" height="60">
              <FinishMark
                mark={raceMark(entry) ?? undefined}
                position={ranked ? entry.position : null}
                {t}
              />
            </foreignObject>
          {:else if start}
            <foreignObject class="finish" x={C - 185} y="164" width="370" height="60">
              <LaneStartMark {start} {t} />
            </foreignObject>
          {/if}
        </svg>
      </section>
    {/each}
  </div>
</div>

<style>
  .chrono {
    /* One pixel of the 1600 × 900 draft. */
    --v: min(100vw / 1600, 100vh / 900);
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    padding: calc(24 * var(--v)) calc(40 * var(--v));
    display: flex;
    flex-direction: column;
    gap: calc(16 * var(--v));
    font-family: var(--font-view);
    background: var(--page-bg);
    color: var(--fg);
    overflow: hidden;
  }

  /* The chronograph's head is smaller than the other views', the weather's
     pill too. */
  .chrono :global(.state-badge) {
    font-size: calc(16 * var(--v));
  }

  .legend {
    display: flex;
    gap: calc(24 * var(--v));
    font-size: calc(16 * var(--v));
    color: var(--muted);
    white-space: nowrap;
  }

  .legend > span {
    display: flex;
    align-items: center;
    gap: calc(8 * var(--v));
  }

  .key {
    width: calc(18 * var(--v));
    height: calc(6 * var(--v));
    border-radius: calc(3 * var(--v));
  }

  .key.best {
    background: var(--fastest);
  }

  .key.last {
    background: var(--faint);
  }

  .watches {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-auto-rows: minmax(0, 1fr);
    gap: calc(24 * var(--v));
  }

  .slot {
    container-type: size;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: calc(12 * var(--v));
  }

  .who {
    /* One pixel of a watch in the draft: 640 wide. */
    --u: min(100cqw / 700, 100cqh / 700);
    display: flex;
    align-items: baseline;
    justify-content: center;
    gap: calc(16 * var(--u));
    max-width: 100%;
    white-space: nowrap;
  }

  .position {
    font-size: calc(28 * var(--u));
    font-weight: 800;
    color: var(--muted);
  }

  /* The leader, in the colour a theme may give position 1. */
  .position.leader {
    color: var(--leader, var(--muted));
  }

  .name {
    font-size: calc(34 * var(--u));
    font-weight: 800;
    color: var(--lane-color);
    min-width: 0;
  }

  .details {
    font-size: calc(18 * var(--u));
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .details b {
    color: var(--fg);
  }

  .details .best-time {
    color: var(--fastest);
  }

  .watch {
    flex: 1;
    min-height: 0;
    width: 100%;
  }

  .bezel {
    fill: var(--gauge-ring);
    stroke: var(--lane-color);
    stroke-width: 8;
  }

  .face {
    fill: var(--gauge-face);
  }

  .minor {
    stroke: var(--faint);
    stroke-width: 2;
  }

  .major {
    stroke: var(--fg);
    stroke-width: 6;
  }

  text {
    text-anchor: middle;
    dominant-baseline: central;
  }

  .scale {
    font-size: 30px;
    font-weight: 800;
    fill: var(--gauge-label);
  }

  .best-mark {
    stroke: var(--fastest);
    stroke-width: 12;
    stroke-linecap: round;
  }

  .last-hand {
    stroke: var(--faint);
    stroke-width: 5;
    stroke-linecap: round;
  }

  .small {
    fill: color-mix(in srgb, var(--gauge-ring) 35%, var(--gauge-face));
    stroke: var(--gauge-ring);
    stroke-width: 2;
  }

  .small-ticks {
    stroke: var(--gauge-label);
    stroke-width: 2;
  }

  .reserve {
    fill: none;
    stroke: var(--gauge-bad);
    stroke-width: 8;
  }

  .small-hand {
    stroke: var(--fg);
    stroke-width: 4;
    stroke-linecap: round;
  }

  .small-hand.refuelling {
    stroke: var(--gauge-good);
  }

  .small-label {
    font-size: 11px;
    letter-spacing: 1px;
    text-transform: uppercase;
    fill: var(--gauge-label);
  }

  .small-value {
    font-size: 18px;
    font-weight: 800;
    fill: var(--gauge-label);
  }

  .caption {
    font-size: 13px;
    letter-spacing: 2px;
    text-transform: uppercase;
    fill: var(--muted);
  }

  .readout {
    font-size: 44px;
    font-weight: 800;
    fill: var(--fg);
  }

  .hand {
    stroke: var(--lane-color);
    stroke-width: 7;
    stroke-linecap: round;
  }

  .hub {
    fill: var(--lane-color);
  }

  .finish {
    --finish-size: 36px;
  }

  .pin {
    fill: var(--gauge-face);
  }
</style>
