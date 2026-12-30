<script lang="ts">
  // The board of the analog vintage board: its badge with the session and
  // the state, the weather and the logo on top, and per lane a panel
  // with the driver, place and gap (while the run has rain, the type of
  // the tires on a small plate beside the lane), a meter of the last lap
  // against the driver's own average, a tank meter and the laps on flip
  // digits. The
  // block `vintage-board`, the first part of the vintage board; the race
  // clock beside it is `vintage-clock` (VintageClock.svelte). Sizes count
  // in pixels of the 1600 × 900 draft (`--v`, set by the view around it);
  // panels scale with their share of the screen, two columns of them from
  // five lanes on, three from nine (`panelColumns`); a panel much wider
  // than its draft spreads out to fill its width.
  import CloudRain from '@lucide/svelte/icons/cloud-rain';
  import Sun from '@lucide/svelte/icons/sun';
  import RaceLogo from '../RaceLogo.svelte';
  import { formatLapTime } from '../../lib/format';
  import { laneNumber } from '../../lib/lanes';
  import type { ViewProps } from '../../lib/views/props';
  import { sessionTitle } from '../../lib/session';
  import { lapTarget } from '../../lib/views/cockpit';
  import { arcPath, dialPoint, ticksPath } from '../../lib/views/dial';
  import { panelColumns } from '../../lib/views/layout';
  import { lapDigits } from '../../lib/views/sport';
  import { formatSpeed, lapSpeeds } from '../../lib/views/speed';
  import { raceGapText, viewRows } from '../../lib/views/standings';
  import DriverName from '../DriverName.svelte';
  import FinishMark from '../FinishMark.svelte';
  import LaneStartMark from '../LaneStartMark.svelte';
  import { raceMark } from '../../lib/knockout';
  import { laneStart } from '../../lib/startLights';
  import { tireWeather, typeShown, weatherBanner } from '../../lib/tires';
  import TireType from '../../TireType.svelte';
  import { laneViewName } from '../../lib/views/names';
  import {
    METER_END,
    deltaLabels,
    deltaRange,
    deltaToAverage,
    meterAngle,
    tankAngle,
  } from '../../lib/views/vintage';

  let {
    snapshot,
    lanes,
    speed,
    trackLogo = null,
    showLogo = true,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 'speed' | 'trackLogo' | 'showLogo' | 't'> = $props();

  /** The weather, as the other designs' banner says it. */
  const weather = $derived(weatherBanner(snapshot.weather));

  const rows = $derived(
    viewRows(snapshot.standings, lanes, snapshot.kind, snapshot.qualifying?.plan),
  );
  const row = (lane: number) => rows.find((entry) => entry.lane === lane);
  const target = $derived(
    lapTarget(snapshot.kind, snapshot.mode, snapshot.qualifying.length, snapshot.knockout),
  );
  const ranked = $derived(snapshot.state !== 'setup');
  const columns = $derived(panelColumns(lanes.length));

  // A meter: 336 × 246, its needle turning about a point near the bottom.
  const MX = 168;
  const MY = 220;
  const meterMinor = ticksPath(MX, MY, 120, 134, -METER_END, METER_END, 20);
  const meterMajor = ticksPath(MX, MY, 112, 134, -METER_END, METER_END, 4);
  const labelAt = (index: number) => dialPoint(MX, MY, 160, -METER_END + index * 30);
  const TANK_LABELS = ['E', '¼', '½', '¾', 'F'];
  /** The band of laps as fast as the average. */
  const GOOD = 6;
</script>

<div class="main">
  <div class="top">
    <div class="badge">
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
    {#if showLogo}
      <RaceLogo track={trackLogo} name={snapshot.track.name} height="calc(56 * var(--v))" />
    {/if}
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
      {@const tires = entry?.tires}
      {@const digits = lapDigits(entry?.laps ?? 0, target)}
      <div class="slot">
        <section
          class="lane-panel"
          style:--lane-color={info?.color}
          style:--meters={fuel ? 2 : 1}
          style:--digits={digits.length}
        >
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
            <div class="lane">
              <span>{laneNumber(t, lane + 1)}</span>
              {#if typeShown(tires, snapshot.weather)}
                <span class="tire"><TireType {tires} weather={tireWeather(snapshot)} {t} /></span>
              {/if}
            </div>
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

          <svg class="meter" viewBox="0 0 336 246" role="img" aria-label={t('vintage.to_average')}>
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
            <div class="counter">
              <div class="small">{t('vintage.laps')}</div>
              <div class="digits">
                {#each digits as digit, index (index)}
                  <span class="digit mono">{digit}</span>
                {/each}
              </div>
            </div>
            <div class="stats">
              <div class="best">
                {t('sport.best')} <span class="mono">{formatLapTime(best)}</span>
              </div>
              {#if speeds}
                <div class="best">
                  {t('vintage.speed')}
                  <span class="value">
                    <span class="mono">{formatSpeed(speeds.last)}</span>
                    {t('view.kmh')}
                  </span>
                </div>
              {/if}
            </div>
          </div>
        </section>
      </div>
    {/each}
  </div>
</div>

<style>
  /* The ink of the board, as it has it from the view's root, also where
     a copy draws it in a grid. */
  .main {
    color: var(--vintage-ink);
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
    --who: 200;
    /* What the driver and the meters leave of the panel's width for the
       laps: beside them are the padding, the border and the gaps. */
    --left: calc(100cqw - (60 + var(--who) + 358 * var(--meters)) * var(--u));
    /* A flip digit: as wide as in the draft, else as wide as the count has
       room, with a little of the gaps beside it. */
    --digit: min(
      64 * var(--u),
      (var(--left) + (18 - 6 * (var(--digits) - 1)) * var(--u)) / var(--digits)
    );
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
    width: calc(var(--who) * var(--u));
    display: flex;
    flex-direction: column;
    gap: calc(8 * var(--u));
  }

  .lane {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: calc(8 * var(--u));
    font-size: calc(18 * var(--u));
    letter-spacing: calc(2 * var(--u));
    text-transform: uppercase;
    color: var(--vintage-muted);
  }

  /* The type of the tires on a small plate of the board, ringed in brass. */
  .tire {
    flex: none;
    display: flex;
    padding: calc(6 * var(--u));
    border-radius: 50%;
    border: calc(2 * var(--u)) solid var(--vintage-brass);
    background: var(--vintage-board);
    font-size: calc(24 * var(--u));
    --tire-type: var(--vintage-board-fg);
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

  .laps,
  .counter,
  .stats {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: calc(10 * var(--u));
  }

  .laps {
    flex: 1;
    min-width: 0;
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
    width: var(--digit);
    height: min(92 * var(--u), var(--digit) * 1.4375);
    border-radius: calc(6 * var(--u));
    background: var(--vintage-digit);
    color: var(--vintage-digit-fg);
    font-size: min(62 * var(--u), var(--digit) * 0.96875);
    font-weight: 800;
    /* The split of a flip card. */
    background-image: linear-gradient(
      transparent 49%,
      var(--vintage-split) 49%,
      var(--vintage-split) 51%,
      var(--vintage-split-light) 51%
    );
  }

  /* Wraps before the value where the line has no room. */
  .best {
    max-width: calc(var(--left) + 30 * var(--u));
    font-size: calc(18 * var(--u));
    color: var(--vintage-muted);
    text-align: center;
  }

  .value {
    color: inherit;
    white-space: nowrap;
  }

  .best .mono {
    color: var(--vintage-ink);
  }

  /* A panel much wider than the draft, as with up to four lanes one under
     another: about the same scale (the height decides it), but the room
     to the right goes to a wider driver, larger flip digits and the times
     beside them rather than staying empty. */
  @container (min-aspect-ratio: 1660 / 363) {
    /* Room for a tank meter and three digits too. */
    .lane-panel {
      --u: min(100cqw / 1780, 100cqh / 363);
      --who: 320;
      /* The times stand beside the digits. */
      --digit: min(
        120 * var(--u),
        (var(--left) - (225 + 6 * (var(--digits) - 1)) * var(--u)) / var(--digits)
      );
    }

    .name {
      font-size: calc(56 * var(--u));
    }

    .place {
      font-size: calc(24 * var(--u));
    }

    .laps {
      flex-direction: row;
      justify-content: space-evenly;
    }

    .stats {
      align-items: flex-start;
      gap: calc(14 * var(--u));
    }

    .digit {
      height: min(176 * var(--u), var(--digit) * 1.46667);
      border-radius: calc(8 * var(--u));
      font-size: min(116 * var(--u), var(--digit) * 0.96667);
    }

    .best {
      font-size: calc(28 * var(--u));
      text-align: start;
    }
  }
</style>
