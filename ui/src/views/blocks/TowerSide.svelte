<script lang="ts">
  // The column beside the timing tower's board: the race clock, the fastest
  // lap and the race events, newest first, each in a box of its own. Sizes
  // follow the 1280 × 800 draft of the tower and scale with `--v`. The
  // block `tower-side`.
  import { formatClock, formatLapTime } from '../../lib/format';
  import { laneLabel, laneName } from '../../lib/lanes';
  import type { LogViewProps } from '../../lib/views/props';
  import { clockText, raceClock } from '../../lib/views/clock';
  import { runningClock } from '../../lib/views/runningClock.svelte';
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
  const fastest = $derived(fastestLap(snapshot.standings));
</script>

<aside>
  <div class="box">
    <div class="caption">
      {t(clock.counts === 'remaining' ? 'view.remaining' : 'view.elapsed')}
    </div>
    <div class="clock mono">
      {clockText(clock)}
    </div>
    {#if clock.progress !== null}
      <div class="progress"><div style:width="{clock.progress * 100}%"></div></div>
    {/if}
    {#if clock.laps}
      <div class="detail">
        {t('view.leader_lap', { lap: clock.laps.lap, total: clock.laps.total })}
      </div>
    {/if}
  </div>

  <div class="box">
    <div class="caption">{t('view.fastest_lap')}</div>
    <div class="fastest-time mono">{formatLapTime(fastest?.ms ?? null)}</div>
    {#if fastest}
      <div class="detail">
        {laneLabel(snapshot.track.lanes, fastest.lane, t)}
        {#if snapshot.track.lanes[fastest.lane]?.driver}
          · {laneName(snapshot.track.lanes, fastest.lane, t)}
        {/if}
      </div>
    {/if}
  </div>

  <div class="box events">
    <div class="caption">{t('view.events')}</div>
    {#each log as entry (entry.id)}
      <div class="event">
        <span class="mono muted">{formatClock(entry.at_ms, 'down')}</span>
        {entry.text}
      </div>
    {:else}
      <div class="event muted">{t('view.no_events')}</div>
    {/each}
  </div>
</aside>

<style>
  .muted {
    color: var(--muted);
  }

  /* As high as the tower's row, in which it stretches anyway, or as its
     field in a layout's grid. */
  aside {
    width: calc(300 * var(--v));
    min-height: 100%;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: calc(16 * var(--v));
  }

  .box {
    background: var(--surface);
    border-radius: calc(12 * var(--v));
    padding: calc(20 * var(--v));
    display: flex;
    flex-direction: column;
    gap: calc(6 * var(--v));
  }

  .caption {
    font-size: calc(13 * var(--v));
    color: var(--muted);
    font-weight: 600;
    text-transform: uppercase;
  }

  .clock {
    font-size: calc(56 * var(--v));
    font-weight: 700;
    line-height: 1.1;
  }

  .progress {
    height: calc(6 * var(--v));
    margin-top: calc(4 * var(--v));
    background: var(--bg);
    border-radius: calc(3 * var(--v));
    overflow: hidden;
  }

  .progress div {
    height: 100%;
    background: var(--accent);
    border-radius: calc(3 * var(--v));
  }

  .detail {
    font-size: calc(15 * var(--v));
    color: var(--muted);
  }

  .fastest-time {
    font-size: calc(32 * var(--v));
    font-weight: 700;
    color: var(--fastest);
  }

  .events {
    flex: 1;
    min-height: 0;
    overflow: hidden;
    gap: calc(12 * var(--v));
  }

  .event {
    font-size: calc(15 * var(--v));
    line-height: 1.4;
  }
</style>
