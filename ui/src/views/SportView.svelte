<script lang="ts">
  // The analog view with sports gauges: per lane a large dial whose needle
  // shows the last lap time (the personal best marked, good and slow laps
  // as coloured bands), a fuel gauge and the lap count on flip digits.
  // Sizes follow the 1600 × 900 draft; the cards scale with their own size,
  // so that 1 to 16 lanes fit: beside the dial in a wide card, in the corners
  // below it in one about as high as wide, in a row below it in a tall one.
  // All dials share one scale, so that their needles compare.
  import Logo from '../Logo.svelte';
  import TrackLogo from '../TrackLogo.svelte';
  import WeatherBanner from '../WeatherBanner.svelte';
  import { formatLapTime } from '../lib/format';
  import { laneName } from '../lib/lanes';
  import type { ViewProps } from '../lib/views/props';
  import { sessionTitle } from '../lib/session';
  import { clockText, raceClock } from '../lib/views/clock';
  import { lapTarget } from '../lib/views/cockpit';
  import { arcPath, dialPoint, ticksPath } from '../lib/views/dial';
  import { gridColumns } from '../lib/views/layout';
  import {
    DIAL_END,
    DIAL_START,
    fuelAngle,
    goodBand,
    lapAngle,
    lapDigits,
    lapScale,
    readoutSize,
    scaleLabels,
    slowBand,
    type Band,
  } from '../lib/views/sport';
  import { laneViewName } from '../lib/views/names';
  import { formatSpeed, lapSpeeds } from '../lib/views/speed';
  import { fastestLap, raceGapText, viewRows } from '../lib/views/standings';
  import DriverName from './DriverName.svelte';
  import FinishMark from './FinishMark.svelte';
  import LaneStartMark from './LaneStartMark.svelte';
  import { raceMark } from '../lib/knockout';
  import { laneStart } from '../lib/startLights';

  let { snapshot, lanes, speed, trackLogo = null, t }: ViewProps = $props();

  const rows = $derived(viewRows(snapshot.standings, lanes, snapshot.kind));
  const row = (lane: number) => rows.find((entry) => entry.lane === lane);
  const clock = $derived(raceClock(snapshot));
  const target = $derived(
    lapTarget(snapshot.kind, snapshot.mode, snapshot.qualifying.length, snapshot.knockout),
  );
  const columns = $derived(gridColumns(lanes.length));
  const ranked = $derived(snapshot.state !== 'setup');

  // The lap time dial: 460 × 460, centred.
  const C = 230;
  const scale = $derived(lapScale(fastestLap(snapshot.standings)?.ms ?? null));
  const labels = $derived(
    scaleLabels(scale).map((text, index) => {
      const angle = DIAL_START + ((DIAL_END - DIAL_START) * index) / scale.steps;
      const [x, y] = dialPoint(C, C, 150, angle);
      return { text, x, y };
    }),
  );
  const minorTicks = ticksPath(C, C, 196, 210, DIAL_START, DIAL_END, 30);
  const majorTicks = $derived(ticksPath(C, C, 186, 212, DIAL_START, DIAL_END, scale.steps));
  const bandPath = (band: Band | null) =>
    band === null
      ? ''
      : arcPath(C, C, 202, lapAngle(band.from_ms, scale), lapAngle(band.to_ms, scale));

  // The fuel gauge: 230 × 150, turning about a point near its bottom.
  const FX = 115;
  const FY = 125;
  const fuelArc = arcPath(FX, FY, 100, -90, 90);
  const fuelTicks = ticksPath(FX, FY, 84, 96, -90, 90, 4);
</script>

