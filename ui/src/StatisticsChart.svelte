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
  <figure class="chart">
    <div class="plot">
      <div class="y-axis mono" aria-hidden="true">
        {#each ticks as tick (tick)}
          <span style:top="{(valueY(tick, scale, H) / H) * 100}%">{format(tick)}</span>
        {/each}
      </div>
      <div class="area">
        <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" role="img" aria-label={label}>
          {#each ticks as tick (tick)}
            <line
              class="grid"
              x1="0"
              x2={W}
              y1={valueY(tick, scale, H)}
              y2={valueY(tick, scale, H)}
            />
          {/each}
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
        <div class="x-axis mono" aria-hidden="true">
          {#each dayTicks(days) as day (day)}
            <span style:left="{(dayX(day, days, W) / W) * 100}%">{formatDate(day, language)}</span>
          {/each}
        </div>
      </div>
    </div>
    <figcaption class="legend">
      {#each series as line (line.id)}
        <span class="key" style:--line-color={line.color}>
          <svg viewBox="0 0 24 6" aria-hidden="true">
            <line x1="0" y1="3" x2="24" y2="3" class:step={line.step} />
          </svg>
          {line.label}
        </span>
      {/each}
    </figcaption>
  </figure>
{/if}

<style>
  .chart {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 16px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
  }

  .plot {
    display: flex;
    gap: 12px;
    height: clamp(200px, 35vh, 360px);
  }

  .y-axis {
    position: relative;
    width: 64px;
    margin-bottom: 26px;
    font-size: var(--text-xs);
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
    gap: 6px;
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

  .x-axis {
    position: relative;
    height: 20px;
    font-size: var(--text-xs);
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

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 20px;
    font-size: var(--text-md);
    font-weight: 600;
  }

  .key {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .key svg {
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
