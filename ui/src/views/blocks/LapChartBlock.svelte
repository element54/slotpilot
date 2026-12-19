<script lang="ts">
  // The block `lap-chart`: the lap times of the lanes the display shows
  // over the laps, a line per lane in its colour, as the analysis of a
  // saved result draws them, with the time axis on the left and the laps
  // below if wished (lib/blocks/lapChart.ts). It keeps the laps it has seen
  // since it was mounted, from the laps each snapshot carries.
  import { untrack } from 'svelte';
  import type { FormValues } from '../../lib/form/described';
  import { timeY } from '../../lib/lapTimeChart';
  import {
    chartX,
    followLaps,
    lapChart,
    linePath,
    type LapHistory,
  } from '../../lib/blocks/lapChart';
  import { isOn } from '../../lib/blocks/settings';
  import type { ViewProps } from '../../lib/views/props';
  import BlockBox from './BlockBox.svelte';

  let {
    snapshot,
    lanes,
    options,
    t,
  }: Pick<ViewProps, 'snapshot' | 'lanes' | 't'> & { options: Readonly<FormValues> } = $props();

  let history = $state<LapHistory>({});
  $effect.pre(() => {
    const standings = snapshot.standings;
    history = followLaps(
      untrack(() => history),
      standings,
    );
  });

  // 1000 × 400 units, stretched to its box.
  const W = 1000;
  const H = 400;
  const chart = $derived(lapChart(history, lanes));
  const axes = $derived(isOn(options, 'axes'));
  const tickLabel = (value: number) => `${Number(value.toFixed(2))} s`;
</script>

<BlockBox>
  {#if chart}
    <div class="plot" role="img" aria-label={t('analysis.chart')}>
      {#if axes}
        <div class="y-axis mono" aria-hidden="true">
          {#each chart.ticks as tick (tick)}
            <span style:top="{(timeY(tick, chart.scale, H) / H) * 100}%">{tickLabel(tick)}</span>
          {/each}
        </div>
      {/if}
      <div class="area">
        <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" aria-hidden="true">
          {#each chart.ticks as tick (tick)}
            <line
              class="grid"
              x1="0"
              x2={W}
              y1={timeY(tick, chart.scale, H)}
              y2={timeY(tick, chart.scale, H)}
            />
          {/each}
          {#each chart.lines as line (line.lane)}
            <path
              class="line"
              style:--lane-color={snapshot.track.lanes[line.lane]?.color}
              d={linePath(chart, line, W, H)}
            />
          {/each}
        </svg>
        {#if axes}
          <div class="x-axis mono" aria-hidden="true">
            {#each chart.laps as lap (lap)}
              <span style:left="{(chartX(chart, lap, W) / W) * 100}%">
                {t('cockpit.lap_short', { lap })}
              </span>
            {/each}
          </div>
        {/if}
      </div>
    </div>
  {:else}
    <p class="block-note">{t('analysis.no_laps')}</p>
  {/if}
</BlockBox>

<style>
  .plot {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 0.6em;
    font-size: min(6cqh, 3.5cqw, calc(18 * var(--v)));
  }

  .y-axis {
    position: relative;
    width: 3.6em;
    /* As high as the chart above the lap labels. */
    margin-bottom: 1.8em;
    color: var(--muted);
  }

  .y-axis span {
    position: absolute;
    right: 0;
    transform: translateY(-50%);
    white-space: nowrap;
  }

  .area {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0.4em;
  }

  .area svg {
    flex: 1;
    width: 100%;
    min-height: 0;
    overflow: visible;
  }

  .grid {
    stroke: var(--border);
    stroke-width: 1;
    vector-effect: non-scaling-stroke;
  }

  .line {
    fill: none;
    stroke: var(--lane-color);
    stroke-width: calc(4 * var(--v));
    stroke-linejoin: round;
    vector-effect: non-scaling-stroke;
  }

  .x-axis {
    position: relative;
    height: 1.4em;
    color: var(--muted);
  }

  .x-axis span {
    position: absolute;
    top: 0;
    transform: translateX(-50%);
    white-space: nowrap;
  }

  .x-axis span:first-child {
    transform: none;
  }

  .x-axis span:last-child:not(:first-child) {
    transform: translateX(-100%);
  }
</style>
