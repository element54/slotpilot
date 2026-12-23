<script lang="ts">
  // A small sketch of a race view for the view chooser's tiles, by the
  // view's id: a few shapes in the view's character (rows, cards, dials, a
  // tree, a button), drawn in the theme's colours, not a screenshot; a few
  // plain cards for a view of a plugin.
  // Decorative: the tile names the view.
  import type { ViewId } from '../lib/views/directory';
  import { builtinViewId, type BuiltinViewName } from '../lib/views/viewIds';

  let { view }: { view: ViewId } = $props();

  /** Whether the sketch is that of the built-in view `name`. */
  const is = (name: BuiltinViewName) => view === builtinViewId(name);

  /** Lane colours of the sketches, as tracks often have them. */
  const lanes = ['l1', 'l2', 'l3', 'l4'];

  /** A needle from (`x`, `y`) of `length` at `degrees` (0 up, clockwise). */
  function needle(x: number, y: number, length: number, degrees: number) {
    const radians = (degrees * Math.PI) / 180;
    return { x1: x, y1: y, x2: x + length * Math.sin(radians), y2: y - length * Math.cos(radians) };
  }

  /** The ticks of a dial around (`x`, `y`) from -120° to 120°. */
  function ticks(x: number, y: number, r: number, count = 9) {
    return Array.from({ length: count }, (_, index) => {
      const degrees = -120 + (240 * index) / (count - 1);
      const outer = needle(x, y, r, degrees);
      const inner = needle(x, y, r - 4, degrees);
      return { x1: inner.x2, y1: inner.y2, x2: outer.x2, y2: outer.y2 };
    });
  }
</script>

