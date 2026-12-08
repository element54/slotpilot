<script lang="ts">
  // The phone view: one card per chosen lane with position, laps, last and
  // best lap and the tank, a notice when a tank runs low, and big buttons:
  // chaos for everyone, pause and resume for race control. Sizes follow the
  // 390 × 844 draft; more lanes than fit scroll.
  import Logo from '../Logo.svelte'
  import FuelBar from '../FuelBar.svelte'
  import { formatClock, formatLapTime, formatRaceClock } from '../lib/format'
  import type { MessageKey, Params } from '../lib/i18n'
  import { laneLabel } from '../lib/lanes'
  import { penaltyBadges } from '../lib/penalties'
  import { heatLabel } from '../lib/meeting'
  import type { Snapshot } from '../lib/protocol'
  import { gapLabel, sessionLabel } from '../lib/session'
  import { raceClock } from '../lib/views/clock'
  import { fuelWarningKey, fuelWarnings } from '../lib/views/phone'
  import { formatSpeed, lapSpeeds, type SpeedMode } from '../lib/views/speed'
  import { viewRows } from '../lib/views/standings'

  let {
    snapshot,
    lanes,
    speed,
    t,
    buttons,
    onchaos,
    ontoggle,
    onchangelanes,
  }: {
    snapshot: Snapshot
    /** The lanes to show, counted from 0. */
    lanes: number[]
    speed: SpeedMode
    t: (key: MessageKey, params?: Params) => string
    buttons: { chaos: boolean; toggle: 'pause' | 'resume' | null }
    onchaos: () => void
    ontoggle: () => void
    /** Lets the driver choose other lanes; `null` if the link fixes them. */
    onchangelanes: (() => void) | null
  } = $props()

  const laneNumber = (number: number) => t('lane.name', { number })
  const rows = $derived(viewRows(snapshot.standings, lanes, snapshot.kind))
  const clock = $derived(raceClock(snapshot))
  const ranked = $derived(snapshot.state !== 'setup')
  const warnings = $derived(fuelWarnings(rows))
</script>

<div class="phone">
  <header>
    <div>
      <div class="session">
        {[sessionLabel(snapshot, t), heatLabel(snapshot.meeting, snapshot.state, t)]
          .filter(Boolean)
          .join(' · ')}
      </div>
      <Logo height="36px" />
    </div>
    <div class="clock mono">
      {clock.counts === 'remaining' ? formatClock(clock.ms, 'up') : formatRaceClock(clock.ms)}
    </div>
  </header>

  {#if clock.progress !== null}
    <div class="progress"><div style:width="{clock.progress * 100}%"></div></div>
  {/if}

  {#if snapshot.state !== 'running'}
    <div class="status status-{snapshot.state}">{t(`status.${snapshot.state}`)}</div>
  {/if}

  {#each rows as entry (entry.lane)}
    {@const info = snapshot.track.lanes[entry.lane]}
    {@const speeds = lapSpeeds(snapshot, entry.lane, entry, speed)}
    <section class="card" style:--lane-color={info?.color}>
      <div class="top">
        <div class="position mono">{ranked ? `P${entry.position}` : entry.lane + 1}</div>
        <div class="who">
          <div class="name">{laneLabel(snapshot.track.lanes, entry.lane, laneNumber)}</div>
          <div class="detail">
            {[
              // The name is the lane's own when nobody drives on it.
              info?.driver ? laneNumber(entry.lane + 1) : null,
              entry.finished
                ? t('standing.finished')
                : ranked && snapshot.kind === 'race'
                  ? entry.position === 1
                    ? t('view.leads')
                    : gapLabel(entry.gap, t) || '–'
                  : null,
              entry.penalty_ms > 0
                ? t('standing.penalty', { time: formatLapTime(entry.penalty_ms) })
                : null,
              ...penaltyBadges(entry, t),
            ]
              .filter(Boolean)
              .join(' · ')}
          </div>
        </div>
        <div class="lap">
          <div class="caption">{t('phone.lap')}</div>
          <div class="mono">{entry.laps}</div>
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
      {#if entry.fuel}
        <div class="tank"><FuelBar fuel={entry.fuel} {t} label /></div>
      {/if}
    </section>
  {/each}

  {#each warnings as warning (warning.lane)}
    <p class="warning" role="alert">
      {t(fuelWarningKey(warning, snapshot.track.lanes[warning.lane]?.refuel ?? 'start_finish'), {
        name: laneLabel(snapshot.track.lanes, warning.lane, laneNumber),
      })}
    </p>
  {/each}

  <footer>
    {#if onchangelanes}
      <button class="change" onclick={onchangelanes}>{t('phone.change_lanes')}</button>
    {/if}
    {#if buttons.chaos || buttons.toggle}
      <div class="buttons" class:single={!(buttons.chaos && buttons.toggle)}>
        {#if buttons.toggle}
          <button class="toggle" onclick={ontoggle}>{t(`phone.${buttons.toggle}`)}</button>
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
    padding: 20px 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    font-family: var(--font-view);
    background: var(--bg);
    color: var(--fg);
  }

  .mono {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .session,
  .caption,
  .detail {
    color: var(--muted);
  }

  .session {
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

  .status {
    align-self: flex-start;
    padding: 4px 12px;
    border-radius: 999px;
    font-size: 14px;
    font-weight: 700;
    background: var(--surface);
    border: 1px solid var(--border);
  }

  .status-paused {
    background: var(--paused-bg);
    color: var(--paused-fg);
    border-color: transparent;
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    border-radius: 16px;
    background: var(--surface);
    box-shadow: inset 0 6px 0 var(--lane-color, var(--border));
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

  .who {
    flex-grow: 1;
    min-width: 0;
  }

  .name {
    font-size: 22px;
    font-weight: 800;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
    font-family: var(--font-mono);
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
</style>
