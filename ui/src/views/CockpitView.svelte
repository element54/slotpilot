<script lang="ts">
  // The driver cockpit: a panel per chosen lane with only that driver's
  // values, meant for a screen in front of the driver's seat. Sizes follow
  // the 1280 × 800 draft; each panel scales with its own size, so that
  // several lanes can share one screen.
  import { isRace } from '../lib/protocol';
  import { formatLapTime } from '../lib/format';
  import { fuelState } from '../lib/fuel';
  import { laneLabel, laneName } from '../lib/lanes';
  import { penaltyBadges } from '../lib/penalties';
  import { pitOpenHint } from '../lib/pits';
  import type { ViewProps } from '../lib/views/props';
  import { gapLabel } from '../lib/session';
  import {
    carAhead,
    cockpitGrid,
    formatDelta,
    fuelHint,
    lapDelta,
    lapTarget,
    recentLaps,
  } from '../lib/views/cockpit';
  import { formatSpeed, lapSpeeds } from '../lib/views/speed';
  import { fastestLap, viewRows } from '../lib/views/standings';
  import { countdown } from '../lib/teams';

  let { snapshot, lanes, speed, t }: ViewProps = $props();

  const laneNumber = (number: number) => t('lane.name', { number });
  const name = (lane: number) => laneLabel(snapshot.track.lanes, lane, laneNumber);
  const rows = $derived(viewRows(snapshot.standings, lanes, snapshot.kind));
  const standing = (lane: number) => snapshot.standings.find((entry) => entry.lane === lane);
  const fastest = $derived(fastestLap(snapshot.standings));
  const target = $derived(lapTarget(snapshot.kind, snapshot.mode, snapshot.qualifying.length));
  const grid = $derived(cockpitGrid(lanes.length));
  const ranked = $derived(snapshot.state !== 'setup');
  const race = $derived(isRace(snapshot.kind));
</script>

