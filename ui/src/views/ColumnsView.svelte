<script lang="ts">
  // The driver cockpit in columns: the values of the cockpit, but one
  // column per chosen lane side by side, so that every driver reads their
  // own column on one shared screen. Each column scales with its own size
  // (drawn on a 400 × 1000 grid); the track power and the state of the run
  // sit once in a bar across all columns.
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
  const ranked = $derived(snapshot.state !== 'setup');
  const race = $derived(isRace(snapshot.kind));
  const powered = $derived(
    snapshot.track.power_relays ? snapshot.track_power : snapshot.state === 'running',
  );
</script>

<div class="columns-view" style:--columns={lanes.length}>
  <div class="columns">
    {#each lanes as lane (lane)}
      {@const entry = rows.find((row) => row.lane === lane)}
      {@const own = standing(lane)}
      {@const info = snapshot.track.lanes[lane]}
      {@const delta = own ? lapDelta(own) : null}
      {@const laps = own ? recentLaps(own, fastest?.ms ?? null).reverse() : []}
      {@const ahead = race && ranked ? carAhead(snapshot.standings, lane) : null}
      {@const speeds = lapSpeeds(snapshot, lane, entry, speed)}
      <div class="slot">
        <section class="column" style:--lane-color={info?.color}>
          <header>
            <div class="head-top">
              <div class="lane">{laneName(snapshot.track.lanes, lane, laneNumber)}</div>
              {#if ranked && entry}
                <div class="position mono">P{entry.position}</div>
              {/if}
            </div>
            <div class="name">{info?.driver ? name(lane) : ''}</div>
            <div class="lap-line">
              <span class="caption">{t('view.lap')}</span>
              <span class="lap mono">
                {entry?.laps ?? 0}{#if target !== null}<span class="total">
                    &nbsp;/ {target}
                  </span>{/if}
              </span>
            </div>
          </header>

          <div class="card main">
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
          </div>

          <div class="card laps">
            {#each laps as recent (recent.lap)}
              <div class="recent">
                <span class="number">{t('cockpit.lap_short', { lap: recent.lap })}</span>
                <span class="time mono mark-{recent.mark}">{formatLapTime(recent.ms)}</span>
              </div>
            {/each}
          </div>

          {#if entry?.fuel}
            {@const level = fuelState(entry.fuel).level}
            {@const hint = fuelHint(entry.fuel, info?.refuel)}
            <div class="card tank fuel-{level}" class:refuelling={entry.fuel.refuelling}>
              <div class="tank-top">
                <div class="label">{t('cockpit.fuel')}</div>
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
              <div class="hint">{t(hint.key, hint.params)}</div>
            </div>
          {/if}

          {#if entry && (entry.penalty_ms > 0 || penaltyBadges(entry, t).length > 0)}
            <div class="card penalties" class:urgent={entry.stop_and_go !== null}>
              <div class="label">{t('cockpit.penalties')}</div>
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
              <div class="label">{t('cockpit.next_change')}</div>
              <div class="big mono">{countdown(entry.next_change.in_ms)}</div>
              <div class="hint">{entry.next_change.driver.name}</div>
            </div>
          {/if}

          {#if entry && (entry.pit_stops > 0 || entry.pit_stops_open !== null)}
            {@const open = pitOpenHint(entry, t)}
            <div class="card pits" class:urgent={(entry.pit_stops_open ?? 0) > 0}>
              <div class="label">{t('pits.title')}</div>
              <div class="big mono">{entry.pit_stops}</div>
              {#if open}<div class="hint">{open}</div>{/if}
            </div>
          {/if}

          <div class="pair">
            <div class="card">
              {#if race}
                <div class="label">{t('cockpit.ahead')}</div>
                {#if ahead}
                  <div class="big mono">{gapLabel(ahead.gap, t) || '–'}</div>
                  <div class="hint">{name(ahead.lane)}</div>
                {:else}
                  <div class="big">
                    {ranked && entry && entry.laps > 0 ? t('cockpit.leading') : '–'}
                  </div>
                {/if}
              {:else}
                <div class="label">{t('cockpit.fastest_lap')}</div>
                {#if fastest}
                  <div class="big mono" class:own-fastest={fastest.lane === lane}>
                    {formatLapTime(fastest.ms)}
                  </div>
                  <div class="hint">{name(fastest.lane)}</div>
                {:else}
                  <div class="big">{t('cockpit.no_time')}</div>
                {/if}
              {/if}
            </div>

            {#if speeds}
              <div class="card">
                <div class="label">{t('view.speed_last')}</div>
                <div class="big mono">
                  {formatSpeed(speeds.last)}<span class="unit">&nbsp;{t('view.kmh')}</span>
                </div>
                {#if speeds.best}
                  <div class="hint">
                    {t('view.speed_best', { speed: formatSpeed(speeds.best) })}
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        </section>
      </div>
    {/each}
  </div>

  <footer>
    <span class="dot" class:on={powered}></span>
    <span class="status-text">
      {snapshot.track.power_relays
        ? t(snapshot.track_power ? 'power.on' : 'power.off')
        : t(`status.${snapshot.state}`)}
    </span>
    {#if snapshot.track.power_relays}
      <span class="muted">{t(`status.${snapshot.state}`)}</span>
    {/if}
  </footer>
</div>

<style>
  .columns-view {
    box-sizing: border-box;
    width: 100vw;
    height: 100vh;
    padding: min(1.5vw, 2vh);
    display: flex;
    flex-direction: column;
    gap: min(1.5vw, 2vh);
    font-family: var(--font-view);
    background: var(--bg);
    color: var(--fg);
  }

  .columns {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    gap: min(1.5vw, 2vh);
  }

  .slot {
    container-type: size;
    min-width: 0;
    min-height: 0;
  }

  .column {
    /* One pixel of a 400 × 1000 column. */
    --u: min(100cqw / 400, 100cqh / 1000);
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: calc(14 * var(--u));
    overflow: hidden;
  }

  .mono {
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  header {
    display: flex;
    flex-direction: column;
    gap: calc(6 * var(--u));
    padding: calc(16 * var(--u)) calc(22 * var(--u));
    border-radius: calc(16 * var(--u));
    background: var(--lane-color, var(--accent));
    color: var(--on-lane);
  }

  .head-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: calc(12 * var(--u));
  }

  .lane {
    font-size: calc(20 * var(--u));
    font-weight: 800;
    text-transform: uppercase;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .position {
    font-size: calc(36 * var(--u));
    font-weight: 800;
    padding: 0 calc(14 * var(--u));
    border-radius: calc(10 * var(--u));
    background: var(--on-lane);
    color: var(--lane-color, var(--accent));
  }

  .name {
    min-height: 1.2em;
    font-size: calc(38 * var(--u));
    font-weight: 800;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .lap-line {
    display: flex;
    align-items: baseline;
    gap: calc(12 * var(--u));
  }

  .caption {
    font-size: calc(20 * var(--u));
    font-weight: 600;
  }

  .lap {
    font-size: calc(48 * var(--u));
    font-weight: 800;
  }

  .total {
    font-size: calc(24 * var(--u));
  }

  .card {
    background: var(--surface);
    border-radius: calc(16 * var(--u));
    padding: calc(18 * var(--u)) calc(22 * var(--u));
    display: flex;
    flex-direction: column;
    gap: calc(6 * var(--u));
    min-width: 0;
  }

  .label {
    font-size: calc(16 * var(--u));
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
  }

  .main {
    gap: calc(8 * var(--u));
  }

  .last {
    font-size: calc(80 * var(--u));
    font-weight: 800;
    line-height: 1;
    letter-spacing: calc(-3 * var(--u));
    white-space: nowrap;
  }

  .compare {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: calc(6 * var(--u)) calc(12 * var(--u));
    min-height: calc(44 * var(--u));
  }

  .delta {
    font-size: calc(30 * var(--u));
    font-weight: 700;
    padding: calc(2 * var(--u)) calc(12 * var(--u));
    border-radius: calc(8 * var(--u));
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
    font-size: calc(16 * var(--u));
    color: var(--muted);
    line-height: 1.35;
  }

  .laps {
    flex: 1;
    min-height: calc(120 * var(--u));
    overflow: hidden;
    gap: calc(4 * var(--u));
  }

  .recent {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    padding: calc(6 * var(--u)) calc(4 * var(--u));
    border-bottom: 1px solid var(--border);
  }

  .recent:last-child {
    border-bottom: none;
  }

  .number {
    font-size: calc(18 * var(--u));
    color: var(--muted);
  }

  .time {
    font-size: calc(30 * var(--u));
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

  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(0, 1fr));
    gap: calc(14 * var(--u));
  }

  /* As high with a hint below as without, so the columns line up. */
  .pair .card {
    min-height: calc(110 * var(--u));
  }

  .big {
    font-size: calc(36 * var(--u));
    font-weight: 800;
    white-space: nowrap;
  }

  .unit {
    font-size: 0.45em;
    font-weight: 600;
    color: var(--muted);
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

  .tank {
    --fuel-color: var(--fuel-ok);
    gap: calc(10 * var(--u));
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

  .percent {
    font-size: calc(36 * var(--u));
    font-weight: 800;
    color: var(--fuel-color);
  }

  .bar {
    height: calc(22 * var(--u));
    border-radius: calc(6 * var(--u));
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

  footer {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 18px;
    border-radius: 12px;
    background: var(--surface);
    font-size: clamp(14px, 1.6vh, 22px);
  }

  .dot {
    flex-shrink: 0;
    width: 0.8em;
    height: 0.8em;
    border-radius: 50%;
    background: var(--fuel-empty);
  }

  .dot.on {
    background: var(--running-dot);
  }

  .status-text {
    font-weight: 700;
  }

  .muted {
    color: var(--muted);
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
