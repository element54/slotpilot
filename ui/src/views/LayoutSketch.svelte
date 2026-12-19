<script lang="ts">
  // A small sketch of a layout, for the view chooser's tiles: where its
  // blocks lie, each a rectangle in the colour of its group in the
  // editor's palette, drawn in the theme's colours like the sketches of
  // the views built in (DesignPreview.svelte), not a live preview. A block
  // no block has is a dashed outline. Decorative: the tile names the view.
  import type { LayoutFile, VariantName } from '../lib/blockLayouts/format';
  import { layoutSketch } from '../lib/blockLayouts/sketch';

  let { layout, variant = 'wide' }: { layout: LayoutFile; variant?: VariantName } = $props();

  const sketch = $derived(layoutSketch(layout, variant));
</script>

<svg
  class="preview"
  viewBox={`0 0 ${sketch.width} ${sketch.height}`}
  aria-hidden="true"
  focusable="false"
>
  <rect class="screen" width={sketch.width} height={sketch.height} rx="6" />
  {#each sketch.blocks as block, index (index)}
    <rect
      class={`block ${block.tone}`}
      x={block.x}
      y={block.y}
      width={block.width}
      height={block.height}
      rx="3"
    />
  {/each}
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

  .block {
    fill: var(--surface);
    stroke: var(--border);
    stroke-width: 1;
  }

  .race {
    fill: color-mix(in srgb, var(--accent) 35%, var(--surface));
  }

  .times {
    fill: color-mix(in srgb, var(--personal-best) 35%, var(--surface));
  }

  .extras {
    fill: color-mix(in srgb, var(--fuel-ok) 35%, var(--surface));
  }

  .design {
    fill: color-mix(in srgb, var(--muted) 30%, var(--surface));
  }

  .commands {
    fill: color-mix(in srgb, var(--button-danger) 40%, var(--surface));
  }

  .plugin {
    fill: color-mix(in srgb, var(--fg) 20%, var(--surface));
  }

  .missing {
    fill: none;
    stroke: var(--muted);
    stroke-dasharray: 3 2;
  }
</style>
