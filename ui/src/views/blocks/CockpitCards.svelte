<script lang="ts">
  // The cards of the driver cockpit: a panel per chosen lane with only
  // that driver's values, meant for a screen in front of the driver's
  // seat, in a grid that fills the block's field. Sizes follow the
  // 1280 × 800 draft; each panel scales with its own size, so that several
  // lanes can share one screen. The block `cockpit-cards`, the driver
  // cockpit's one part.
  import { formatLapTime } from '../../lib/format';
  import { laneName } from '../../lib/lanes';
  import type { ViewProps } from '../../lib/views/props';
  import {
    cockpitGrid,
    lapDelta,
    lapTarget,
    recentLaps,
    trackState,
  } from '../../lib/views/cockpit';
  import { anyLastName, laneViewName, oneLine } from '../../lib/views/names';
  import { fastestLap, viewRows } from '../../lib/views/standings';
  import DriverCards from '../DriverCards.svelte';
  import DriverName from '../DriverName.svelte';
  import FinishMark from '../FinishMark.svelte';
  import LaneStartMark from '../LaneStartMark.svelte';
  import { raceMark } from '../../lib/knockout';
  import { laneStart } from '../../lib/startLights';
  import LapCompare from '../LapCompare.svelte';
  import GhostBar from '../GhostBar.svelte';
  import { FitGroup, fitCards } from '../../lib/fit';

  let {
    snapshot,
    lanes,
    speed,
    ghost = null,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 'speed' | 'ghost' | 't'> = $props();

  const hold = $derived(anyLastName(snapshot, lanes));
  const rows = $derived(viewRows(snapshot.standings, lanes, snapshot.kind));
  const standing = (lane: number) => snapshot.standings.find((entry) => entry.lane === lane);
  const fastest = $derived(fastestLap(snapshot.standings));
  const target = $derived(
    lapTarget(snapshot.kind, snapshot.mode, snapshot.qualifying.length, snapshot.knockout),
  );
  const grid = $derived(cockpitGrid(lanes.length));
  const ranked = $derived(snapshot.state !== 'setup');
  const track = $derived(trackState(snapshot));
  // The cards of all lanes at one size, so that they line up.
  const fitting = new FitGroup();
</script>

<div class="cards" style:--columns={grid.columns} style:--rows={grid.rows}>
  {#each lanes as lane (lane)}
    {@const entry = rows.find((row) => row.lane === lane)}
    {@const start = laneStart(snapshot, lane)}
    {@const own = standing(lane)}
    {@const info = snapshot.track.lanes[lane]}
    {@const delta = own ? lapDelta(own) : null}
    {@const laps = own ? recentLaps(own, fastest?.ms ?? null) : []}
    <div class="slot">
      <section class="seat" style:--lane-color={info?.color}>
        <header>
          <div class="lane">{laneName(snapshot.track.lanes, lane, t)}</div>
          <div class="name">
            <DriverName
              name={info?.driver ? laneViewName(snapshot, lane, t) : oneLine('')}
              {hold}
            />
          </div>
          <div class="caption">{t('view.lap')}</div>
          <div class="lap mono">
            {entry?.laps ?? 0}{#if target !== null}<span class="total">
                &nbsp;/ {target}
              </span>{/if}{#if entry?.metre_lap != null}<span class="total">
                &nbsp;+ {entry.metre_lap}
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
                  <div class="time mono mark-{recent.mark}">{formatLapTime(recent.ms)}</div>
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
