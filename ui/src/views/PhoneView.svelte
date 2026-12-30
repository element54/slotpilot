<script lang="ts">
  // The phone view: one card per chosen lane with position, laps, last and
  // best lap and the tank, a notice when a tank runs low, and big buttons:
  // chaos for everyone, pause and resume for race control. Sizes follow the
  // 390 × 844 draft; more lanes than fit scroll. As the block `phone`
  // (`block`) it fills its field and scrolls there.
  import { tireWeather } from '../lib/tires';
  import { isRace, type ErrorCode } from '../lib/protocol';
  import RaceLogo from './RaceLogo.svelte';
  import ConsumptionLine from '../ConsumptionLine.svelte';
  import FuelBar from '../FuelBar.svelte';
  import TireBar from '../TireBar.svelte';
  import WeatherBanner from '../WeatherBanner.svelte';
  import { formatLapTime } from '../lib/format';
  import { isDriven, laneLabel, laneNumber } from '../lib/lanes';
  import { penaltyBadges } from '../lib/penalties';
  import { pitBadge } from '../lib/pits';
  import { changeBadge } from '../lib/teams';
  import type { ViewProps } from '../lib/views/props';
  import { gapLabel, sessionTitle } from '../lib/session';
  import { clockText, raceClock } from '../lib/views/clock';
  import { runningClock } from '../lib/views/runningClock.svelte';
  import { fuelWarningKey, fuelWarnings } from '../lib/views/phone';
  import { laneViewName } from '../lib/views/names';
  import { formatSpeed, lapSpeeds } from '../lib/views/speed';
  import { offMeanText, spreadText, viewRows } from '../lib/views/standings';
  import { runMetreLapDigits } from '../lib/metreLaps';
  import LapsCount from '../LapsCount.svelte';
  import DriverName from './DriverName.svelte';
  import FinishMark from './FinishMark.svelte';
  import LaneStartMark from './LaneStartMark.svelte';
  import { raceMark } from '../lib/knockout';
  import { laneStart } from '../lib/startLights';
  import GhostBar from './GhostBar.svelte';

  let {
    snapshot,
    replay = null,
    lanes,
    speed,
    ghost = null,
    trackLogo = null,
    showLogo = true,
    t,
    buttons,
    toggleHeld = null,
    error = null,
    onchaos,
    ontoggle,
    onchangelanes,
    block = false,
  }: ViewProps & {
    buttons: { chaos: boolean; toggle: 'pause' | 'resume' | null };
    /** Why pause or resume is held back now (a device missing, …). */
    toggleHeld?: string | null;
    /** Why the service refused the last command. */
    error?: ErrorCode | null;
    onchaos: () => void;
    ontoggle: () => void;
    /** Lets the driver choose other lanes; `null` if the link fixes them. */
    onchangelanes: (() => void) | null;
    /** Shown as a block of a layout: it fills its field, not the screen. */
    block?: boolean;
  } = $props();

  const rows = $derived(
    viewRows(snapshot.standings, lanes, snapshot.kind, snapshot.qualifying?.plan),
  );
  const metreDigits = $derived(runMetreLapDigits(snapshot));
  const running = runningClock(
    () => snapshot,
    () => replay,
  );
  const clock = $derived(raceClock(snapshot, running.elapsedMs));
  const ranked = $derived(snapshot.state !== 'setup');
  const warnings = $derived(fuelWarnings(rows));
</script>

