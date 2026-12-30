<script lang="ts">
  // The columns of the cockpit in columns: the values of the cockpit, but
  // one column per chosen lane side by side, so that every driver reads
  // their own column on one shared screen, in a grid that fills the
  // block's field. Each column scales with its own size (drawn on a
  // 400 × 1000 grid). The block `cockpit-columns`, the first part of the
  // cockpit in columns; its bar of the track power is `track-power`
  // (TrackPower.svelte).
  import { formatLapTime } from '../../lib/format';
  import { isDriven, laneName } from '../../lib/lanes';
  import type { ViewProps } from '../../lib/views/props';
  import { lapDelta, lapTarget, recentLaps } from '../../lib/views/cockpit';
  import { laneColumns } from '../../lib/views/layout';
  import { anyLastName, laneViewName, oneLine } from '../../lib/views/names';
  import { fastestTime, viewRows } from '../../lib/views/standings';
  import { runMetreLapDigits } from '../../lib/metreLaps';
  import LapsCount from '../../LapsCount.svelte';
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
  const rows = $derived(
    viewRows(snapshot.standings, lanes, snapshot.kind, snapshot.qualifying?.plan),
  );
  const metreDigits = $derived(runMetreLapDigits(snapshot));
  const standing = (lane: number) => snapshot.standings.find((entry) => entry.lane === lane);
  const fastest = $derived(fastestTime(snapshot.standings, snapshot.qualifying?.plan));
  const target = $derived(
    lapTarget(snapshot.kind, snapshot.mode, snapshot.qualifying.length, snapshot.knockout),
  );
  const ranked = $derived(snapshot.state !== 'setup');
  // The cards of all lanes at one size, so that they line up.
  const fitting = new FitGroup();
</script>

<div class="columns" style:--columns={laneColumns(lanes.length)}>
  {#each lanes as lane (lane)}
    {@const entry = rows.find((row) => row.lane === lane)}
    {@const start = laneStart(snapshot, lane)}
    {@const own = standing(lane)}
    {@const info = snapshot.track.lanes[lane]}
    {@const delta = own ? lapDelta(own) : null}
    {@const laps = own ? recentLaps(own, fastest).reverse() : []}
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
              name={isDriven(info) ? laneViewName(snapshot, lane, t) : oneLine('')}
              {hold}
            />
          </div>
          <div class="lap-line">
            <span class="caption">{t('view.lap')}</span>
            <span class="lap mono">
              <LapsCount
                laps={entry?.laps ?? 0}
                metreLap={entry?.metre_lap}
                digits={metreDigits}
                {t}
              />{#if target !== null}<span class="total">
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
              <span
                class="time mono mark-{recent.mark}"
                title={recent.mark === 'off-pace' ? t('laps.off_pace') : undefined}
              >
                {formatLapTime(recent.ms)}
              </span>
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

        <div class="extras" use:fitCards={fitting}>
          <DriverCards {snapshot} {lane} {entry} {speed} {t} pair />
        </div>
      </section>
    </div>
  {/each}
</div>

<style>
  /* The room left in the view's column, or the block's field. */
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
    --column-u: min(100cqw / 400, 100cqh / 1000);
    --u: var(--column-u);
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
    --metre-lap-size: calc(32 * var(--u));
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

  /* The cards below the laps, drawn smaller as a whole when the column
     has no room for them beside the fewest laps (`fitCards` sets --fit),
     never cut off; as high in every lane (`--fit-height`), so that the
     laps line up. */
  .extras {
    --u: calc(var(--column-u) * var(--fit, 1));
    --card-padding: calc(18 * var(--u)) calc(22 * var(--u));
    --card-radius: calc(16 * var(--u));
    --card-big: calc(36 * var(--u));
    --fuel-bar-height: calc(22 * var(--u));
    flex: 0 1 var(--fit-height, auto);
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: calc(14 * var(--u));
    overflow: hidden;
  }

  /* A column much wider than its draft (few lanes on a wide screen): the
     cards in two columns, the car ahead and the speed across both. */
  @container (min-aspect-ratio: 11 / 20) {
    .extras {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      align-content: start;
    }

    .extras :global(.pair) {
      grid-column: 1 / -1;
    }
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

  .mark-off-pace {
    font-style: italic;
    opacity: 0.6;
  }
</style>
