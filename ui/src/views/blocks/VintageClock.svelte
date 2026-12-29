<script lang="ts">
  // The race clock of the analog vintage board, on a board of its own
  // beside the lane panels: a dial of the time or laps done, the time or
  // laps as numbers and the fastest lap. The block `vintage-clock`, the
  // second part of the vintage board; its panels are `vintage-board`
  // (VintageBoard.svelte). Sizes count in pixels of the 1600 × 900 draft
  // (`--v`, set by the view around it); what is on the board is drawn
  // smaller where it is too high for it (`fitAlone`).
  import { fitAlone } from '../../lib/fit';
  import { formatClock, formatLapTime } from '../../lib/format';
  import { laneLabel } from '../../lib/lanes';
  import type { ViewProps } from '../../lib/views/props';
  import { raceClock } from '../../lib/views/clock';
  import { runningClock } from '../../lib/views/runningClock.svelte';
  import { arcPath, dialPoint, ticksPath } from '../../lib/views/dial';
  import { fastestLap } from '../../lib/views/standings';
  import { clockFace } from '../../lib/views/vintage';

  let { snapshot, replay = null, t }: Pick<ViewProps, 'snapshot' | 'replay' | 't'> = $props();

  const running = runningClock(
    () => snapshot,
    () => replay,
  );
  const clock = $derived(raceClock(snapshot, running.elapsedMs));
  const dial = $derived(clockFace(snapshot, running.elapsedMs));
  const fastest = $derived(fastestLap(snapshot.standings));

  // The race clock: 280 × 280.
  const K = 140;
  const clockMinor = ticksPath(K, K, 116, 128, 0, 352.8, 49);
  const clockMajor = ticksPath(K, K, 108, 128, 0, 324, 9);
  const clockLabels = $derived(
    dial.labels.map((text, index) => {
      const [x, y] = dialPoint(K, K, 88, index * 36);
      return { text, x, y };
    }),
  );

  const clockValue = $derived(
    clock.laps !== null
      ? `${clock.laps.lap} / ${clock.laps.total}`
      : formatClock(clock.ms, clock.counts === 'remaining' ? 'up' : 'down'),
  );
  const clockCaption = $derived(
    clock.laps !== null
      ? t('view.lap')
      : clock.counts === 'remaining'
        ? t('view.remaining')
        : t('view.elapsed'),
  );
</script>

<aside class="board">
  <div class="parts" use:fitAlone>
    <div class="caption">{t('vintage.race_clock')}</div>
    <svg class="clock" viewBox="0 0 280 280" aria-hidden="true">
      <circle class="clock-face" cx={K} cy={K} r="134" />
      {#if dial.done && dial.angle > 0}
        <path class="done" d={arcPath(K, K, 112, 0, Math.min(dial.angle, 359.9))} />
      {/if}
      <path class="minor" d={clockMinor} />
      <path class="major" d={clockMajor} />
      {#each clockLabels as label, index (index)}
        <text class="clock-label" x={label.x} y={label.y}>{label.text}</text>
      {/each}
      <line
        class="needle"
        x1={K}
        y1={K}
        x2={K}
        y2={K - 112}
        transform="rotate({dial.angle} {K} {K})"
      />
      <circle class="pivot" cx={K} cy={K} r="9" />
    </svg>
    <div class="caption small-caption">{clockCaption}</div>
    <div class="clock-value mono">{clockValue}</div>
    {#if fastest}
      <div class="fastest">
        {t('view.fastest_lap')}<br />
        <span class="mono">
          {formatLapTime(fastest.ms)} · {laneLabel(snapshot.track.lanes, fastest.lane, t)}
        </span>
      </div>
    {/if}
  </div>
</aside>

<style>
  text {
    text-anchor: middle;
    dominant-baseline: central;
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

  .pivot {
    fill: var(--vintage-ink);
  }

  /* As high as the view's row, in which it stretches anyway, or as its
     field in a layout's grid. */
  .board {
    min-height: 100%;
    flex: none;
    width: calc(320 * var(--v));
    display: flex;
    flex-direction: column;
    border-radius: calc(16 * var(--v));
    background: var(--vintage-board);
    color: var(--vintage-board-fg);
  }

  /* `safe`: what is too high sticks out below alone, where `fitAlone`
     measures it. */
  .parts {
    --p: calc(var(--v) * var(--fit, 1));
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: safe center;
    gap: calc(16 * var(--p));
    padding: calc(10 * var(--v)) 0;
  }

  .caption {
    font-size: calc(20 * var(--p));
    letter-spacing: calc(3 * var(--p));
    text-transform: uppercase;
    color: var(--vintage-board-muted);
  }

  .small-caption {
    font-size: calc(16 * var(--p));
  }

  .clock {
    width: calc(280 * var(--p));
    height: calc(280 * var(--p));
  }

  .clock-face {
    fill: var(--vintage-panel);
    stroke: var(--vintage-brass);
    stroke-width: 8;
  }

  .done {
    fill: none;
    stroke: var(--vintage-done);
    stroke-width: 30;
  }

  .clock .needle {
    stroke-width: 5;
  }

  .clock-label {
    font-size: 20px;
    font-weight: 700;
    fill: var(--vintage-ink);
  }

  .clock-value {
    font-size: calc(52 * var(--p));
    font-weight: 800;
  }

  .fastest {
    padding: 0 calc(20 * var(--p));
    text-align: center;
    font-size: calc(16 * var(--p));
    line-height: 1.4;
    color: var(--vintage-board-muted);
  }

  .fastest span {
    font-size: calc(22 * var(--p));
    color: var(--vintage-board-fg);
  }
</style>
