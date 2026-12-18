<script lang="ts">
  // The driver cockpit in columns: the values of the cockpit, but one
  // column per chosen lane side by side, so that every driver reads their
  // own column on one shared screen. Each column scales with its own size
  // (drawn on a 400 × 1000 grid); the track power and the state of the run
  // sit once in a bar across all columns.
  import { formatLapTime } from '../lib/format';
  import { laneName } from '../lib/lanes';
  import type { ViewProps } from '../lib/views/props';
  import { lapDelta, lapTarget, recentLaps, trackState } from '../lib/views/cockpit';
  import { laneColumns } from '../lib/views/layout';
  import { anyLastName, laneViewName, oneLine } from '../lib/views/names';
  import { fastestLap, viewRows } from '../lib/views/standings';
  import DriverCards from './DriverCards.svelte';
  import DriverName from './DriverName.svelte';
  import FinishMark from './FinishMark.svelte';
  import LaneStartMark from './LaneStartMark.svelte';
  import { raceMark } from '../lib/knockout';
  import { laneStart } from '../lib/startLights';
  import LapCompare from './LapCompare.svelte';
  import GhostBar from './GhostBar.svelte';

  let { snapshot, lanes, speed, ghost = null, t }: ViewProps = $props();

  const hold = $derived(anyLastName(snapshot, lanes));
  const rows = $derived(viewRows(snapshot.standings, lanes, snapshot.kind));
  const standing = (lane: number) => snapshot.standings.find((entry) => entry.lane === lane);
  const fastest = $derived(fastestLap(snapshot.standings));
  const target = $derived(
    lapTarget(snapshot.kind, snapshot.mode, snapshot.qualifying.length, snapshot.knockout),
  );
  const ranked = $derived(snapshot.state !== 'setup');
  const track = $derived(trackState(snapshot));
</script>

<div class="columns-view" style:--columns={laneColumns(lanes.length)}>
  <div class="columns">
    {#each lanes as lane (lane)}
      {@const entry = rows.find((row) => row.lane === lane)}
      {@const start = laneStart(snapshot, lane)}
      {@const own = standing(lane)}
      {@const info = snapshot.track.lanes[lane]}
      {@const delta = own ? lapDelta(own) : null}
      {@const laps = own ? recentLaps(own, fastest?.ms ?? null).reverse() : []}
      <div class="slot">
        <section class="column" style:--lane-color={info?.color}>
          <header>
            <div class="head-top">
              <div class="lane">{laneName(snapshot.track.lanes, lane, t)}</div>
              {#if ranked && entry}
                <div class="position mono" class:leader={entry.position === 1}>
                  P{entry.position}
                </div>
              {/if}
            </div>
            <div class="name">
              <DriverName
                name={info?.driver ? laneViewName(snapshot, lane, t) : oneLine('')}
                {hold}
              />
            </div>
            <div class="lap-line">
              <span class="caption">{t('view.lap')}</span>
              <span class="lap mono">
                {entry?.laps ?? 0}{#if target !== null}<span class="total">
                    &nbsp;/ {target}
                  </span>{/if}
              </span>
            </div>
          </header>

          <div class="driver-card main">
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
          </div>

          <div class="driver-card laps">
            {#each laps as recent (recent.lap)}
              <div class="recent">
                <span class="number">{t('cockpit.lap_short', { lap: recent.lap })}</span>
                <span class="time mono mark-{recent.mark}">{formatLapTime(recent.ms)}</span>
              </div>
            {/each}
          </div>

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

          <DriverCards {snapshot} {lane} {entry} {speed} {t} pair />
        </section>
      </div>
    {/each}
  </div>

  <footer>
    <span class="dot" class:on={track.powered}></span>
    <span class="status-text">{t(track.key)}</span>
    {#if track.detail}
      <span class="muted">{t(track.detail)}</span>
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
    background: var(--page-bg);
    color: var(--fg);
  }

  .columns {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-auto-rows: minmax(0, 1fr);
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
    --card-padding: calc(18 * var(--u)) calc(22 * var(--u));
    --card-radius: calc(16 * var(--u));
    --card-big: calc(36 * var(--u));
    --fuel-bar-height: calc(22 * var(--u));
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: calc(14 * var(--u));
    overflow: hidden;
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

  /* The leader, in the colour a theme may give position 1. */
  .position.leader {
    color: var(--leader, var(--lane-color, var(--accent)));
  }

  .name {
    font-size: calc(38 * var(--u));
    font-weight: 800;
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
    font-size: calc(16 * var(--u));
  }

  .ghost {
    margin-top: calc(4 * var(--u));
    font-size: calc(16 * var(--u));
  }

  .laps {
    flex: 1;
    min-height: calc(120 * var(--u));
    overflow: hidden;
    /* A lap without room wraps out of sight instead of showing in half. */
    flex-wrap: wrap;
    gap: calc(4 * var(--u)) calc(60 * var(--u));
  }

  /* Takes its room from the oldest laps above it, so nothing moves. */
  .finish {
    flex: none;
    border-radius: calc(16 * var(--u));
    overflow: hidden;
    --finish-size: calc(40 * var(--u));
  }

  .laps:has(+ .finish) {
    min-height: calc(90 * var(--u));
  }

  .recent {
    box-sizing: border-box;
    width: 100%;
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

  .mark-fastest {
    color: var(--fastest);
  }

  .mark-slow {
    color: var(--highlight);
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
</style>