<div class="cockpit" style:--columns={grid.columns} style:--rows={grid.rows}>
  {#each lanes as lane (lane)}
    {@const entry = rows.find((row) => row.lane === lane)}
    {@const own = standing(lane)}
    {@const info = snapshot.track.lanes[lane]}
    {@const delta = own ? lapDelta(own) : null}
    {@const laps = own ? recentLaps(own, fastest?.ms ?? null) : []}
    {@const ahead = race && ranked ? carAhead(snapshot.standings, lane) : null}
    {@const speeds = lapSpeeds(snapshot, lane, entry, speed)}
    <div class="slot">
      <section class="seat" style:--lane-color={info?.color}>
        <header>
          <div class="lane">{laneName(snapshot.track.lanes, lane, laneNumber)}</div>
          <div class="name">{info?.driver ? name(lane) : ''}</div>
          <div class="caption">{t('view.lap')}</div>
          <div class="lap mono">
            {entry?.laps ?? 0}{#if target !== null}<span class="total">&nbsp;/ {target}</span>{/if}
          </div>
          {#if ranked && entry}
            <div class="position mono">P{entry.position}</div>
          {/if}
        </header>

        <div class="body">
          <div class="main">
            <div class="label">{t('view.last_lap')}</div>
            <div class="last mono">{formatLapTime(entry?.last_lap_ms ?? null)}</div>
            <div class="compare">
              {#if delta !== null && own?.previous_best_lap_ms != null}
                <div class="delta mono" class:faster={delta < 0} class:slower={delta > 0}>
                  {formatDelta(delta)}
                </div>
                <div class="hint">
                  {t(delta < 0 ? 'cockpit.new_best' : 'cockpit.delta_best', {
                    time: formatLapTime(own.previous_best_lap_ms),
                  })}
                </div>
              {/if}
            </div>
            <div class="laps">
              {#each laps as recent (recent.lap)}
                <div class="recent">
                  <div class="number">{t('cockpit.lap_short', { lap: recent.lap })}</div>
                  <div class="time mono mark-{recent.mark}">{formatLapTime(recent.ms)}</div>
                </div>
              {/each}
            </div>
          </div>

          <div class="side">
            {#if entry?.fuel}
              {@const level = fuelState(entry.fuel).level}
              {@const hint = fuelHint(entry.fuel, info?.refuel)}
              <div class="card tank fuel-{level}" class:refuelling={entry.fuel.refuelling}>
                <div class="tank-top">
                  <div class="tank-label">{t('cockpit.fuel')}</div>
                  <div class="percent mono">{entry.fuel.percent} %</div>
                </div>
                <div
                  class="bar"
                  role="meter"
                  aria-valuemin="0"
                  aria-valuemax="100"
                  aria-valuenow={entry.fuel.percent}
                  aria-label={t('cockpit.fuel')}
                >
                  <div class="level" style:width="{entry.fuel.percent}%"></div>
                </div>
                <div class="tank-hint">{t(hint.key, hint.params)}</div>
              </div>
            {/if}

            {#if entry && (entry.penalty_ms > 0 || penaltyBadges(entry, t).length > 0)}
              <div class="card penalties" class:urgent={entry.stop_and_go !== null}>
                <div class="label small">{t('cockpit.penalties')}</div>
                {#if entry.penalty_ms > 0}
                  <div class="big mono">+{formatLapTime(entry.penalty_ms)}</div>
                {/if}
                {#each penaltyBadges(entry, t) as badge (badge)}
                  <div class="hint">{badge}</div>
                {/each}
              </div>
            {/if}

            {#if entry?.next_change}
              <div class="card pits" class:urgent={entry.next_change.in_ms <= 60_000}>
                <div class="label small">{t('cockpit.next_change')}</div>
                <div class="big mono">{countdown(entry.next_change.in_ms)}</div>
                <div class="hint small">{entry.next_change.driver.name}</div>
              </div>
            {/if}

            {#if entry && (entry.pit_stops > 0 || entry.pit_stops_open !== null)}
              {@const open = pitOpenHint(entry, t)}
              <div class="card pits" class:urgent={(entry.pit_stops_open ?? 0) > 0}>
                <div class="label small">{t('pits.title')}</div>
                <div class="big mono">{entry.pit_stops}</div>
                {#if open}<div class="hint small">{open}</div>{/if}
              </div>
            {/if}

            <div class="card">
              {#if race}
                <div class="label small">{t('cockpit.ahead')}</div>
                {#if ahead}
                  <div class="big mono">{gapLabel(ahead.gap, t) || '–'}</div>
                  <div class="hint small">
                    {[name(ahead.lane), info?.driver ? laneNumber(ahead.lane + 1) : null]
                      .filter(Boolean)
                      .join(' · ')}
                  </div>
                {:else}
                  <div class="big">
                    {ranked && entry && entry.laps > 0 ? t('cockpit.leading') : '–'}
                  </div>
                {/if}
              {:else}
                <div class="label small">{t('cockpit.fastest_lap')}</div>
                {#if fastest}
                  <div class="big mono" class:own-fastest={fastest.lane === lane}>
                    {formatLapTime(fastest.ms)}
                  </div>
                  <div class="hint small">{name(fastest.lane)}</div>
                {:else}
                  <div class="big">{t('cockpit.no_time')}</div>
                {/if}
              {/if}
            </div>

            {#if speeds}
              <div class="card">
                <div class="label small">{t('view.speed_last')}</div>
                <div class="big mono">
                  {formatSpeed(speeds.last)}<span class="unit">&nbsp;{t('view.kmh')}</span>
                </div>
                {#if speeds.best}
                  <div class="hint small">
                    {t('view.speed_best', { speed: formatSpeed(speeds.best) })}
                  </div>
                {/if}
              </div>
            {/if}

            <div class="card status">
              <div
                class="dot"
                class:on={snapshot.track.power_relays
                  ? snapshot.track_power
                  : snapshot.state === 'running'}
              ></div>
              <div>
                <div class="status-text">
                  {snapshot.track.power_relays
                    ? t(snapshot.track_power ? 'power.on' : 'power.off')
                    : t(`status.${snapshot.state}`)}
                </div>
                {#if snapshot.track.power_relays}
                  <div class="hint small">{t(`status.${snapshot.state}`)}</div>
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
  .cockpit {
    box-sizing: border-box;
    width: 100vw;
    height: 100vh;
    padding: min(2vw, 2vh);
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-template-rows: repeat(var(--rows), minmax(0, 1fr));
    gap: min(2vw, 2vh);
    font-family: var(--font-view);
    background: var(--bg);
    color: var(--fg);
  }

  .slot {
    container-type: size;
    min-width: 0;
    min-height: 0;
  }

  .seat {
    /* One pixel of the 1280 × 800 draft, less its outer margin. */
    --u: min(100cqw / 1224, 100cqh / 744);
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: calc(20 * var(--u));
    overflow: hidden;
  }

  .mono {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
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
    font-size: calc(40 * var(--u));
    font-weight: 800;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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

  .total {
    font-size: calc(24 * var(--u));
  }

  .position {
    padding: calc(2 * var(--u)) calc(18 * var(--u));
    border-radius: calc(12 * var(--u));
    background: var(--on-lane);
    color: var(--lane-color, var(--accent));
  }

  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
    gap: calc(20 * var(--u));
  }

  .main,
  .card {
    background: var(--surface);
    border-radius: calc(20 * var(--u));
  }

  .main {
    padding: calc(32 * var(--u));
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: calc(8 * var(--u));
    min-width: 0;
  }

  .label {
    font-size: calc(20 * var(--u));
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
  }

  .label.small {
    font-size: calc(16 * var(--u));
  }

  .last {
    font-size: calc(180 * var(--u));
    font-weight: 800;
    line-height: 1;
    letter-spacing: calc(-6 * var(--u));
  }

  .compare {
    display: flex;
    align-items: center;
    gap: calc(16 * var(--u));
    min-height: calc(60 * var(--u));
    margin-top: calc(8 * var(--u));
  }

  .delta {
    font-size: calc(40 * var(--u));
    font-weight: 700;
    padding: calc(4 * var(--u)) calc(16 * var(--u));
    border-radius: calc(10 * var(--u));
    background: var(--bg);
  }

  .delta.slower {
    color: var(--slower);
    background: color-mix(in srgb, var(--slower) 18%, transparent);
  }

  .delta.faster {
    color: var(--personal-best);
    background: color-mix(in srgb, var(--personal-best) 18%, transparent);
  }

  .hint {
    font-size: calc(20 * var(--u));
    color: var(--muted);
  }

  .hint.small {
    font-size: calc(16 * var(--u));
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

  .mark-fastest,
  .own-fastest {
    color: var(--fastest);
  }

  .mark-slow {
    color: var(--highlight);
  }

  .side {
    display: flex;
    flex-direction: column;
    gap: calc(20 * var(--u));
    min-width: 0;
  }

  .penalties {
    border: calc(3 * var(--u)) solid var(--highlight);
  }

  .penalties.urgent {
    border-color: var(--slower);
  }

  .pits.urgent {
    border: calc(3 * var(--u)) solid var(--highlight);
  }

  .card {
    padding: calc(24 * var(--u));
    display: flex;
    flex-direction: column;
    gap: calc(6 * var(--u));
  }

  .big {
    font-size: calc(44 * var(--u));
    font-weight: 800;
  }

  .unit {
    font-size: 0.45em;
    font-weight: 600;
    color: var(--muted);
  }

  .tank {
    --fuel-color: var(--fuel-ok);
    gap: calc(12 * var(--u));
    border: calc(2 * var(--u)) solid transparent;
  }

  .tank.fuel-low {
    --fuel-color: var(--fuel-low);
  }

  .tank.fuel-empty {
    --fuel-color: var(--fuel-empty);
  }

  .tank.fuel-low,
  .tank.fuel-empty {
    border-color: var(--fuel-color);
    background: color-mix(in srgb, var(--fuel-color) 14%, var(--surface));
  }

  .tank-top {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }

  .tank-label {
    font-size: calc(20 * var(--u));
    font-weight: 700;
    text-transform: uppercase;
  }

  .percent {
    font-size: calc(44 * var(--u));
    font-weight: 800;
    color: var(--fuel-color);
  }

  .bar {
    height: calc(28 * var(--u));
    border-radius: calc(8 * var(--u));
    background: var(--fuel-track);
    overflow: hidden;
  }

  .level {
    height: 100%;
    background: var(--fuel-color);
    transition: width 0.3s;
  }

  .refuelling .level {
    animation: refuel 1s ease-in-out infinite alternate;
  }

  @keyframes refuel {
    to {
      opacity: 0.55;
    }
  }

  .tank-hint {
    font-size: calc(18 * var(--u));
    line-height: 1.35;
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

  @media (prefers-reduced-motion: reduce) {
    .refuelling .level {
      animation: none;
    }

    .level {
      transition: none;
    }
  }
</style>
