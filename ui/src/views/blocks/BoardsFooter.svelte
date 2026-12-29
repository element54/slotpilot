<script lang="ts">
  // The foot of the lane boards: the track power on the left, beside it
  // the fastest lap and the newest race event, on the right what runs with
  // its state, and the race clock in yellow. A yellow line on top shows how
  // much of the run is done. The block `boards-footer`, the last part of
  // the lane boards (LaneBoards.svelte). Sizes count in pixels of the
  // 1600 × 900 draft (`--v`, set by the view around it).
  import { formatClock, formatLapTime } from '../../lib/format';
  import { knockoutStatus } from '../../lib/knockout';
  import { laneLabel } from '../../lib/lanes';
  import { sessionTitle } from '../../lib/session';
  import { clockText, raceClock } from '../../lib/views/clock';
  import { runningClock } from '../../lib/views/runningClock.svelte';
  import { trackState } from '../../lib/views/cockpit';
  import type { LogViewProps } from '../../lib/views/props';
  import { fastestLap } from '../../lib/views/standings';

  let {
    snapshot,
    replay = null,
    log,
    t,
  }: Pick<LogViewProps, 'snapshot' | 'replay' | 'log' | 't'> = $props();

  const running = runningClock(
    () => snapshot,
    () => replay,
  );
  const clock = $derived(raceClock(snapshot, running.elapsedMs));
  const power = $derived(trackState(snapshot));
  const fastest = $derived(fastestLap(snapshot.standings));
  const latest = $derived(log[0] ?? null);
  /** The state, and what the clock or the race counts. */
  const state = $derived(
    [
      t(`status.${snapshot.state}`),
      knockoutStatus(snapshot.knockout, t) ??
        (clock.laps
          ? t('view.leader_lap', { lap: clock.laps.lap, total: clock.laps.total })
          : t(clock.counts === 'remaining' ? 'view.remaining' : 'view.elapsed')),
    ].join(' · '),
  );
</script>

<footer class="boards-part">
  {#if clock.progress !== null}
    <div class="progress" style:width="{clock.progress * 100}%"></div>
  {/if}
  <div class="power">
    <span class="dot" class:on={power.powered}></span>
    <!-- Without power relays the state on the right says it all. -->
    {#if power.detail}<span class="power-text">{t(power.key)}</span>{/if}
  </div>
  <div class="news">
    <div>
      {t('view.fastest_lap')}:
      {#if fastest}
        <b>
          {laneLabel(snapshot.track.lanes, fastest.lane, t)} ·
          <span class="fastest">{formatLapTime(fastest.ms)} s</span>
        </b>
      {:else}–{/if}
    </div>
    <div>
      {#if latest}{formatClock(latest.at_ms, 'down')} {latest.text}{:else}{t('view.no_events')}{/if}
    </div>
  </div>
  <div class="run">
    <div class="kind">{sessionTitle(snapshot, t)}</div>
    <div class="state">{state}</div>
  </div>
  <div class="clock">{clockText(clock)}</div>
</footer>

<style>
  footer {
    position: relative;
    display: flex;
    align-items: center;
    gap: calc(23 * var(--v));
    box-sizing: border-box;
    height: calc(77 * var(--v));
    flex: none;
    padding-left: calc(23 * var(--v));
    background: var(--boards-bar);
    box-shadow: 0 calc(3 * var(--v)) calc(10 * var(--v)) var(--boards-shadow);
    color: var(--boards-caption);
    white-space: nowrap;
  }

  .progress {
    position: absolute;
    left: 0;
    top: 0;
    height: calc(6 * var(--v));
    background: var(--boards-yellow);
  }

  .power {
    flex: none;
    display: flex;
    align-items: center;
    gap: calc(8 * var(--v));
    padding: calc(5 * var(--v)) calc(12 * var(--v));
    background: var(--boards-field);
    color: var(--boards-ink);
    font-size: calc(19 * var(--v));
    font-weight: 700;
  }

  .dot {
    width: 0.65em;
    height: 0.65em;
    border-radius: 50%;
    background: var(--boards-low);
  }

  .dot.on {
    background: var(--running-dot);
  }

  .news {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: calc(2 * var(--v));
    font-size: calc(17.5 * var(--v));
    font-weight: 600;
  }

  .news > div,
  .kind,
  .state {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .news b {
    font-weight: 800;
  }

  .run {
    min-width: 0;
    text-align: right;
  }

  .kind {
    font-size: calc(26 * var(--v));
    font-weight: 800;
    line-height: 1.2;
  }

  .state {
    font-size: calc(16 * var(--v));
    font-weight: 600;
  }

  .clock {
    align-self: stretch;
    flex: none;
    display: flex;
    align-items: center;
    padding: 0 calc(23 * var(--v));
    /* Above the line of the progress, which ends behind it. */
    position: relative;
    background: var(--boards-dark);
    color: var(--boards-yellow);
    font-size: calc(53 * var(--v));
    font-weight: 900;
  }

  /* Upright there is no width for all of it in one line: the news go below
     the rest, side by side. */
  @media (max-aspect-ratio: 1 / 1) {
    footer {
      display: grid;
      grid-template: calc(77 * var(--v)) calc(38 * var(--v)) / auto minmax(0, 1fr) auto;
      row-gap: 0;
      height: auto;
    }

    .clock {
      grid-area: 1 / 3;
    }

    .news {
      grid-area: 2 / 1 / 3 / 4;
      grid-template-columns: auto minmax(0, 1fr);
      gap: calc(30 * var(--v));
      padding-right: calc(23 * var(--v));
    }
  }
</style>