<svg class="preview" viewBox="0 0 160 90" aria-hidden="true" focusable="false">
  {#if is('vintage')}
    <rect class="vintage-bg" width="160" height="90" rx="6" />
  {:else}
    <rect class="screen" width="160" height="90" rx="6" />
  {/if}

  {#if is('tv')}
    <rect class="soft" x="8" y="7" width="54" height="7" rx="2" />
    <rect class="accent" x="126" y="7" width="26" height="7" rx="2" />
    {#each lanes as lane, index (lane)}
      {@const y = 20 + index * 17}
      <rect class="card" x="8" {y} width="144" height="14" rx="3" />
      <rect class={lane} x="8" {y} width="5" height="14" rx="2" />
      <rect class="soft" x="18" y={y + 4.5} width={46 - index * 6} height="5" rx="2" />
      <rect class="ink" x="98" y={y + 4} width="22" height="6" rx="2" />
      <rect class="soft" x="126" y={y + 4.5} width="20" height="5" rx="2" />
    {/each}
  {:else if is('tower')}
    <rect class="card" x="54" y="5" width="52" height="80" rx="4" />
    <rect class="accent" x="59" y="10" width="42" height="7" rx="2" />
    {#each [0, 1, 2, 3, 4, 5] as row (row)}
      {@const y = 22 + row * 10.5}
      <rect class={lanes[row % 4]} x="59" {y} width="4" height="7" rx="1" />
      <rect class="soft" x="66" y={y + 1.5} width={22 - (row % 3) * 4} height="4" rx="2" />
      <rect class="ink" x="92" y={y + 1} width="9" height="5" rx="1.5" />
    {/each}
  {:else if is('cockpit')}
    <rect class="card" x="8" y="6" width="144" height="78" rx="5" />
    <rect class="l1" x="8" y="6" width="144" height="5" rx="2" />
    <rect class="soft" x="18" y="18" width="40" height="6" rx="2" />
    <rect class="ink" x="18" y="29" width="78" height="20" rx="3" />
    <rect class="good" x="106" y="29" width="36" height="9" rx="2" />
    <rect class="soft" x="106" y="42" width="36" height="7" rx="2" />
    <rect class="track" x="18" y="62" width="124" height="8" rx="4" />
    <rect class="fuel" x="18" y="62" width="84" height="8" rx="4" />
  {:else if is('columns')}
    {#each [0, 1, 2] as column (column)}
      {@const x = 8 + column * 49}
      <rect class="card" {x} y="6" width="46" height="78" rx="4" />
      <rect class={lanes[column]} {x} y="6" width="46" height="5" rx="2" />
      <rect class="ink" x={x + 6} y="18" width="34" height="13" rx="2" />
      {#each [0, 1, 2, 3] as lap (lap)}
        <rect class="soft" x={x + 6} y={38 + lap * 8} width={34 - lap * 4} height="4" rx="2" />
      {/each}
      <rect class="fuel" x={x + 6} y="74" width={28 - column * 6} height="4" rx="2" />
    {/each}
  {:else if is('phone')}
    <rect class="card" x="60" y="3" width="40" height="84" rx="7" />
    <rect class="soft" x="74" y="7" width="12" height="2.5" rx="1.2" />
    <rect class="l2" x="65" y="14" width="30" height="4" rx="2" />
    <rect class="ink" x="66" y="24" width="28" height="16" rx="3" />
    <rect class="soft" x="66" y="45" width="20" height="4" rx="2" />
    <rect class="soft" x="66" y="53" width="26" height="4" rx="2" />
    <rect class="track" x="66" y="64" width="28" height="5" rx="2.5" />
    <rect class="fuel" x="66" y="64" width="18" height="5" rx="2.5" />
    <rect class="danger" x="66" y="74" width="28" height="7" rx="2" />
  {:else if is('sport')}
    {#each [42, 118] as x, index (x)}
      <circle class="face" cx={x} cy="46" r="30" />
      {#each ticks(x, 46, 27) as tick, tickIndex (tickIndex)}
        <line class="tick" {...tick} />
      {/each}
      <line class="needle" {...needle(x, 46, 22, index === 0 ? -35 : 50)} />
      <circle class="hub" cx={x} cy="46" r="2.5" />
      <rect class="track" x={x - 16} y="80" width="32" height="5" rx="2.5" />
      <rect class="fuel" x={x - 16} y="80" width={index === 0 ? 24 : 14} height="5" rx="2.5" />
    {/each}
  {:else if is('chrono')}
    {#each [45, 115] as x, index (x)}
      <rect class="crown" x={x - 4} y="8" width="8" height="6" rx="1.5" />
      <circle class="face" cx={x} cy="48" r="32" />
      {#each ticks(x, 48, 29, 12) as tick, tickIndex (tickIndex)}
        <line class="tick" {...tick} />
      {/each}
      <circle class="sub" cx={x} cy="62" r="8" />
      <line class="needle" {...needle(x, 48, 27, index === 0 ? 40 : -70)} />
      <circle class="hub" cx={x} cy="48" r="2.5" />
    {/each}
  {:else if is('vintage')}
    <rect class="vintage-panel" x="6" y="8" width="104" height="74" rx="4" />
    <path class="vintage-arc" d="M 18 54 A 24 24 0 0 1 66 54" />
    <line class="vintage-needle" {...needle(42, 54, 20, 18)} />
    <circle class="vintage-hub" cx="42" cy="54" r="2.5" />
    <rect class="vintage-digit" x="74" y="34" width="13" height="20" rx="2" />
    <rect class="vintage-digit" x="90" y="34" width="13" height="20" rx="2" />
    <rect class="vintage-board" x="116" y="8" width="38" height="74" rx="4" />
    <circle class="vintage-clock" cx="135" cy="40" r="13" />
    <line class="vintage-needle" {...needle(135, 40, 10, 0)} />
  {:else if is('boards')}
    <rect class="boards-ground" width="160" height="90" rx="6" />
    <path
      class="boards-flag"
      d="M20 0h20v22H20zM60 0h20v22H60zM100 0h20v22h-20zM0 22h20v23H0zM40 22h20v23H40zM80 22h20v23H80zM120 22h20v23h-20zM20 45h20v23H20zM60 45h20v23H60zM100 45h20v23h-20zM140 45h20v23h-20zM0 68h20v22H0zM40 68h20v22H40zM80 68h20v22H80zM120 68h20v22h-20z"
    />
    <rect class="boards-bar" x="6" y="5" width="148" height="9" />
    <rect class="boards-bar" x="6" y="76" width="148" height="9" />
    <rect class="boards-clock" x="124" y="76" width="30" height="9" />
    <rect class="boards-yellow" x="129" y="78.5" width="20" height="4" />
    {#each [0, 1, 2] as board (board)}
      {@const x = 6 + board * 51}
      <rect class="boards-bar" {x} y="18" width="46" height="54" />
      <rect class="boards-field" x={x + 4} y="21" width="38" height="7" />
      <rect class={lanes[board]} x={x + 4} y="21" width="3" height="7" />
      <rect class={lanes[board]} x={x + 39} y="21" width="3" height="7" />
      <rect class="boards-field" x={x + 4} y="30" width="38" height="16" />
      <rect class="boards-ink" x={x + 10} y="34" width="26" height="8" />
      {#each [48, 56, 64] as y (y)}
        <rect class="boards-field" x={x + 4} {y} width="38" height="6" />
      {/each}
      <rect class="boards-fuel" x={x + 4} y="56" width={30 - board * 8} height="6" />
    {/each}
  {:else if is('bracket')}
    {#each [10, 26, 52, 68] as y (y)}
      <rect class="card" x="8" {y} width="36" height="11" rx="2" />
    {/each}
    {#each [18, 60] as y (y)}
      <rect class="card" x="62" {y} width="36" height="11" rx="2" />
    {/each}
    <rect class="gold" x="116" y="39" width="36" height="11" rx="2" />
    <path class="line" d="M 44 15.5 H 53 V 31.5 H 44 M 53 23.5 H 62" />
    <path class="line" d="M 44 57.5 H 53 V 73.5 H 44 M 53 65.5 H 62" />
    <path class="line" d="M 98 23.5 H 107 V 65.5 H 98 M 107 44.5 H 116" />
  {:else if is('chaos')}
    <rect class="card" x="8" y="6" width="144" height="12" rx="3" />
    <rect class="soft" x="14" y="9.5" width="40" height="5" rx="2" />
    <rect class="good" x="122" y="9.5" width="24" height="5" rx="2" />
    <circle class="danger" cx="80" cy="54" r="28" />
    <circle class="danger-ring" cx="80" cy="54" r="32" />
  {:else}
    <!-- A view of a plugin, whose look only the plugin knows. -->
    <rect class="card" x="8" y="6" width="144" height="12" rx="3" />
    <rect class="card" x="8" y="24" width="68" height="60" rx="3" />
    <rect class="card" x="84" y="24" width="68" height="60" rx="3" />
    <rect class="soft" x="14" y="9.5" width="40" height="5" rx="2" />
  {/if}
</svg>

<style>
  .preview {
    display: block;
    width: 100%;
    height: auto;
  }

  .screen {
    fill: var(--bg);
  }

  .card {
    fill: var(--surface);
    stroke: var(--border);
    stroke-width: 1;
  }

  .ink {
    fill: var(--fg);
    opacity: 0.75;
  }

  .soft {
    fill: var(--muted);
    opacity: 0.5;
  }

  .accent {
    fill: var(--accent);
  }

  .good {
    fill: var(--personal-best);
  }

  .danger {
    fill: var(--button-danger);
  }

  .danger-ring {
    fill: none;
    stroke: var(--button-danger);
    stroke-width: 1.5;
    opacity: 0.4;
  }

  /* The sketch's gold and lane colours stand for whatever the view shows:
     fixed colours, allowed by the guard test of the views' colours
     (designValues.test.ts). */
  .gold {
    fill: #eab308;
  }

  .track {
    fill: var(--fuel-track);
  }

  .fuel {
    fill: var(--fuel-ok);
  }

  .line {
    fill: none;
    stroke: var(--muted);
    stroke-width: 1.5;
  }

  .face {
    fill: var(--gauge-face);
    stroke: var(--gauge-ring);
    stroke-width: 2;
  }

  .sub {
    fill: none;
    stroke: var(--gauge-ring);
    stroke-width: 1;
  }

  .crown {
    fill: var(--gauge-ring);
  }

  .tick {
    stroke: var(--gauge-label);
    stroke-width: 1.5;
  }

  .needle {
    stroke: var(--gauge-bad);
    stroke-width: 2;
    stroke-linecap: round;
  }

  .hub {
    fill: var(--gauge-label);
  }

  .vintage-bg {
    fill: var(--vintage-bg);
  }

  .vintage-panel {
    fill: var(--vintage-panel);
    stroke: var(--vintage-brass);
    stroke-width: 1.5;
  }

  .vintage-arc {
    fill: none;
    stroke: var(--vintage-ink);
    stroke-width: 2;
    stroke-dasharray: 2 3;
  }

  .vintage-needle {
    stroke: var(--vintage-needle);
    stroke-width: 2;
    stroke-linecap: round;
  }

  .vintage-hub {
    fill: var(--vintage-ink);
  }

  .vintage-digit {
    fill: var(--vintage-digit);
  }

  .vintage-board {
    fill: var(--vintage-board);
  }

  .vintage-clock {
    fill: var(--vintage-meter);
    stroke: var(--vintage-brass);
    stroke-width: 2.5;
  }

  .boards-ground {
    fill: var(--boards-field);
  }

  .boards-flag,
  .boards-clock {
    fill: var(--boards-dark);
  }

  .boards-bar {
    fill: var(--boards-panel);
  }

  .boards-field {
    fill: var(--boards-field);
  }

  .boards-ink {
    fill: var(--boards-ink);
  }

  .boards-yellow {
    fill: var(--boards-yellow);
  }

  .boards-fuel {
    fill: var(--boards-fuel);
  }

  .l1 {
    fill: #3b82f6;
  }

  .l2 {
    fill: #ef4444;
  }

  .l3 {
    fill: #22c55e;
  }

  .l4 {
    fill: #eab308;
  }
</style>