<div class="phone" class:as-block={block}>
  <header>
    <div>
      <div class="session">
        {sessionTitle(snapshot, t)}
      </div>
      {#if showLogo}
        <RaceLogo track={trackLogo} name={snapshot.track.name} height="36px" />
      {/if}
    </div>
    <div class="clock mono">
      {clockText(clock)}
    </div>
  </header>

  {#if clock.progress !== null}
    <div class="progress"><div style:width="{clock.progress * 100}%"></div></div>
  {/if}

  {#if snapshot.state !== 'running'}
    <div class="state-badge" class:paused={snapshot.state === 'paused'}>
      {t(`status.${snapshot.state}`)}
    </div>
  {/if}
  <WeatherBanner weather={snapshot.weather} {t} />

  {#each rows as entry (entry.lane)}
    {@const info = snapshot.track.lanes[entry.lane]}
    {@const speeds = lapSpeeds(snapshot, entry.lane, entry, speed)}
    {@const start = laneStart(snapshot, entry.lane)}
    <section class="card" style:--lane-color={info?.color}>
      {#if raceMark(entry)}<div class="finish">
          <FinishMark mark={raceMark(entry) ?? undefined} {t} />
        </div>{:else if start}<div class="finish">
          <LaneStartMark {start} {t} />
        </div>{/if}
      <div class="top">
        <div class="position mono" class:leader={ranked && entry.position === 1}>
          {ranked ? `P${entry.position}` : entry.lane + 1}
        </div>
        <div class="who">
          <div class="name"><DriverName name={laneViewName(snapshot, entry.lane, t)} /></div>
          <div class="detail">
            {[
              // The name is the lane's own when nobody drives on it.
              isDriven(info) ? laneNumber(t, entry.lane + 1) : null,
              ranked && isRace(snapshot.kind)
                ? entry.consistency
                  ? `${t('view.spread')} ${spreadText(entry.consistency)}`
                  : entry.position === 1
                    ? t('view.leads')
                    : gapLabel(entry.gap, t) || '–'
                : null,
              entry.consistency && entry.consistency.last_off_mean_ms !== null
                ? t('view.last_off_mean', {
                    time: offMeanText(entry.consistency.last_off_mean_ms),
                  })
                : null,
              entry.penalty_ms > 0
                ? t('standing.penalty', { time: formatLapTime(entry.penalty_ms) })
                : null,
              ...penaltyBadges(entry, t),
              pitBadge(entry, t),
              changeBadge(entry, t),
            ]
              .filter(Boolean)
              .join(' · ')}
          </div>
        </div>
        <div class="lap">
          <div class="caption">{t('phone.lap')}</div>
          <div class="mono">
            <LapsCount laps={entry.laps} metreLap={entry.metre_lap} digits={metreDigits} {t} />
          </div>
        </div>
      </div>
      <div class="times">
        <div>
          <div class="caption">{t('column.last')}</div>
          <div
            class="mono"
            class:fastest={entry.newBest && entry.fastest}
            class:personal={entry.newBest && !entry.fastest}
          >
            {formatLapTime(entry.last_lap_ms)}
          </div>
          {#if speeds}
            <div class="speed">{formatSpeed(speeds.last)} {t('view.kmh')}</div>
          {/if}
        </div>
        <div>
          <div class="caption">{t('column.best')}</div>
          <div
            class="mono"
            class:fastest={entry.fastest}
            class:personal={!entry.fastest && entry.best_lap_ms !== null}
          >
            {formatLapTime(entry.best_lap_ms)}
          </div>
          {#if speeds}
            <div class="speed">{formatSpeed(speeds.best)} {t('view.kmh')}</div>
          {/if}
        </div>
      </div>
      {#if ghost}
        <div class="ghost"><GhostBar {snapshot} lane={entry.lane} {ghost} {t} /></div>
      {/if}
      {#if entry.fuel}
        <div class="tank"><FuelBar fuel={entry.fuel} {t} label /></div>
        {#if entry.fuel.consumption}
          <div class="tank-use">
            <ConsumptionLine consumption={entry.fuel.consumption} kind="fuel" {t} />
          </div>
        {/if}
      {/if}
      {#if entry.tires}
        <div class="tank">
          <TireBar
            tires={entry.tires}
            rules={snapshot.tires}
            weather={tireWeather(snapshot)}
            {t}
            label
          />
        </div>
        {#if entry.tires.consumption}
          <div class="tank-use">
            <ConsumptionLine consumption={entry.tires.consumption} kind="tires" {t} />
          </div>
        {/if}
      {/if}
    </section>
  {/each}

  {#each warnings as warning (warning.lane)}
    <p class="warning" role="alert">
      {t(fuelWarningKey(warning, snapshot.track.lanes[warning.lane]?.refuel ?? 'start_finish'), {
        name: laneLabel(snapshot.track.lanes, warning.lane, t),
      })}
    </p>
  {/each}

  {#if error}
    <p class="warning" role="alert">{t(`error.${error}`)}</p>
  {/if}
  {#if buttons.toggle && toggleHeld}
    <p class="warning" role="status">{toggleHeld}</p>
  {/if}

  <footer>
    {#if onchangelanes}
      <button class="change" onclick={onchangelanes}>{t('phone.change_lanes')}</button>
    {/if}
    {#if buttons.chaos || buttons.toggle}
      <div class="buttons" class:single={!(buttons.chaos && buttons.toggle)}>
        {#if buttons.toggle}
          <button class="toggle" onclick={ontoggle} disabled={toggleHeld !== null}>
            {t(`phone.${buttons.toggle}`)}
          </button>
        {/if}
        {#if buttons.chaos}
          <button class="chaos" onclick={onchaos}>{t('phone.chaos')}</button>
        {/if}
      </div>
    {/if}
  </footer>
</div>

<style>
  .phone {
    box-sizing: border-box;
    max-width: 560px;
    min-height: 100dvh;
    margin: 0 auto;
    /* Below, clear of race control's buttons over the view (ViewPage.svelte). */
    padding: 20px 16px calc(20px + var(--commands-height, 0px));
    display: flex;
    flex-direction: column;
    gap: 14px;
    font-family: var(--font-view);
    background: var(--page-bg);
    color: var(--fg);
  }

  /* As a block: its field, on the layout's background, scrolling when its
     lanes do not fit. */
  .phone.as-block {
    flex: 1;
    max-width: none;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    background: none;
  }

  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .session,
  .caption,
  .detail {
    color: var(--muted);
  }

  .session {
    font-family: var(--font-headings);
    font-size: 13px;
  }

  .clock {
    font-size: 28px;
    font-weight: 700;
  }

  .progress {
    height: 6px;
    border-radius: 3px;
    background: var(--fuel-track);
    overflow: hidden;
  }

  .progress div {
    height: 100%;
    border-radius: 3px;
    background: var(--accent);
  }

  .state-badge {
    align-self: flex-start;
    font-size: 14px;
  }

  .card {
    position: relative;
    overflow: hidden;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 12px;
    /* At the top with room for the finish mark. */
    padding: 36px 16px 16px;
    border-radius: 16px;
    background: var(--surface);
    box-shadow: inset 0 6px 0 var(--lane-color, var(--border));
  }

  .finish {
    position: absolute;
    /* Below the stripe in the lane's colour. */
    inset: 6px 0 auto;
    --finish-size: 20px;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 4px;
  }

  .position {
    font-size: 34px;
    font-weight: 800;
    color: var(--lane-color, var(--fg));
  }

  /* The leader, in the colour a theme may give position 1. */
  .position.leader {
    color: var(--leader, var(--lane-color, var(--fg)));
  }

  .who {
    flex-grow: 1;
    min-width: 0;
  }

  .name {
    font-size: 22px;
    font-weight: 800;
  }

  .detail {
    font-size: 13px;
  }

  .lap {
    text-align: right;
  }

  .caption {
    font-size: 12px;
  }

  .lap .caption {
    text-transform: uppercase;
  }

  .lap .mono {
    font-size: 30px;
    font-weight: 800;
  }

  .times {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .times > div {
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--bg);
  }

  .times .mono {
    font-size: 24px;
    font-weight: 700;
  }

  .speed {
    margin-top: 2px;
    font-family: var(--font-numbers);
    font-variant-numeric: tabular-nums;
    font-size: 14px;
    color: var(--muted);
  }

  .fastest {
    color: var(--fastest);
  }

  .personal {
    color: var(--personal-best);
  }

  .tank {
    font-size: 14px;
    --fuel-bar-height: 10px;
  }

  .ghost {
    font-size: 13px;
  }

  .tank-use {
    font-size: 13px;
  }

  .warning {
    margin: 0;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--paused-bg);
    color: var(--paused-fg);
    font-size: 14px;
    line-height: 1.35;
  }

  footer {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  /* In reach however many lanes there are to scroll through; it reaches
     down behind race control's buttons, so that no lane shows beside them. */
  .phone:not(.as-block) footer:has(button) {
    position: sticky;
    bottom: 0;
    z-index: 1;
    margin-bottom: calc(-20px - var(--commands-height, 0px));
    padding-bottom: calc(20px + var(--commands-height, 0px));
    background: var(--page-bg);
  }

  .change {
    align-self: center;
    font-size: 14px;
  }

  .buttons {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .buttons.single {
    grid-template-columns: 1fr;
  }

  .buttons button {
    height: 56px;
    border: 0;
    border-radius: 14px;
    font-weight: 700;
    font-size: 17px;
  }

  .toggle {
    background: var(--button-warning);
    color: var(--button-warning-fg);
  }

  .chaos {
    background: var(--button-danger);
    color: var(--button-danger-fg);
  }

  /* A phone on its side: over its whole width, a lane's times beside its
     driver and its tank beside its tires, so that a lane and the buttons
     fit without scrolling. */
  @media (max-height: 500px) and (min-width: 600px) {
    .phone:not(.as-block) {
      max-width: none;
      padding-top: 10px;
      padding-bottom: calc(10px + var(--commands-height, 0px));
      gap: 8px;
    }

    .phone:not(.as-block) .card {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      align-items: center;
      gap: 6px 16px;
      padding-block: 32px 10px;
    }

    .phone:not(.as-block) .top {
      margin-top: 0;
    }

    .phone:not(.as-block) .times > div {
      padding-block: 6px;
    }

    .phone:not(.as-block) .warning {
      padding-block: 8px;
    }

    .phone:not(.as-block) footer {
      flex-direction: row;
      align-items: center;
      gap: 12px;
    }

    .phone:not(.as-block) footer:has(button) {
      margin-bottom: calc(-10px - var(--commands-height, 0px));
      padding-bottom: calc(10px + var(--commands-height, 0px));
    }

    .phone:not(.as-block) .buttons {
      flex: 1;
    }

    .phone:not(.as-block) .buttons button {
      height: 48px;
    }
  }
</style>
