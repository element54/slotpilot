<script lang="ts" module>
  import type { DayValue } from './lib/statistics';

  /** One line of the chart. */
  export interface ChartSeries {
    id: string;
    label: string;
    values: DayValue[];
    /** A CSS colour (a theme variable). */
    color: string;
    /** A step line, held from each value to the next and to the end. */
    step?: boolean;
  }
</script>

<script lang="ts">
  // A chart of values over race days, for the statistics: lines through a
  // value per day with a dot each, and step lines (the best so far), with
  // the days along the bottom. Built as the analysis' lap time chart is,
  // logic in lib/statistics.ts.
  import ChartFrame from './ChartFrame.svelte';
  import { timeTicks } from './lib/analysis';
  import { formatDate } from './lib/format';
  import { dayRange, dayTicks, dayX, seriesPath, valueScale, valueY } from './lib/statistics';

  let {
    series,
    format,
    label,
    language,
  }: {
    series: ChartSeries[];
    /** How a value is written on the axis. */
    format: (value: number) => string;
    /** What the chart shows, for screen readers. */
    label: string;
    language: string;
  } = $props();

  // 1000 × 280 units, stretched to its box.
  const W = 1000;
  const H = 280;
  const days = $derived(dayRange(series.map((line) => line.values)));
  const scale = $derived(valueScale(series.map((line) => line.values)));
  const ticks = $derived(timeTicks(scale));
</script>

{#if days !== null}
  <ChartFrame
    values={ticks.map((tick) => ({ text: format(tick), at: valueY(tick, scale, H) / H }))}
    labels={dayTicks(days).map((day, index, all) => ({
      text: formatDate(day, language),
      at: dayX(day, days, W) / W,
      align: index === 0 ? 'start' : index === all.length - 1 ? 'end' : 'center',
    }))}
    keys={series}
  >
    <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" role="img" aria-label={label}>
      {#each series as line (line.id)}
        <g style:--line-color={line.color}>
          <path
            class="line"
            class:step={line.step}
            d={seriesPath(line.values, scale, days, W, H, line.step)}
          />
          {#if !line.step}
            {#each line.values as point (point.day)}
              {@const x = dayX(point.day, days, W)}
              {@const y = valueY(point.value, scale, H)}
              <line class="dot" x1={x} y1={y} x2={x} y2={y}>
                <title>{formatDate(point.day, language)}: {format(point.value)}</title>
              </line>
            {/each}
          {/if}
        </g>
      {/each}
    </svg>
    {#snippet mark(line)}
      <svg class="key" viewBox="0 0 24 6" aria-hidden="true" style:--line-color={line.color}>
        <line x1="0" y1="3" x2="24" y2="3" class:step={line.step} />
      </svg>
    {/snippet}
  </ChartFrame>
{/if}

<style>
  svg {
    width: 100%;
    height: 100%;
    overflow: visible;
  }

  .line {
    fill: none;
    stroke: var(--line-color);
    stroke-width: 3;
    stroke-linejoin: round;
    vector-effect: non-scaling-stroke;
  }

  .line.step {
    stroke-width: 2;
    stroke-dasharray: 6 4;
    opacity: 0.8;
  }

  /* A dot: a line of no length with round ends. */
  .dot {
    stroke: var(--line-color);
    stroke-width: 10;
    stroke-linecap: round;
    vector-effect: non-scaling-stroke;
  }

  svg.key {
    width: 24px;
    height: 6px;
  }

  .key line {
    stroke: var(--line-color);
    stroke-width: 4;
  }

  .key line.step {
    stroke-width: 2;
    stroke-dasharray: 6 4;
  }
</style>