<div class="sport">
  <header class="view-head">
    <div class="title">
      <Logo height="calc(44 * var(--v))" />
      <TrackLogo src={trackLogo} name={snapshot.track.name} height="calc(44 * var(--v))" />
      <div class="session">
        {sessionTitle(snapshot, t)}
      </div>
    </div>
    <div class="title">
      <WeatherBanner weather={snapshot.weather} {t} />
      {#if snapshot.state !== 'running'}
        <div class="state-badge" class:paused={snapshot.state === 'paused'}>
          {t(`status.${snapshot.state}`)}
        </div>
      {/if}
      <div class="clock mono">
        {clockText(clock)}
      </div>
    </div>
  </header>

  <div class="cards" style:--columns={columns}>
    {#each lanes as lane (lane)}
      {@const entry = row(lane)}
      {@const info = snapshot.track.lanes[lane]}
      {@const best = entry?.best_lap_ms ?? null}
      {@const fuel = entry?.fuel ?? null}
      {@const last = formatLapTime(entry?.last_lap_ms ?? null)}
      {@const digits = lapDigits(entry?.laps ?? 0, target)}
      {@const speeds = lapSpeeds(snapshot, lane, entry, speed)}
      {@const start = laneStart(snapshot, lane)}
      <div class="slot">
        <section class="card" style:--lane-color={info.color}>
          {#if entry && raceMark(entry)}<div class="finish">
              <FinishMark mark={raceMark(entry) ?? undefined} {t} />
            </div>{:else if start}<div class="finish">
              <LaneStartMark {start} {t} />
            </div>{/if}
          <div class="top">
            <div class="who">
              <span class="swatch"></span>
              <span class="name"><DriverName name={laneViewName(snapshot, lane, t)} /></span>
              {#if info.driver}
                <span class="lane">{laneName(snapshot.track.lanes, lane, t)}</span>
              {/if}
            </div>
            {#if ranked && entry}
              <span class="position mono" class:leader={entry.position === 1}>
                P{entry.position}
              </span>
            {/if}
          </div>

          <div class="instruments">
            <svg class="dial" viewBox="0 0 460 460" role="img" aria-label={t('view.last_lap')}>
              <circle class="face" cx={C} cy={C} r="224" />
              <path class="good" d={bandPath(goodBand(best))} />
              <path class="bad" d={bandPath(slowBand(best, scale))} />
              <path class="minor" d={minorTicks} />
              <path class="major" d={majorTicks} />
              {#each labels as label (label.text)}
                <text class="scale mono" x={label.x} y={label.y}>{label.text}</text>
              {/each}
              <text class="caption" x={C} y="322">{t('sport.lap_time')}</text>
              <text class="readout mono" x={C} y="380" font-size={readoutSize(last)}>{last}</text>
              {#if speeds}
                <text class="speed mono" x={C} y="426">
                  {formatSpeed(speeds.last)}
                  {t('view.kmh')}
                </text>
              {/if}
              {#if best !== null}
                <line
                  class="best-mark"
                  x1={C}
                  y1={C - 178}
                  x2={C}
                  y2={C - 212}
                  style:transform="rotate({lapAngle(best, scale)}deg)"
                />
              {/if}
              <line
                class="needle"
                x1={C}
                y1={C}
                x2={C}
                y2={C - 190}
                style:transform="rotate({lapAngle(entry?.last_lap_ms ?? null, scale)}deg)"
              />
              <circle class="hub" cx={C} cy={C} r="22" />
            </svg>

            <div class="side">
              {#if fuel}
                <svg
                  class="tank"
                  class:refuelling={fuel.refuelling}
                  viewBox="0 -14 230 164"
                  role="meter"
                  aria-valuemin="0"
                  aria-valuemax="100"
                  aria-valuenow={fuel.percent}
                  aria-label={t('sport.fuel')}
                >
                  <text class="caption" x={FX} y="0">{t('sport.fuel')}</text>
                  <path class="track" d={fuelArc} />
                  <path class="reserve" d={arcPath(FX, FY, 100, -90, fuelAngle(fuel.low_level))} />
                  <path class="fuel-ticks" d={fuelTicks} />
                  <line
                    class="fuel-needle"
                    x1={FX}
                    y1={FY}
                    x2={FX}
                    y2={FY - 88}
                    style:transform="rotate({fuelAngle(fuel.percent)}deg)"
                  />
                  <circle class="hub" cx={FX} cy={FY} r="10" />
                  <text class="end empty" x="8" y="140">{t('sport.empty')}</text>
                  <text class="end" x="222" y="140">{t('sport.full')}</text>
                </svg>
              {/if}

              <div class="counter">
                <div class="small-label">
                  {t('sport.lap')}{#if target !== null}<span class="of mono">/{target}</span>{/if}
                </div>
                <div class="digits" style:--count={digits.length}>
                  {#each digits as digit, index (index)}
                    <span class="digit mono">{digit}</span>
                  {/each}
                  {#if target !== null}
                    <span class="target mono">/{target}</span>
                  {/if}
                </div>
              </div>

              <div class="foot">
                <span>
                  {t('sport.best')}
                  <b class="mono best">{formatLapTime(best)}</b>
                </span>
                <span>{entry ? raceGapText(snapshot.kind, entry, t) : ''}</span>
              </div>
            </div>
          </div>
        </section>
      </div>
    {/each}
  </div>
</div>

<style>
  .sport {
    /* One pixel of the 1600 × 900 draft. */
    --v: min(100vw / 1600, 100vh / 900);
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    padding: calc(28 * var(--v)) calc(40 * var(--v));
    display: flex;
    flex-direction: column;
    gap: calc(20 * var(--v));
    font-family: var(--font-view);
    background: var(--page-bg);
    color: var(--fg);
  }

  .cards {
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
  }

  .card {
    /* One pixel of a lane card in the draft: 748 wide, its content about
       580 high, and the room for the finish mark at the top. */
    --u: min(100cqw / 748, 100cqh / 604);
    position: relative;
    height: 100%;
    box-sizing: border-box;
    overflow: hidden;
    background: var(--surface);
    border-radius: calc(24 * var(--u));
    padding: calc(48 * var(--u)) calc(28 * var(--u)) calc(24 * var(--u));
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: calc(12 * var(--u));
  }

  .finish {
    position: absolute;
    inset: 0 0 auto;
    --finish-size: calc(30 * var(--u));
  }

  /* A wide card keeps the draft's proportions, centred. */
  .top,
  .instruments {
    width: 100%;
    max-width: calc(692 * var(--u));
    align-self: center;
  }

  .top {
    /* A name of two lines, whoever has one: the dials line up. */
    height: calc(64 * var(--u));
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: calc(14 * var(--u));
  }

  .who {
    display: flex;
    align-items: center;
    gap: calc(14 * var(--u));
    min-width: 0;
  }

  .swatch {
    flex: none;
    width: calc(18 * var(--u));
    height: calc(18 * var(--u));
    border-radius: 50%;
    background: var(--lane-color);
  }

  .name {
    font-size: calc(34 * var(--u));
    font-weight: 800;
    min-width: 0;
  }

  .lane {
    font-size: calc(18 * var(--u));
    color: var(--muted);
    white-space: nowrap;
  }

  .position {
    font-size: calc(48 * var(--u));
    font-weight: 800;
    line-height: 1;
    color: var(--lane-color);
  }

  /* The leader, in the colour a theme may give position 1. */
  .position.leader {
    color: var(--leader, var(--lane-color));
  }

  .instruments {
    display: flex;
    align-items: center;
    gap: calc(20 * var(--u));
  }

  .dial {
    flex: none;
    width: calc(436 * var(--u));
    height: calc(436 * var(--u));
  }

  .face {
    fill: var(--gauge-face);
    stroke: var(--gauge-ring);
    stroke-width: 6;
  }

  .good,
  .bad {
    fill: none;
    stroke-width: 14;
  }

  .good {
    stroke: var(--gauge-good);
  }

  .bad {
    stroke: var(--gauge-bad);
  }

  .minor {
    stroke: var(--faint);
    stroke-width: 2;
  }

  .major {
    stroke: var(--muted);
    stroke-width: 4;
  }

  text {
    text-anchor: middle;
    dominant-baseline: central;
  }

  .scale {
    font-size: 22px;
    font-weight: 600;
    fill: var(--muted);
  }

  .caption {
    font-size: 14px;
    letter-spacing: 1px;
    text-transform: uppercase;
    fill: var(--muted);
  }

  .readout {
    font-weight: 800;
    fill: var(--fg);
  }

  .speed {
    font-size: 20px;
    font-weight: 600;
    fill: var(--muted);
  }

  .needle,
  .best-mark,
  .fuel-needle {
    stroke-linecap: round;
    transform-origin: 230px 230px;
  }

  .needle {
    stroke: var(--lane-color);
    stroke-width: 8;
    transition: transform 0.6s cubic-bezier(0.3, 1.4, 0.6, 1);
  }

  .best-mark {
    stroke: var(--fastest);
    stroke-width: 8;
  }

  .hub {
    fill: var(--gauge-ring);
  }

  .side {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: calc(20 * var(--u));
  }

  .tank {
    align-self: center;
    width: calc(210 * var(--u));
    height: calc(150 * var(--u));
    overflow: visible;
  }

  .track,
  .reserve {
    fill: none;
    stroke-width: 16;
  }

  .track {
    stroke: var(--gauge-ring);
  }

  .reserve {
    stroke: var(--gauge-bad);
  }

  .fuel-ticks {
    stroke: var(--gauge-label);
    stroke-width: 3;
  }

  .fuel-needle {
    stroke: var(--fg);
    stroke-width: 5;
    transform-origin: 115px 125px;
    transition: transform 0.6s ease-out;
  }

  .refuelling .fuel-needle {
    stroke: var(--gauge-good);
  }

  .end {
    font-size: 18px;
    font-weight: 700;
    fill: var(--fg);
  }

  .end.empty {
    fill: var(--gauge-bad);
  }

  .counter {
    text-align: center;
  }

  .small-label {
    font-size: calc(14 * var(--u));
    letter-spacing: calc(1 * var(--u));
    text-transform: uppercase;
    color: var(--muted);
    margin-bottom: calc(8 * var(--u));
  }

  .digits {
    display: flex;
    justify-content: center;
    gap: calc(6 * var(--u));
  }

  .digit {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: calc(56 * var(--u));
    height: calc(76 * var(--u));
    border-radius: calc(6 * var(--u));
    background: var(--flip-bg);
    color: var(--flip-fg);
    font-size: calc(52 * var(--u));
    font-weight: 800;
    /* The darker lower half of a flip card. */
    box-shadow: inset 0 calc(-38 * var(--u)) 0 var(--flip-shade);
  }

  .target {
    align-self: flex-end;
    margin-left: calc(6 * var(--u));
    font-size: calc(24 * var(--u));
    color: var(--faint);
  }

  .foot {
    display: flex;
    justify-content: space-between;
    gap: calc(8 * var(--u));
    padding-top: calc(12 * var(--u));
    border-top: 1px solid var(--gauge-ring);
    font-size: calc(16 * var(--u));
    color: var(--muted);
    white-space: nowrap;
  }

  /* The target stands beside the digits, or by the label where they have
     no room for it. */
  .of {
    display: none;
    margin-left: 0.4em;
  }

  /* About as high as wide: the dial over nearly the whole card, the rest in
     the corners its round shape leaves free. */
  @container (max-aspect-ratio: 129/100) {
    .card {
      /* The draft: 560 × 580, and the finish mark. */
      --u: min(100cqw / 560, 100cqh / 612);
      padding: calc(48 * var(--u)) calc(20 * var(--u)) calc(16 * var(--u));
      gap: 0;
    }

    .top {
      max-width: calc(520 * var(--u));
    }

    .instruments {
      position: relative;
      max-width: calc(520 * var(--u));
      height: calc(484 * var(--u));
      align-items: flex-start;
      justify-content: center;
    }

    .side {
      position: absolute;
      inset: 0;
      pointer-events: none;
    }

    .tank {
      position: absolute;
      left: calc(-4 * var(--u));
      bottom: calc(34 * var(--u));
      width: calc(134 * var(--u));
      height: calc(96 * var(--u));
    }

    .counter {
      position: absolute;
      right: 0;
      bottom: calc(38 * var(--u));
    }

    .small-label {
      margin-bottom: calc(6 * var(--u));
    }

    .digits {
      gap: calc(4 * var(--u));
      --digit-width: min(46 * var(--u), 100 * var(--u) / var(--count));
    }

    .digit {
      width: calc(var(--digit-width));
      height: calc(var(--digit-width) * 1.36);
      font-size: calc(var(--digit-width) * 0.93);
      box-shadow: inset 0 calc(var(--digit-width) * -0.68) 0 var(--flip-shade);
    }

    .target {
      display: none;
    }

    .of {
      display: inline;
    }

    .foot {
      position: absolute;
      inset: auto 0 0;
      padding-top: calc(5 * var(--u));
    }
  }

  /* Higher than wide: in a row below the dial. */
  @container (max-aspect-ratio: 74/100) {
    .card {
      /* The draft: 516 × 760, and the finish mark. */
      --u: min(100cqw / 516, 100cqh / 792);
    }

    .top,
    .instruments {
      max-width: calc(476 * var(--u));
    }

    .instruments {
      height: auto;
      flex-direction: column;
      align-items: center;
      gap: calc(14 * var(--u));
    }

    .side {
      position: static;
      flex: none;
      width: 100%;
      flex-flow: row wrap;
      align-items: flex-end;
      justify-content: space-around;
      gap: calc(16 * var(--u)) calc(8 * var(--u));
    }

    .tank,
    .counter,
    .foot {
      position: static;
    }

    .tank {
      width: calc(190 * var(--u));
      height: calc(136 * var(--u));
    }

    .digits {
      --digit-width: min(64 * var(--u), 190 * var(--u) / var(--count));
    }

    .foot {
      flex: 1 0 100%;
      box-sizing: border-box;
      font-size: calc(20 * var(--u));
    }
  }

  /* As the mark on the dial. */
  .best {
    color: var(--fastest);
  }

  @media (prefers-reduced-motion: reduce) {
    .needle,
    .fuel-needle {
      transition: none;
    }
  }
</style>
