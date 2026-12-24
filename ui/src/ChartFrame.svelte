<script lang="ts" module>
  /** A text on an axis, `at` a share of its length from the top or left. */
  export interface AxisText {
    text: string;
    at: number;
    /** Where the text lies on the axis along the bottom: centred below its
     * place, or beginning or ending there at an edge of the chart. */
    align?: 'start' | 'center' | 'end';
  }
</script>

<script lang="ts" generics="K extends { id: string; label: string }">
  // The frame of a chart of the statistics: the values up the side with a
  // line across at each, the texts along the bottom, and the legend below.
  // The chart draws itself between them, in a box it fills.
  import type { Snippet } from 'svelte';

  let {
    values,
    labels,
    keys,
    mark,
    width = $bindable(0),
    children,
  }: {
    values: readonly AxisText[];
    labels: readonly AxisText[];
    /** What the legend names. */
    keys: readonly K[];
    /** How the chart draws one of them, small. */
    mark: Snippet<[K]>;
    /** How wide the chart is, in CSS pixels. */
    width?: number;
    children: Snippet;
  } = $props();
</script>

<figure>
  <div class="plot">
    <div class="y-axis mono" aria-hidden="true">
      {#each values as value (value.at)}
        <span style:top="{value.at * 100}%">{value.text}</span>
      {/each}
    </div>
    <div class="area">
      <div class="box" bind:clientWidth={width}>
        {#each values as value (value.at)}
          <div class="grid" style:top="{value.at * 100}%"></div>
        {/each}
        <div class="chart">{@render children()}</div>
      </div>
      <div class="x-axis mono" aria-hidden="true">
        {#each labels as label (label.at)}
          <span class={label.align ?? 'center'} style:left="{label.at * 100}%">{label.text}</span>
        {/each}
      </div>
    </div>
  </div>
  <figcaption>
    {#each keys as key (key.id)}
      <span class="key">{@render mark(key)}{key.label}</span>
    {/each}
  </figcaption>
</figure>

<style>
  figure {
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

  .box {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  .grid {
    position: absolute;
    left: 0;
    right: 0;
    height: 1px;
    margin-top: -0.5px;
    background: var(--border);
  }

  .chart {
    position: absolute;
    inset: 0;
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
    white-space: nowrap;
  }

  .x-axis .center {
    transform: translateX(-50%);
  }

  .x-axis .end {
    transform: translateX(-100%);
  }

  figcaption {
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
</style>
